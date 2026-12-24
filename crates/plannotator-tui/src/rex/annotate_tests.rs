//! Rex Annotate's actions run by a Lua on `PATH` against a fake `rex`: the options a key
//! passes, and the popup a key toggles. Each test skips, saying so, when there is no Lua.

#![allow(
    clippy::expect_used,
    clippy::print_stderr,
    reason = "tests assert by panicking and say why they skip"
)]

use std::path::{Path, PathBuf};

use super::install::module;

/// A Lua on PATH to run the module with.
pub(super) fn lua() -> Option<&'static str> {
    ["lua", "luajit", "lua5.4", "lua5.3", "lua5.1"]
        .into_iter()
        .find(|bin| std::process::Command::new(bin).arg("-v").output().is_ok_and(|out| out.status.success()))
}

/// A fake `rex` holding one window, `window:w`, with the agent's pane `block:agent`. Each
/// launch is logged as `exec` and its flags; a popup launch adds a floating layer `layer:N`
/// holding `block:reviewN` and prints its ID, as `plannotator-tui rex` does, and a tab launch
/// prints `window:review`.
/// With `meanwhile`, someone else's popup, `layer:lazygit`, opens first. Layer state changes
/// are logged as `state`, and client actions queued for the app as `queue`.
/// `press(name, block, args, client, origin)` runs an action as a key (or `origin`) in the app
/// `client` would, and logs its error.
const FAKE_REX: &str = r#"
local log, actions, launches = {}, {}, 0
local layers = { { layer_id = "layer:tiled", kind = "tiled", blocks = { { block_id = "block:agent" } } } }
local view = { windows = { { window_id = "window:w", layers = layers } } }
local can_set_state, meanwhile = true, false
rex = {
  action = function(a) actions[a.name] = a end,
  bind = function() end,
  exec = function(argv)
    local flags = {}
    for i = 3, #argv do
      if argv[i] ~= "--block" and argv[i - 1] ~= "--block" and argv[i] ~= "--session" and argv[i - 1] ~= "--session" then
        flags[#flags + 1] = argv[i]
      end
    end
    log[#log + 1] = "exec " .. table.concat(flags, " ")
    if argv[#argv] == "tab" then return { ok = true, stdout = "window:review\n" } end
    if argv[#argv] ~= "popup" then return { ok = true, stdout = "" } end
    if meanwhile then
      layers[#layers + 1] = { layer_id = "layer:lazygit", kind = "floating", blocks = { { block_id = "block:lazygit" } } }
    end
    launches = launches + 1
    layers[#layers + 1] = { layer_id = "layer:" .. launches, kind = "floating", blocks = { { block_id = "block:review" .. launches } } }
    return { ok = true, stdout = "layer:" .. launches .. "\n" }
  end,
  session = {
    view = function() return view end,
    describe_block = function(a) return { block = { block_id = a.block_id, window_id = "window:w" } } end,
    set_layer_state = function(a)
      if not can_set_state then return nil, "layer is busy" end
      log[#log + 1] = "state " .. a.layer_id .. " " .. a.state .. (a.focus and " focus" or "")
      return { revision = 1 }
    end,
  },
  client = {
    queue = function(name, a) log[#log + 1] = "queue " .. name .. " " .. a.session_id .. " " .. a.window_id end,
  },
}
local function press(name, block, args, client, origin)
  local ctx = { block_id = block, session_id = "session:s", client_id = client, origin = origin or "key" }
  local ok, err = pcall(actions[name].run, ctx, args or {})
  if not ok then log[#log + 1] = "error " .. tostring(err) end
end
local function close(layer)
  for i, l in ipairs(layers) do if l.layer_id == layer then table.remove(layers, i) end end
end
"#;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Run `steps` after the fake `rex` and the module's `setup`, and return the log, one entry
/// per line.
fn run(lua: &str, tag: &str, setup: &str, steps: &str) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("plannotator-tui-annotate-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("dir");
    let dir = Scratch(dir);
    let path = dir.0.join("annotate.lua");
    std::fs::write(&path, module(Path::new("/bin/pt")).expect("module")).expect("module");
    let script = format!(
        "{FAKE_REX}\nlocal M = dofile({:?})\nM.setup{setup}\n{steps}\nprint(table.concat(log, '\\n'))",
        path.display().to_string()
    );
    let out = std::process::Command::new(lua).args(["-e", &script]).output().expect("lua runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).lines().map(str::to_owned).collect()
}

#[test]
fn a_keys_own_placement_wins_over_the_setups_and_no_placement_leaves_it_to_the_config() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent', { placement = 'popup' })\n\
                 press('annotate_open', 'block:agent')";
    assert_eq!(
        run(lua, "placement", "{ keys = false, resume = false, placement = 'split' }", steps),
        ["exec last --placement popup", "exec open --placement split"]
    );
    assert_eq!(
        run(lua, "no-placement", "{ keys = false, resume = false }", "press('annotate_open', 'block:agent')"),
        ["exec open"]
    );
}

#[test]
fn a_toggled_popup_opens_then_minimizes_from_inside_then_comes_back_from_its_pane() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent')\n\
                 press('annotate_last', 'block:review1')\n\
                 press('annotate_last', 'block:agent')\n\
                 press('annotate_last', 'block:review1')\n\
                 press('annotate_open', 'block:agent')\n\
                 close('layer:1')\n\
                 press('annotate_last', 'block:agent')";
    let setup = "{ keys = false, resume = false, placement = 'popup', toggle = true }";
    assert_eq!(
        run(lua, "toggle", setup, steps),
        [
            "exec last --placement popup",
            "state layer:1 minimized",
            "state layer:1 normal focus",
            "state layer:1 minimized",
            // Another action's key opens its own review beside the minimized one.
            "exec open --placement popup",
            // The review has ended: the key opens a new one.
            "exec last --placement popup",
        ]
    );
}

#[test]
fn toggle_is_per_key_and_does_nothing_unless_asked() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent', { toggle = true })\n\
                 press('annotate_last', 'block:review1', { toggle = true })\n\
                 press('annotate_last', 'block:agent')";
    assert_eq!(
        run(lua, "per-key", "{ keys = false, resume = false, placement = 'popup' }", steps),
        ["exec last --placement popup", "state layer:1 minimized", "exec last --placement popup"]
    );
    let steps = "press('annotate_last', 'block:agent', { toggle = false })\n\
                 press('annotate_last', 'block:agent', { toggle = false })";
    let setup = "{ keys = false, resume = false, placement = 'popup', toggle = true }";
    assert_eq!(
        run(lua, "per-key-off", setup, steps),
        ["exec last --placement popup", "exec last --placement popup"]
    );
}

#[test]
fn a_popup_rex_will_not_bring_back_is_replaced_by_a_new_review() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent')\n\
                 can_set_state = false\n\
                 press('annotate_last', 'block:agent')";
    let setup = "{ keys = false, resume = false, placement = 'popup', toggle = true }";
    assert_eq!(
        run(lua, "no-restore", setup, steps),
        ["exec last --placement popup", "exec last --placement popup"]
    );
}

#[test]
fn a_minimize_rex_refuses_says_why_and_opens_nothing() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent')\n\
                 can_set_state = false\n\
                 press('annotate_last', 'block:review1')";
    let setup = "{ keys = false, resume = false, placement = 'popup', toggle = true }";
    assert_eq!(
        run(lua, "no-minimize", setup, steps),
        ["exec last --placement popup", "error Annotate: cannot minimize the review: layer is busy"]
    );
}

#[test]
fn toggle_remembers_the_popup_the_launch_printed_not_another_that_opened_meanwhile() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "meanwhile = true\n\
                 press('annotate_last', 'block:agent')\n\
                 press('annotate_last', 'block:review1')\n\
                 press('annotate_last', 'block:lazygit')";
    let setup = "{ keys = false, resume = false, placement = 'popup', toggle = true }";
    assert_eq!(
        run(lua, "meanwhile", setup, steps),
        [
            "exec last --placement popup",
            "state layer:1 minimized",
            // Not a popup the module opened: the key does what it would without toggle.
            "exec last --placement popup",
        ]
    );
}

#[test]
fn a_tab_key_for_the_same_action_opens_a_tab_but_minimizes_the_popup_it_is_pressed_in() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent', { placement = 'popup' })\n\
                 press('annotate_last', 'block:review1', { placement = 'tab' })\n\
                 press('annotate_last', 'block:agent', { placement = 'tab' })\n\
                 press('annotate_last', 'block:agent', { placement = 'popup' })";
    assert_eq!(
        run(lua, "two-keys", "{ keys = false, resume = false, toggle = true }", steps),
        [
            "exec last --placement popup",
            "state layer:1 minimized",
            "exec last --placement tab",
            "state layer:1 normal focus",
        ]
    );
}

#[test]
fn a_key_in_setup_can_carry_its_own_placement_and_toggle() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "local bound = {}\n\
                 function rex.bind(key, name, args)\n\
                   local opts = args and ('{' .. tostring(args.placement) .. ',' .. tostring(args.toggle) .. '}') or ''\n\
                   log[#log + 1] = key .. '=' .. name .. opts\n\
                 end\n\
                 M.setup{ resume = false, keys = {\n\
                   annotate_open = { key = 'ctrl+cmd+j', placement = 'split' },\n\
                   annotate_last = { placement = 'popup', toggle = true },\n\
                   annotate_newest = false, annotate_review_pick = false } }";
    assert_eq!(
        run(lua, "keys", "{ keys = false, resume = false }", steps),
        [
            // A table without a key keeps the action's default key.
            "shift+cmd+o=annotate_last{popup,true}",
            "ctrl+cmd+j=annotate_open{split,nil}",
        ]
    );
    let steps = "local ok, err = pcall(M.setup, { resume = false, keys = { annotate_gate = { placement = 'popup' } } })\n\
                 log[#log + 1] = tostring(ok) .. ' ' .. tostring(err)";
    assert_eq!(
        run(lua, "keys-none", "{ keys = false, resume = false }", steps),
        ["false Annotate: keys.annotate_gate has no default key: give it one, as { key = \"...\" }"]
    );
}

#[test]
fn a_tab_a_key_opens_is_shown_by_the_app_that_pressed_it_once_the_action_returns() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent', { placement = 'tab' }, 'client:mac')\n\
                 press('annotate_open', 'block:agent', { placement = 'tab' }, 'client:mac', 'palette')\n\
                 press('annotate_open', 'block:agent', { placement = 'tab' }, 'client:cli', 'api')\n\
                 press('annotate_open', 'block:agent', { placement = 'tab' })\n\
                 press('annotate_open', 'block:agent', { placement = 'split' }, 'client:mac')\n\
                 press('annotate_open', 'block:agent', { placement = 'popup' }, 'client:mac')";
    assert_eq!(
        run(lua, "tab", "{ keys = false, resume = false }", steps),
        [
            "exec last --from-app --placement tab",
            "queue session.select session:s window:review",
            "exec open --from-app --placement tab",
            "queue session.select session:s window:review",
            // Run from the CLI, or with no client: no app ran it, so none is asked.
            "exec open --placement tab",
            "exec open --placement tab",
            // A split or a popup prints no window: nothing is queued.
            "exec open --placement split",
            "exec open --placement popup",
        ]
    );
    let toggled = "press('annotate_last', 'block:agent', { placement = 'tab' }, 'client:mac')";
    assert_eq!(
        run(lua, "tab-toggle", "{ keys = false, resume = false, toggle = true }", toggled),
        ["exec last --from-app --placement tab", "queue session.select session:s window:review"]
    );
}

#[test]
fn a_rex_without_client_queue_opens_the_tab_as_before_without_an_error() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "rex.client = nil\n\
                 press('annotate_last', 'block:agent', { placement = 'tab' }, 'client:mac')\n\
                 rex.client = { queue = function() error('queue refused') end }\n\
                 press('annotate_last', 'block:agent', { placement = 'tab' }, 'client:mac')";
    assert_eq!(
        run(lua, "no-queue", "{ keys = false, resume = false }", steps),
        ["exec last --placement tab", "exec last --from-app --placement tab"],
        "no error is logged"
    );
}

#[test]
fn a_tab_the_app_is_asked_to_show_leaves_the_tab_after_it_to_the_app() {
    let Some(lua) = lua() else {
        eprintln!("no Lua on PATH; skipping");
        return;
    };
    let steps = "press('annotate_last', 'block:agent', { placement = 'tab' }, 'client:mac')\n\
                 press('annotate_last', 'block:agent', {}, 'client:mac')\n\
                 press('annotate_last', 'block:agent', { placement = 'tab' }, 'client:cli', 'api')\n\
                 press('annotate_last', 'block:agent', { placement = 'split' }, 'client:mac')";
    assert_eq!(
        run(lua, "from-app", "{ keys = false, resume = false }", steps),
        [
            "exec last --from-app --placement tab",
            "queue session.select session:s window:review",
            // No placement: the config may say tab, so the launcher is told too.
            "exec last --from-app",
            // No app ran it: the review shows the agent again itself when it ends.
            "exec last --placement tab",
            "exec last --placement split",
        ]
    );
}
