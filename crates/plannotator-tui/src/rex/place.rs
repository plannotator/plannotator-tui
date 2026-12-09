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

/// The environment variable Rex Annotate sets when it runs the launcher. The action then asks
/// the app that ran it to show a new tab, so the launcher does not ask any app itself.
pub(crate) const ACTION_VAR: &str = "PLANNOTATOR_TUI_REX_ACTION";

/// How long an app may take to show a tab before the launcher stops waiting for its answer.
const APP_TIMEOUT_MS: u64 = 2000;

/// Open a block running `argv` in `cwd` beside or over `block`, or in a tab called `label`,
/// and focus it. A popup's floating layer or a tab's window comes back: Rex Annotate minimizes
/// that layer later, and asks its app to show that tab. With `action_shows` the Rex Annotate
/// action asks the app; without it, `open` asks the app that shows `block`.
pub(crate) fn open(
    rex: &Rex,
    block: &str,
    placement: RexPlacement,
    cwd: Option<&Path>,
    argv: &[String],
    label: &str,
    action_shows: bool,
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
            let Some(window) = new_window(&opened) else { return Ok(None) };
            focus_tab(rex, window, first_block(&opened));
            if !action_shows && let Ok(view) = rex.api("session.view", &json!({})) {
                show_in_app(rex, &view, block, window);
            }
            return Ok(Some(window.to_owned()));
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

/// Make `window`, the review's new tab, the session's active window, so Rex records the
/// switch and clients that follow the server show it. A Rex that refuses
/// `session.focus_window` gets `session.focus_block` on `review`, which also makes its window
/// active. If both fail the tab stays open behind, as it was before.
fn focus_tab(rex: &Rex, window: &str, review: Option<&str>) {
    if rex.api("session.focus_window", &json!({ "window_id": window })).is_ok() {
        return;
    }
    if let Some(review) = review {
        let _ = rex.api("session.focus_block", &json!({ "block_id": review }));
    }
}

/// Ask the app that shows `block` to show `window`, a tab of the session `view` describes.
/// A Rex app keeps its own selected tab: Rex for Mac 1.0 stayed on the old tab after the
/// server made the review's tab active (#246). What an app shows changes through its own
/// actions, here `session.select`. An app performs an action another program asks for only
/// with Remote Control turned on in its settings; when it refuses, is not found, or does not
/// answer in time, the tab stays where it is.
fn show_in_app(rex: &Rex, view: &Value, block: &str, window: &str) {
    let Some(session) = view.get("session_id").and_then(Value::as_str) else { return };
    let Ok(clients) = rex.api("client.list", &json!({})) else { return };
    let named = std::env::var("REX_CLIENT").ok();
    let Some(app) = app_showing(view, &clients, block, named.as_deref()) else { return };
    let _ = rex.api("client.perform", &select(&app, session, window));
}

/// `client.perform` arguments: `app` shows `window`, a tab of `session`.
fn select(app: &str, session: &str, window: &str) -> Value {
    json!({
        "client_id": app,
        "action": "session.select",
        "args": { "session_id": session, "window_id": window },
        "timeout_ms": APP_TIMEOUT_MS,
    })
}

/// The app to ask to show a tab, as `rex open` picks one: the client `REX_CLIENT` names
/// (`named`), else the app that owns `block` in `view` (the app showing that pane), else the
/// only app in `clients`, from `client.list`.
fn app_showing(view: &Value, clients: &Value, block: &str, named: Option<&str>) -> Option<String> {
    if let Some(named) = named.filter(|n| !n.is_empty()) {
        return Some(named.to_owned());
    }
    let apps: Vec<&str> = clients
        .get("clients")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c.pointer("/info/kind").and_then(Value::as_str) == Some("app"))
        .filter_map(|c| c.get("client_id").and_then(Value::as_str))
        .collect();
    let owner = blocks(view).find(|b| b.get("block_id").and_then(Value::as_str) == Some(block));
    let owner = owner.and_then(|b| b.get("owner")).and_then(Value::as_str);
    match (owner, apps.as_slice()) {
        (Some(owner), _) if apps.contains(&owner) => Some(owner.to_owned()),
        (_, [only]) => Some((*only).to_owned()),
        _ => None,
    }
}

/// Every block in `view`'s windows, with the window that holds it.
fn placed(view: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let windows = view.get("windows").and_then(Value::as_array).into_iter().flatten();
    windows.flat_map(|w| {
        let id = w.get("window_id").and_then(Value::as_str).unwrap_or_default();
        let layers = w.get("layers").and_then(Value::as_array).into_iter().flatten();
        let blocks = layers.filter_map(|layer| layer.get("blocks").and_then(Value::as_array)).flatten();
        blocks.map(move |b| (id, b))
    })
}

/// Every block in `view`'s windows.
fn blocks(view: &Value) -> impl Iterator<Item = &Value> {
    placed(view).map(|(_, b)| b)
}

/// The window that holds `block` in `view`.
fn window_of<'v>(view: &'v Value, block: &str) -> Option<&'v str> {
    placed(view).find(|(_, b)| b.get("block_id").and_then(Value::as_str) == Some(block)).map(|(w, _)| w)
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
/// a review that ends while you are elsewhere moves nobody. As `open` does, it asks the app
/// that shows the review to show the agent's tab too.
pub(crate) fn show_again(rex: &Rex, own: &str, block: &str) {
    let Ok(view) = rex.api("session.view", &json!({})) else { return };
    if !showing(&view, own) {
        return;
    }
    let _ = rex.api("session.focus_block", &json!({ "block_id": block }));
    if let Some(window) = window_of(&view, block) {
        show_in_app(rex, &view, own, window);
    }
}

/// Whether `block` is in the session's active window, from `session.view`.
fn showing(view: &Value, block: &str) -> bool {
    let active = view.get("active_window_id").and_then(Value::as_str);
    active.is_some_and(|active| window_of(view, block) == Some(active))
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

    /// `session.view` as Rex 1.0 returns it, cut to what `open` and `show_again` read: the
    /// agent's tab and the review's, with `active` the active one, and each pane owned by the
    /// app `client:mac`.
    fn view(active: &str) -> Value {
        let pane = |id: &str| json!({ "block_id": id, "owner": "client:mac" });
        json!({
            "session_id": "session:s",
            "active_window_id": active,
            "windows": [
                { "window_id": "window:agent", "layers": [{ "kind": "tiled", "blocks": [pane("block:agent")] }] },
                { "window_id": "window:review", "layers": [{ "kind": "tiled", "blocks": [pane("block:review")] }] }
            ]
        })
    }

    /// `client.list` as Rex 1.0 returns it, cut to what `app_showing` reads.
    fn clients(list: &[(&str, &str)]) -> Value {
        let list: Vec<Value> =
            list.iter().map(|(id, kind)| json!({ "client_id": id, "info": { "kind": kind } })).collect();
        json!({ "clients": list })
    }

    /// A `rex` that logs each API call as its method, then the arguments it was sent. It
    /// answers `session.new_window` as Rex 1.0 does, `session.view` with `view.json` from its
    /// directory, and `client.list` with the app `client:mac` and a CLI. A file
    /// `focus_window-fails`, `focus_block-fails` or `perform-fails` there makes that call fail.
    #[cfg(unix)]
    fn fake_rex(tag: &str, active: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("plannotator-tui-place-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("view.json"), view(active).to_string()).expect("view");
        let list = clients(&[("client:cli", "cli"), ("client:mac", "app")]);
        let script = format!(
            r#"#!/bin/sh
echo "$3" >> {dir}/log
cat >> {dir}/log; echo >> {dir}/log
fails() {{ if [ -f {dir}/$1-fails ]; then echo boom >&2; exit 1; fi; }}
case "$3" in
  session.new_window) echo '{{"window_id":"window:review","block_ids":["block:review"],"revision":7}}' ;;
  session.focus_window) fails focus_window; echo '{{"revision":8}}' ;;
  session.focus_block) fails focus_block; echo '{{"revision":8}}' ;;
  session.view) cat {dir}/view.json ;;
  client.list) echo '{list}' ;;
  client.perform) fails perform; echo null ;;
esac
"#,
            dir = dir.display()
        );
        crate::test_support::write_script(&dir.join("rex"), &script);
        dir
    }

    /// The calls the fake `rex` in `dir` logged, each as its method and its arguments, and a
    /// fresh log for the next step.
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
    fn open_tab(rex: &Rex, action_shows: bool) -> Result<Option<String>> {
        open(rex, "block:agent", RexPlacement::Tab, None, &["/bin/pt".to_owned()], "Annotate", action_shows)
    }

    /// The methods of `calls`, in order.
    #[cfg(unix)]
    fn methods(calls: &[(String, Value)]) -> Vec<&str> {
        calls.iter().map(|(method, _)| method.as_str()).collect()
    }

    #[cfg(unix)]
    #[test]
    fn a_tab_opens_behind_then_the_server_and_the_app_that_shows_the_agent_both_switch_to_it() {
        let dir = fake_rex("tab", "window:agent");
        let rex = Rex::new(dir.join("rex"), "block:agent".to_owned());
        let opened = open_tab(&rex, false);
        assert_eq!(
            opened.expect("the tab opens").as_deref(),
            Some("window:review"),
            "printed for Rex Annotate"
        );
        let calls = logged(&dir);
        assert_eq!(
            methods(&calls),
            ["session.new_window", "session.focus_window", "session.view", "client.list", "client.perform"]
        );
        assert_eq!(calls[0].1["focus"], false, "the tab exists before anything switches to it");
        assert_eq!(calls[1].1, json!({ "window_id": "window:review" }));
        assert_eq!(
            calls[4].1,
            json!({
                "client_id": "client:mac",
                "action": "session.select",
                "args": { "session_id": "session:s", "window_id": "window:review" },
                "timeout_ms": APP_TIMEOUT_MS,
            }),
            "the app that owns the agent's pane shows the tab in the agent's session"
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn from_rex_annotate_the_launcher_leaves_the_app_to_the_action() {
        let dir = fake_rex("tab-action", "window:agent");
        let rex = Rex::new(dir.join("rex"), "session:s".to_owned());
        let opened = open_tab(&rex, true);
        assert_eq!(opened.expect("the tab opens").as_deref(), Some("window:review"));
        assert_eq!(methods(&logged(&dir)), ["session.new_window", "session.focus_window"]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_rex_without_focus_window_focuses_the_review_and_a_refusing_app_still_leaves_the_tab_open() {
        let dir = fake_rex("tab-fallback", "window:agent");
        for flag in ["focus_window-fails", "perform-fails"] {
            std::fs::write(dir.join(flag), "").expect("flag");
        }
        let rex = Rex::new(dir.join("rex"), "session:s".to_owned());
        let opened = open_tab(&rex, false);
        assert_eq!(opened.expect("not an error").as_deref(), Some("window:review"));
        let calls = logged(&dir);
        assert_eq!(
            methods(&calls),
            [
                "session.new_window",
                "session.focus_window",
                "session.focus_block",
                "session.view",
                "client.list",
                "client.perform"
            ]
        );
        assert_eq!(calls[2].1, json!({ "block_id": "block:review" }));

        std::fs::write(dir.join("focus_block-fails"), "").expect("flag");
        let opened = open_tab(&rex, false);
        assert!(opened.is_ok(), "a tab nothing could switch to stays open behind");
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_review_that_ends_in_view_shows_the_agents_tab_on_the_server_and_in_the_app() {
        let dir = fake_rex("again", "window:review");
        let rex = Rex::new(dir.join("rex"), "block:review".to_owned());
        show_again(&rex, "block:review", "block:agent");
        let calls = logged(&dir);
        assert_eq!(methods(&calls), ["session.view", "session.focus_block", "client.list", "client.perform"]);
        assert_eq!(calls[1].1, json!({ "block_id": "block:agent" }));
        assert_eq!(calls[3].1["client_id"], "client:mac", "the app that shows the review");
        assert_eq!(calls[3].1["args"], json!({ "session_id": "session:s", "window_id": "window:agent" }));

        std::fs::write(dir.join("view.json"), view("window:agent").to_string()).expect("view");
        show_again(&rex, "block:review", "block:agent");
        assert_eq!(methods(&logged(&dir)), ["session.view"], "you moved to another tab: stay there");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_app_to_ask_is_the_one_named_else_the_app_that_owns_the_pane_else_the_only_app() {
        let view = view("window:agent");
        let one = clients(&[("client:cli", "cli"), ("client:mac", "app")]);
        let two = clients(&[("client:mac", "app"), ("client:ipad", "app")]);
        assert_eq!(
            app_showing(&view, &two, "block:agent", Some("client:studio")).as_deref(),
            Some("client:studio")
        );
        assert_eq!(app_showing(&view, &two, "block:agent", Some("")).as_deref(), Some("client:mac"));
        assert_eq!(app_showing(&view, &two, "block:agent", None).as_deref(), Some("client:mac"));
        let unowned = json!({ "windows": [{ "window_id": "window:agent", "layers": [{ "blocks": [{ "block_id": "block:agent" }] }] }] });
        assert_eq!(app_showing(&unowned, &one, "block:agent", None).as_deref(), Some("client:mac"));
        assert_eq!(
            app_showing(&unowned, &two, "block:agent", None),
            None,
            "two apps and no owner: ask neither"
        );
        let by_cli = json!({ "windows": [{ "window_id": "window:agent", "layers": [{ "blocks": [{ "block_id": "block:agent", "owner": "client:cli" }] }] }] });
        assert_eq!(
            app_showing(&by_cli, &one, "block:agent", None).as_deref(),
            Some("client:mac"),
            "a CLI shows nothing"
        );
        assert_eq!(app_showing(&view, &json!({}), "block:agent", None), None);
    }

    #[test]
    fn the_agent_is_shown_again_only_while_the_reviews_tab_is_showing() {
        assert!(showing(&view("window:review"), "block:review"));
        assert!(!showing(&view("window:agent"), "block:review"), "you moved to another tab: stay there");
        assert!(!showing(&json!({}), "block:review"));
        assert_eq!(window_of(&view("window:agent"), "block:agent"), Some("window:agent"));
    }
}
