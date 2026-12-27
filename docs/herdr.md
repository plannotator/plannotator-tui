# Herdr

This page covers using plannotator-tui inside [Herdr](https://herdr.dev).

## Set up

Install the [Herdr Annotate](https://github.com/plannotator/herdr-annotate) plugin. It bundles
plannotator-tui and opens it in a pane:

| Key | Opens |
|---|---|
| `prefix+d` | the documents in the focused pane's folder |
| `prefix+shift+o` | the agent's recent replies, to pick one |
| `prefix+ctrl+o` | the agent's newest reply |

Send goes straight to the agent as its next message: `Send 3 new ▸ claude in w1:p2 (E)`. A
folder review sends one message for every file: `Send 3 new across 2 files`.

To open a `file://…md` link in Annotate with ctrl-click, install the add-on:

```sh
herdr plugin install plannotator/herdr-annotate/links
```

The `herdr/` folder in this repository is the development manifest. Use Herdr Annotate instead.

Watch it inside Herdr: [demo](https://x.com/plannotator/status/2093419561077154287).

Copies use OSC 52, so on Herdr 0.9.0 they reach your own machine even when the app runs on a
remote server. Herdr Annotate's global `copy-context` and `copy-archive` actions do not,
because they run outside a pane.

## Placement

```toml
# ~/.config/plannotator-tui/config.toml
[herdr]
placement = "overlay"   # overlay (full tab, default) | split | popup
```

`split_direction`, `popup_width` and `popup_height` tune a split or a popup; see
[Configuration](config.md#herdr). `--placement` or `PLANNOTATOR_TUI_PLACEMENT` override the
file.

Actions forwarded by Herdr Mirror open as a split when the placement is `overlay` and neither
override is set. Mirror does not keep overlays, and Herdr 0.8.2 opens an overlay in the
server's active tab, which can differ from the one you see.

## Launchers

Herdr Annotate's actions run these. A script or an agent can run them too.

```sh
plannotator-tui herdr open [file.md | folder] [--gate [--result-file <path>]]
plannotator-tui herdr last [--newest]
plannotator-tui herdr terminal [--lines N] [--print]
plannotator-tui herdr review [--staged | --unstaged | --base REF | --commit SHA | PR | --pick] [--gate]
```

All of them take `--placement overlay|split|popup` and `--deliver-to <pane>`, which names the
pane Send goes to.

| Command | Opens |
|---|---|
| `open` | A file, or the focused pane's folder. With `--gate`, see [Approval gate](gate.md#in-a-pane). |
| `last` | The agent's replies. `--newest` skips the picker. See [Agent replies](agent-replies.md). |
| `terminal` | The focused pane's last 200 lines of output (`--lines N` to change), as one code block. `--print` writes it to stdout instead. |
| `review` | A [code review](code-review.md) of the focused pane's repository, else the workspace's folder. macOS and Linux only. |

`review` fails before any pane opens when the folder is not in a repository, or when the scope
you named has no changes. With no scope and nothing to review, it opens the change picker.

The development manifest has `review` and `review-pick` actions with no key. Herdr manifests
cannot declare keys; bind one in Herdr.

## Finding the agent's transcript

Herdr starts the review pane in its own environment, not the agent's. So `herdr last` passes
on the variables that move an agent's transcripts: `CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
`COPILOT_HOME`, `FACTORY_CONFIG_DIR`, `PI_CODING_AGENT_DIR`, `PI_CODING_AGENT_SESSION_DIR`,
`ANTIGRAVITY_CLI_HOME`, `ANTIGRAVITY_APP_DATA_DIR`, `GROK_HOME`, `DEVIN_SESSIONS_DIR`,
`CHISEL_SESSION_DB`, `HERMES_HOME` and `OPENCODE_DB`. On macOS and Linux it uses the values the agent started with, when the system shows them.

If you run several Claude Code profiles and the pane looks in the wrong one, list them:

```toml
[last]
claude_profile_dirs = ["~/.claude-max", "~/.claude-work"]
```

The exact-session lookup needs the session id Herdr reports for the pane. Herdr's Claude Code
integration registers on `SessionStart`, so only sessions started after
`herdr integration install claude` report one. Without an id, `last` shows the newest
transcript for the folder and says so in the status line.

When the session has not replied yet, `last` opens a page that says so. Press `s` there to see
the pane's recent output. Any other failure inside Herdr shows the pane's recent output at
once, with the reason in the status line.
