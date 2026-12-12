//! Where the review opens: a split beside the agent's block, a floating layer over its window,
//! or a tab (a Rex window) of its own. Each is built here as API arguments; only `open` calls
//! Rex.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::command::Rex;
use crate::config::RexPlacement;

/// The popup's `[x, y, w, h]`, as fractions of the window: the size Herdr's popup defaults to.
const POPUP_BOUNDS: [f64; 4] = [0.05, 0.075, 0.9, 0.85];

/// Open a block running `argv` in `cwd` beside or over `block`, or in a tab called `label`,
/// and focus it. A popup's floating layer or a tab's window comes back: Rex Annotate minimizes
/// that layer later, and asks the app that ran it to show that tab.
pub(crate) fn open(
    rex: &Rex,
    block: &str,
    placement: RexPlacement,
    cwd: Option<&Path>,
    argv: &[String],
    label: &str,
) -> Result<Option<String>> {
    let review = review_block(cwd, argv);
    match placement {
        RexPlacement::Split => rex.api("session.new_split", &split(block, &review))?,
        RexPlacement::Popup => {
            let described = rex.api("session.describe_block", &json!({ "block_id": block }))?;
            let window = described.pointer("/block/window_id").and_then(Value::as_str);
            let window = window.with_context(|| format!("block {block} is not in a window"))?;
            let opened = rex.api("session.new_layer", &layer(window, &review))?;
            return Ok(new_layer(&opened).map(str::to_owned));
        }
        RexPlacement::Tab => {
            let opened = rex.api("session.new_window", &tab(label, &review))?;
            let window = new_window(&opened);
            focus_tab(rex, window, first_block(&opened));
            return Ok(window.map(str::to_owned));
        }
    };
    Ok(None)
}

/// The floating layer a `session.new_layer` made.
fn new_layer(opened: &Value) -> Option<&str> {
    opened.get("layer_id").and_then(Value::as_str)
}

/// The tab a `session.new_window` made.
fn new_window(opened: &Value) -> Option<&str> {
    opened.get("window_id").and_then(Value::as_str)
}

/// The first block a `session.new_window` made: the review, in a tab of its own.
fn first_block(opened: &Value) -> Option<&str> {
    opened.pointer("/block_ids/0").and_then(Value::as_str)
}

/// Make `window`, the review's new tab, the session's active window. A Rex that refuses
/// `session.focus_window` gets `session.focus_block` on `review`, which also makes its window
/// active. If both fail the tab stays open behind. The server's active window is not the tab
/// Rex for Mac shows: the app keeps its own (#246), so Rex Annotate also asks the app that ran
/// it to show the tab.
fn focus_tab(rex: &Rex, window: Option<&str>, review: Option<&str>) {
    if let Some(window) = window
        && rex.api("session.focus_window", &json!({ "window_id": window })).is_ok()
    {
        return;
    }
    if let Some(review) = review {
        let _ = rex.api("session.focus_block", &json!({ "block_id": review }));
    }
}

/// The review's block: `argv` run directly, with no shell between Rex and the app.
fn review_block(cwd: Option<&Path>, argv: &[String]) -> Value {
    let mut options = serde_json::Map::new();
    options.insert("shell".to_owned(), json!("none"));
    options.insert("command".to_owned(), json!(argv));
    if let Some(cwd) = cwd {
        options.insert("cwd".to_owned(), json!(cwd.display().to_string()));
    }
    json!({ "block": { "flavor": "com.superlogical.terminal.shell", "label": "Annotate", "options": options } })
}

/// `session.new_split` arguments: `review` to the right of `block`.
fn split(block: &str, review: &Value) -> Value {
    json!({ "anchor_id": block, "direction": "horizontal", "side": "after", "focus": true, "layout": review })
}

/// `session.new_layer` arguments: `review` floating over `window`, the agent's own window, so
/// a launch from a block in a background tab doesn't land over whatever tab is active.
fn layer(window: &str, review: &Value) -> Value {
    json!({ "window_id": window, "bounds": POPUP_BOUNDS, "focus": true, "layout": review })
}

/// `session.new_window` arguments: a tab in the agent's session holding only `review`. It opens
/// behind and `open` then focuses it, so the switch to it is a change of its own, made once the
/// tab exists, as `rex focus` makes it. Rex closes the tab when the review exits; the review
/// then shows the agent again.
fn tab(label: &str, review: &Value) -> Value {
    json!({ "window_label": label, "focus": false, "layout": review })
}

/// After a review in a tab of its own ends, show `block`, the pane it was opened from, and so
/// its tab. Only while the review's own tab (`own` is the review's block) is the one showing:
/// a review that ends while you are elsewhere moves nobody. A tab Rex Annotate had the app
/// show never gets here: the launcher leaves it to the app.
pub(crate) fn show_again(rex: &Rex, own: &str, block: &str) {
    let view = rex.api("session.view", &json!({}));
    if view.is_ok_and(|view| showing(&view, own)) {
        let _ = rex.api("session.focus_block", &json!({ "block_id": block }));
    }
}

/// Whether `block` is in the session's active window, from `session.view`.
fn showing(view: &Value, block: &str) -> bool {
    let active = view.get("active_window_id").and_then(Value::as_str);
    let windows = view.get("windows").and_then(Value::as_array).into_iter().flatten();
    let blocks = windows
        .filter(|w| active.is_some() && w.get("window_id").and_then(Value::as_str) == active)
        .filter_map(|w| w.get("layers").and_then(Value::as_array))
        .flatten()
        .filter_map(|layer| layer.get("blocks").and_then(Value::as_array))
        .flatten();
    blocks.into_iter().any(|b| b.get("block_id").and_then(Value::as_str) == Some(block))
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::expect_used, reason = "tests assert by panicking")]
mod tests {
    use super::*;

    #[test]
    fn the_review_opens_to_the_right_of_the_agents_block_and_runs_directly() {
        let split = split("block:b", &review_block(Some(Path::new("/tmp")), &["/bin/pt".to_owned()]));
        assert_eq!(split["anchor_id"], "block:b");
        assert_eq!((&split["direction"], &split["side"]), (&json!("horizontal"), &json!("after")));
        assert_eq!(split["layout"]["block"]["options"]["shell"], "none");
        assert_eq!(split["layout"]["block"]["options"]["command"], json!(["/bin/pt"]));
        assert_eq!(split["layout"]["block"]["options"]["cwd"], "/tmp");
    }

    #[test]
    fn a_popup_floats_inside_the_agents_window_and_takes_focus() {
        let layer = layer("window:w", &review_block(None, &["/bin/pt".to_owned()]));
        assert_eq!(layer["window_id"], "window:w");
        assert_eq!(layer["focus"], true);
        let bounds: Vec<f64> = serde_json::from_value(layer["bounds"].clone()).unwrap_or_default();
        let fits = matches!(bounds[..], [x, y, w, h] if x >= 0.0 && y >= 0.0 && x + w <= 1.0 && y + h <= 1.0);
        assert!(fits, "four bounds inside the window: {bounds:?}");
        assert_eq!(layer["layout"]["block"]["label"], "Annotate");
    }

    #[test]
    fn a_popups_layer_is_the_one_new_layer_answers_with() {
        // `session.new_layer`'s answer, as Rex 2202 gives it.
        let opened = json!({ "layer_id": "layer:p", "block_ids": ["block:review"], "revision": 12 });
        assert_eq!(new_layer(&opened), Some("layer:p"));
        assert_eq!(new_layer(&json!({})), None);
    }

    #[test]
    fn a_tab_holds_only_the_review_is_named_for_it_and_opens_behind_until_focused() {
        let tab = tab("Annotate · claude", &review_block(Some(Path::new("/tmp")), &["/bin/pt".to_owned()]));
        assert_eq!(tab["window_label"], "Annotate · claude");
        assert_eq!(tab["focus"], false, "open focuses the review once its tab exists");
        assert_eq!(tab["layout"]["block"]["options"]["command"], json!(["/bin/pt"]));
        assert_eq!(tab["layout"]["block"]["options"]["cwd"], "/tmp");
        assert_eq!(tab["layout"].get("split"), None, "the review is the tab's only block");
    }

    #[test]
    fn the_review_to_focus_is_the_first_block_of_the_new_tab() {
        // `session.new_window`'s answer, as Rex 2202 and 1.0 give it.
        let opened = json!({ "window_id": "window:w", "block_ids": ["block:review"], "revision": 7 });
        assert_eq!(new_window(&opened), Some("window:w"));
        assert_eq!(first_block(&opened), Some("block:review"));
        assert_eq!(first_block(&json!({ "window_id": "window:w", "block_ids": [] })), None);
        assert_eq!(first_block(&json!({})), None);
    }

    /// A `rex` that logs each API call as its method, then the arguments it was sent, and
    /// answers `session.new_window` as Rex 2202 and 1.0 do. A file `focus_window-fails` or
    /// `focus_block-fails` in its directory makes that call fail.
    #[cfg(unix)]
    fn fake_rex(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("plannotator-tui-place-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let script = format!(
            r#"#!/bin/sh
echo "$3" >> {dir}/log
cat >> {dir}/log; echo >> {dir}/log
fails() {{ if [ -f {dir}/$1-fails ]; then echo boom >&2; exit 1; fi; }}
case "$3" in
  session.new_window) echo '{{"window_id":"window:review","block_ids":["block:review"],"revision":7}}' ;;
  session.focus_window) fails focus_window; echo '{{"revision":8}}' ;;
  session.focus_block) fails focus_block; echo '{{"revision":8}}' ;;
esac
"#,
            dir = dir.display()
        );
        crate::test_support::write_script(&dir.join("rex"), &script);
        dir
    }

    /// The calls the fake `rex` in `dir` logged, in order, each as its method and its
    /// arguments, and a fresh log for the next step.
    #[cfg(unix)]
    fn logged(dir: &Path) -> Vec<(String, Value)> {
        let log = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
        std::fs::remove_file(dir.join("log")).ok();
        let lines: Vec<&str> = log.lines().collect();
        lines
            .chunks(2)
            .map(|call| (call[0].to_owned(), serde_json::from_str(call[1]).expect("arguments are JSON")))
            .collect()
    }

    /// Open a review of `block:agent` in a tab, as the launcher does.
    #[cfg(unix)]
    fn open_tab(rex: &Rex) -> Result<Option<String>> {
        open(rex, "block:agent", RexPlacement::Tab, None, &["/bin/pt".to_owned()], "Annotate")
    }

    #[cfg(unix)]
    #[test]
    fn a_tab_opens_behind_then_its_window_is_focused_and_its_id_comes_back_for_rex_annotate() {
        let dir = fake_rex("tab");
        let rex = Rex::new(dir.join("rex"), "session:s".to_owned());
        assert_eq!(open_tab(&rex).expect("the tab opens").as_deref(), Some("window:review"));
        let calls = logged(&dir);
        let methods: Vec<&str> = calls.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(methods, ["session.new_window", "session.focus_window"]);
        assert_eq!(calls[0].1["focus"], false, "the tab exists before anything switches to it");
        assert_eq!(calls[1].1, json!({ "window_id": "window:review" }));
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_rex_without_focus_window_focuses_the_review_and_a_tab_nothing_focuses_still_opens() {
        let dir = fake_rex("tab-fallback");
        std::fs::write(dir.join("focus_window-fails"), "").expect("flag");
        let rex = Rex::new(dir.join("rex"), "session:s".to_owned());
        assert_eq!(open_tab(&rex).expect("not an error").as_deref(), Some("window:review"));
        let calls = logged(&dir);
        let methods: Vec<&str> = calls.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(methods, ["session.new_window", "session.focus_window", "session.focus_block"]);
        assert_eq!(calls[2].1, json!({ "block_id": "block:review" }));

        std::fs::write(dir.join("focus_block-fails"), "").expect("flag");
        let opened = open_tab(&rex).expect("a focus Rex refuses leaves the tab open behind, not an error");
        assert_eq!(opened.as_deref(), Some("window:review"));
        let calls = logged(&dir);
        let methods: Vec<&str> = calls.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(methods, ["session.new_window", "session.focus_window", "session.focus_block"]);
        std::fs::remove_dir_all(dir).ok();
    }

    /// `session.view` as Rex 2063 returns it, cut to what `showing` reads.
    fn view(active: &str) -> Value {
        json!({
            "active_window_id": active,
            "windows": [
                { "window_id": "window:agent", "layers": [{ "kind": "tiled", "blocks": [{ "block_id": "block:claude" }] }] },
                { "window_id": "window:review", "layers": [{ "kind": "tiled", "blocks": [{ "block_id": "block:review" }] }] }
            ]
        })
    }

    #[test]
    fn the_agent_is_shown_again_only_while_the_reviews_tab_is_showing() {
        assert!(showing(&view("window:review"), "block:review"));
        assert!(!showing(&view("window:agent"), "block:review"), "you moved to another tab: stay there");
        assert!(!showing(&json!({}), "block:review"));
    }
}
