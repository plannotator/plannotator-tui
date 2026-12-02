# Spec: plannotator-tui inside Herdr

Status: implemented for #1, #3, #4, #6 and the Send button (2026-08-28); #5 waits for
`plannotator-tui last`. Verified live against Herdr 0.8.2 in a disposable named session; see
`docs/decisions.md` 12–13 for what was exercised.

## The shape

Herdr never renders plannotator-tui. It does four things for it: **opens it in a pane** with the
right file and the right context, **tells it which agent** to send feedback to, **routes
clicks and keys** to it, and **delivers feedback** into an agent's pane. plannotator-tui stays a
standalone app; the plugin is a manifest plus a few shell lines. Delivery is the seam from
decision 11: `HerdrAgent { pane }` = `$HERDR_BIN_PATH agent prompt <pane> <feedback>`.

## Five ways in

| # | Who starts it | How the file is chosen | How the target agent is known | Herdr mechanism |
|---|---|---|---|---|
| 1 | Human, keybind | The tree: plannotator-tui opens on the pane's cwd in folder mode with the tree focused — that *is* the file dialog | `HERDR_PLUGIN_CONTEXT_JSON.focused_pane_id` (the agent's pane, snapshotted before plannotator-tui's pane spawns) | `[[keys.command]] type="plugin_action"` → action → `plugin pane open --placement overlay` |
| 3 | **Agent**, via a skill | The agent wrote the plan to a file and names it | The agent passes its own `$HERDR_PANE_ID` | agent runs `herdr plugin pane open … --placement split --target-pane $HERDR_PANE_ID --env …` |
| 4 | Human, Ctrl-click | The clicked `file://…md` link the agent printed (OSC 8) | focused pane at click time | `[[link_handlers]]` → action → pane open |
| 5 | Human, keybind | The agent's **last message**, extracted from its transcript | focused pane; the agent process pid from `herdr pane process-info` finds the session file directly | action → `plannotator-tui last --deliver-to <pane>` (phase 4 hosts crate) |
| 6 | Human, quick | One file, in a **popup** (modal, no pane id) | same as 1 | `[[panes]] placement="popup"` — a second entrypoint for "review this one thing and send" |

Not built: a Herdr-side path prompt. Herdr has no input dialog for plugins; a popup picker
that then opens a pane runs into the popup singleton (`ui_busy`, needs a detached helper).
The tree-as-dialog in #1 is the same gesture with none of that.

## The contract between the manifest and the app

Environment the pane command reads, in precedence order:

```
PLANNOTATOR_TUI_FILE          file or folder to open       (explicit, from an action or the agent)
PLANNOTATOR_TUI_DELIVER_TO    pane id to send feedback to  (explicit)
HERDR_PLUGIN_CONTEXT_JSON
  .focused_pane_id      fallback delivery target: the agent's pane when a human triggered it
  .focused_pane_agent   shown in the footer: "send → claude in w1:p2"
  .workspace_cwd        fallback folder for #1
  .clicked_url          #4
HERDR_ENV=1             selects HerdrAgent delivery; absent → clipboard
HERDR_BIN_PATH          the herdr binary (fallback: `herdr` on PATH)
```

`plannotator-tui` resolves: `PLANNOTATOR_TUI_FILE` → `clicked_url` (as a path) → `workspace_cwd`. Delivery: `PLANNOTATOR_TUI_DELIVER_TO` → `focused_pane_id` →
clipboard. The footer always names the target before the user presses `E` or `S`.

## Manifest

```toml
id = "plannotator-tui"
name = "plannotator-tui"
version = "0.2.0"
min_herdr_version = "0.8.0"
platforms = ["macos", "linux"]

[[build]]
command = ["bash", "herdr/install.sh"]          # prebuilt binary per platform, checksummed

[[panes]]                                       # #1 #3 #4: a real pane
id = "doc"
title = "plannotator-tui"
placement = "overlay"
command = ["sh", "-c", "exec \"$HERDR_PLUGIN_ROOT/bin/plannotator-tui\" \"${PLANNOTATOR_TUI_FILE:-$PWD}\""]

[[panes]]                                       # #6: quick modal review
id = "quick"
title = "plannotator-tui"
placement = "popup"
width = "90%"
height = "85%"
command = ["sh", "-c", "exec \"$HERDR_PLUGIN_ROOT/bin/plannotator-tui\" \"${PLANNOTATOR_TUI_FILE:-$PWD}\""]

[[actions]]                                     # #1
id = "open"
title = "Annotate: open here"
contexts = ["workspace", "pane"]
command = ["bash", "herdr/open.sh"]             # pane open doc, cwd from context, tree focused

[[actions]]                                     # #4 target
id = "open-link"
title = "Annotate: linked file"
contexts = ["pane"]
command = ["bash", "herdr/open.sh", "--from-link"]

[[link_handlers]]
id = "markdown-file"
title = "Annotate this file"
pattern = "^file://.*\\.(md|markdown|mdx)$"
action = "open-link"

[[actions]]                                     # #5
id = "last"
title = "Annotate: agent's last message"
contexts = ["pane"]
command = ["bash", "herdr/last.sh"]
```

`open.sh` is ~20 lines: read the context JSON, pick the file per the precedence above, then
`exec "$HERDR_BIN_PATH" plugin pane open --plugin annotate --entrypoint doc --focus
--cwd "$folder" --env PLANNOTATOR_TUI_FILE="$file" --env PLANNOTATOR_TUI_DELIVER_TO="$pane"`.

Keybindings the user adds (Herdr has no manifest keybindings):

```toml
[[keys.command]]
key = "prefix+a"
type = "plugin_action"
command = "plannotator-tui.open"

[[keys.command]]
key = "prefix+l"
type = "plugin_action"
command = "plannotator-tui.last"
```

## The agent side (#3): one skill

`skills/plannotator-tui/SKILL.md`, installed like Herdr's own skill. The whole instruction:

> When you want the human to review a plan or document: write it to a file, then run
> `herdr plugin pane open --plugin annotate --entrypoint doc --placement split
> --direction right --target-pane "$HERDR_PANE_ID" --focus --env PLANNOTATOR_TUI_FILE=<path>
> --env PLANNOTATOR_TUI_DELIVER_TO="$HERDR_PANE_ID"`, and **end your turn**. The review arrives
> as your next user message, as numbered annotations (`# Annotations on <file>`, `## Annotation 1 (line 12)`).
> Address each item. Only when `HERDR_ENV=1`.

The agent never waits on plannotator-tui and never parses its output. Feedback is a normal turn.

## The Send button

Herdr is mouse-first, so sending is a visible control, not only a key. The rail header
holds one button whose label names the target and the count, and whose existence is
decided by the same rule as the footer:

```
target is an agent pane   →  [ Send 3 to claude ▸ ]     click or E
target is the clipboard   →  [ Copy 3 as feedback ]     click or E
no annotations yet        →  button shown in muted grey, says "nothing to send"
```

After a send the button reads `Sent ✓ ▸ claude` (`Copied ✓` for the clipboard) in a quiet
green until there is something new to send, then counts again. On `agent_blocked` it reads
`claude at a dialog · retry (E)` in amber and stays clickable so a second click retries.
The button, `E` and `S` call the same `App::send`; there is no second
path. In a reply review, `S` then quits unless something is still unsent. Dropped: #2
(selection), it was a worse #4 and a worse #5.

## Delivery

`HerdrAgent::deliver`: `$HERDR_BIN_PATH agent prompt <pane> <feedback>`. Verified
semantics: the text is one argument; Herdr encodes it with the pane's live bracketed-paste
mode and sends Enter 300 ms later, so multi-line feedback is safe. Outcomes the app shows:

- `ok` → `sent 3 annotations → claude in w1:p2`.
- `agent_blocked` (the agent is at a dialog) → not sent; status says so; `E` or `S` again retries,
  and `S` leaves the window open. Nothing is copied: the notes stay pending for the retry
  (decision 13, amended 2026-11-19).
- `agent_not_found` / pane closed → clipboard, status names it.

`q` with unsent annotations asks once: `send to claude in w1:p2? (y/n/esc)`. In a reply
review `S` is `q` then `y` on one key; both call one helper, so they close on the same rule.

## Placement: full screen or beside the agent

Verified geometry (`src/ui.rs::desktop_tab_bar_and_terminal_area`, `src/popup_size.rs`,
`src/app/input/navigate.rs::spawn_overlay_argv_command`): the largest region any plugin
pane can occupy is the tab's **pane area** — everything except Herdr's sidebar and tab bar.
Two placements reach it:

- **overlay**: a real pane, zoomed over the whole pane area no matter how many panes the
  tab has; Herdr restores the previous zoom and focus when it exits. Not modal: prefix keys,
  sidebar toggle, and tab switching still work, so the user can collapse the sidebar with
  their own `toggle_sidebar` key for an edge-to-edge review.
- **popup** at `width = "100%"`, `height = "100%"`: the same area minus a one-cell border,
  drawn as a floating box. Modal, singleton, swallows Escape and the prefix key, no pane id.

Neither can cover the sidebar or tab bar; no plugin API collapses the sidebar (only the
user's key or `ui.sidebar_start_collapsed`). If that matters it is a Herdr feature request.

So "full-screen popover" = **overlay**, and it is the default. The user preference is one
line in plannotator-tui's own config (read by `open.sh`; there is no per-user manifest config):

```toml
# ~/.config/plannotator-tui/config.toml
[herdr]
placement = "overlay"   # overlay | split | popup
```

- **overlay** (default): full pane area, restores on exit.
- **split**: beside the agent; both visible; you watch the agent react to the review. The
  agent's skill (#3) uses split by default because watching the reaction is the point.
- **popup**: modal quick review. Kept because it costs one manifest entry; not recommended
  for folder sessions.

## Verified vs to confirm

Verified in Herdr source: overlay/split context is snapshotted before the new pane spawns
(`src/app/api/plugins/panes.rs:51`); `agent prompt` semantics; `file://` OSC 8 links reach
link handlers (`src/app/input/mod.rs:598-617`); actions have no TTY; popup is a singleton
that returns `ui_busy` outside plain terminal mode; `--env` cannot override `HERDR_*`.

To confirm live, in your terminal: mouse drag inside an overlay pane (selection UX depends
on it); `agent prompt` into Claude Code with a multi-paragraph feedback body.

## Order of work

1. `HerdrAgent` delivery + env resolution in the app (~80 lines, decision 11).
2. Manifest + `open.sh` + keybinding docs: #1, #4, #6.
3. The skill file: #3.
4. #5 after the hosts crate exists (phase 4).

## Implementation contract (phase 3)

Verified 2026-08-28 against Herdr 0.8.2 source. Anything below that names a Herdr flag,
env var, or JSON field was read from `src/cli/plugin.rs`, `src/cli/agent.rs`,
`src/app/api/plugins/{panes,mod,context}.rs`, `src/api/schema/plugins.rs`, `src/cli.rs`.

### Herdr facts the code relies on

- `herdr plugin pane open --plugin ID --entrypoint ID [--placement overlay|split|popup]
  [--width N|N%] [--height N|N%] [--target-pane ID] [--direction right|down|...] [--cwd DIR]
  [--env K=V]... [--focus|--no-focus]`. `--placement` overrides the manifest's placement, so
  one `doc` entrypoint serves every placement. `--env` cannot set `HERDR_*` keys.
- The pane process gets `HERDR_ENV=1`, `HERDR_BIN_PATH`, `HERDR_PLUGIN_ID`,
  `HERDR_PLUGIN_ROOT`, `HERDR_PLUGIN_CONFIG_DIR`, `HERDR_PLUGIN_STATE_DIR`,
  `HERDR_PLUGIN_CONTEXT_JSON`, plus every `--env`. Actions get the same set.
- `HERDR_PLUGIN_CONTEXT_JSON` fields (all optional, omitted when null): `workspace_id`,
  `workspace_cwd`, `tab_id`, `focused_pane_id`, `focused_pane_cwd`, `focused_pane_agent`,
  `focused_pane_status`, `selected_text`, `invocation_source` (`keybinding`|`api`|`cli`|…),
  `clicked_url`, `link_handler_id`. The snapshot is taken before the new pane spawns.
- Keybinding: `[[keys.command]] type = "plugin_action" command = "plannotator-tui.open"`.
- `herdr agent prompt <pane-id|agent-name> <text>`: stdout JSON + exit 0 on success; stderr
  `{"id":…,"error":{"code":…,"message":…}}` + exit 1 on failure. Codes we handle:
  `agent_blocked` (at a dialog), `agent_not_ready`, `agent_not_found`, `empty_agent_prompt`.
- Ordinary panes (where an agent runs) have `HERDR_ENV=1` and `HERDR_PANE_ID`; do not
  assume `HERDR_BIN_PATH` there — fall back to `herdr` on `PATH`.
- `herdr plugin link <dir>` registers a local plugin directory (dev install).

### Environment read by plannotator-tui

```
PLANNOTATOR_TUI_FILE            file or folder to open (launcher → pane)
PLANNOTATOR_TUI_DELIVER_TO      pane id feedback goes to (launcher → pane)
PLANNOTATOR_TUI_DELIVER_AGENT   agent name for the label, e.g. "claude" (launcher → pane)
PLANNOTATOR_TUI_PLACEMENT       overlay | split | popup; beats the config file
PLANNOTATOR_TUI_GATE            1: a gated review with Approve (launcher → pane; decisions 17, 18)
PLANNOTATOR_TUI_RESULT_FILE     where a gated review publishes its decision (launcher → pane)
PLANNOTATOR_TUI_CONFIG          path of the config file; beats XDG
HERDR_*                   as above; HERDR_PANE_ID inside the pane is plannotator-tui's OWN pane
```

Inside the app the delivery target is: `PLANNOTATOR_TUI_DELIVER_TO` → context `focused_pane_id`
when `focused_pane_agent` is set → none (clipboard). `HERDR_PANE_ID` is never a target
inside the app. The launcher (below) is the only place `HERDR_PANE_ID` means "the caller".

### Config

`$PLANNOTATOR_TUI_CONFIG` → `$XDG_CONFIG_HOME/plannotator-tui/config.toml` → `~/.config/plannotator-tui/config.toml`.
Missing file = defaults. Unknown keys are errors that name the key. `plannotator-tui config`
prints the path and the effective values.

```toml
[herdr]
placement = "overlay"        # overlay | split | popup
split_direction = "right"    # right | down; split only
popup_width = "90%"          # popup only; cells or percent
popup_height = "85%"
```

### The launcher: `plannotator-tui herdr open [PATH] [--placement P] [--deliver-to PANE] [--gate] [--result-file PATH]`

One command for humans (via the manifest actions) and agents (via the skill). It reads
the env above, resolves, and execs `herdr plugin pane open`. Resolution, in order:

- file: `PATH` → `clicked_url` if `file://` → `focused_pane_cwd` → `workspace_cwd` → cwd.
- deliver-to: `--deliver-to` → context `focused_pane_id` when `focused_pane_agent` is set →
  `HERDR_PANE_ID` (the caller: an agent running the skill from its own pane).
- split target pane: the deliver-to pane → `focused_pane_id` → `HERDR_PANE_ID`.
- placement: `--placement` → `PLANNOTATOR_TUI_PLACEMENT` → config → overlay.

It passes `PLANNOTATOR_TUI_FILE`, `PLANNOTATOR_TUI_DELIVER_TO`, `PLANNOTATOR_TUI_DELIVER_AGENT` explicitly so
the pane never has to guess. `argv` construction is a pure, tested function.

`--gate` adds `PLANNOTATOR_TUI_GATE=1`: the pane shows Approve beside Send, and the review ends
with one decision (decision 17). Approve delivers `The user approved.`, or Plannotator's
approved-with-notes message when unsent notes ride along; Send delivers the numbered feedback
as it always does; quitting delivers nothing. `--result-file PATH` (needs `--gate`) is resolved
against the launcher's directory, checked before the pane opens (the folder must exist, the
file must not), and passed as `PLANNOTATOR_TUI_RESULT_FILE`; the pane publishes
`{"decision":…,"feedback":…}` there atomically when the review ends. The launcher returns
once the pane is open, so a script waits for the file, not for the exit code.

### `plannotator-tui herdr terminal [--lines N] [--placement P] [--deliver-to PANE] [--print]`

Reviews a pane's recent output. The pane is the context's `focused_pane_id` (from an action),
else `HERDR_PANE_ID` (the caller). The launcher runs
`herdr pane read <pane> --source recent-unwrapped --lines N --format text` (default 200;
Herdr caps at 1000) and fails before any pane opens when the read fails or the cleaned text is
empty. Unwrapped lines are the program's own, so a split that narrows the pane does not
re-break them. Delivery and placement resolve as for `last`; a split opens beside the reviewed
pane. It passes `PLANNOTATOR_TUI_TERMINAL_PANE` and `PLANNOTATOR_TUI_TERMINAL_LINES` instead of
`PLANNOTATOR_TUI_FILE`, and the doc pane reads the pane again when it starts.

The document is one fenced `text` block (the fence outlasts any backtick run in the output),
with escape sequences, control characters, trailing whitespace and surrounding blank lines
removed. Code blocks clip rather than wrap, so lines wider than the view are broken when the
pane opens: at a space when one fits, else inside the token. Feedback quotes rejoin a break
inside a token without a space (so a long path reads as printed), and carry no `(line N)`
label, which would count wrapped rows rather than output lines. It is transient (`Provenance::Stdin`): no sidecar, history, or drafts.
`--print` writes the document to stdout and opens nothing.

### Modules and ownership

```
crates/plannotator-tui/src/config.rs          Config, HerdrConfig, Placement, SplitDirection,
                                        config_path(), Config::load(), Config::parse()
crates/plannotator-tui/src/herdr/mod.rs       pub(crate) mod context; pub(crate) mod launch;
crates/plannotator-tui/src/herdr/context.rs   HerdrContext (serde of the context JSON),
                                        HerdrEnv::from_env(), Target { pane, agent }
crates/plannotator-tui/src/herdr/launch.rs    Launch, plan(), plan_terminal(), argv(), run()
crates/plannotator-tui/src/herdr/terminal.rs  read(), clean(), wrap(), document(): pane output as a review
crates/plannotator-tui/src/delivery.rs        DeliveryError { Blocked, Unavailable, Failed },
                                        HerdrAgent { bin, pane, agent }, parse_response()
crates/plannotator-tui/src/store.rs           Record.deliveries, record_delivery(), all_delivered()
crates/plannotator-tui/src/app/mod.rs         SendState, send(), send_label(), is_agent target
crates/plannotator-tui/src/app/draw.rs        header Send button + geometry.send_button
crates/plannotator-tui/src/app/input.rs       button click, q → confirm when unsent
herdr/herdr-plugin.toml                 doc pane, open / open-link / last / terminal actions, link handler
skills/plannotator-tui/SKILL.md               the agent instruction (draft; not wired yet)
```
