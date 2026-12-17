# Pi

This page covers linking plannotator-tui with [Pi](https://github.com/earendil-works/pi)
sessions.

## Set up

```sh
plannotator-tui pi install   # copies the extension into ~/.pi/agent/extensions/
```

The extension goes into `$PI_CODING_AGENT_DIR/extensions/` when that is set. `--dry-run` shows
what it would do; `--print` writes the extension to stdout.

Restart your Pi sessions, or run `/reload` in each one. Run `pi install` again after you
upgrade plannotator-tui: the binary does not notice an older extension.

## Send to Pi

Press `P` in a review and choose a Pi session (see
[Sending feedback](sending.md#choose-the-agent)). Send (`E`) then delivers the review to that
session as a user message. A busy Pi reads it once its current work is done.

From the shell:

```sh
plannotator-tui pi list [--json]                         # running sessions
plannotator-tui pi send --session <id or name> < feedback.md
```

`--session` matches an id, an id prefix or a name. `pi send` exits 69 when no session matches
or the session has closed, so it works as a [delivery command](other-agents.md):

```sh
PLANNOTATOR_TUI_DELIVER_CMD='plannotator-tui pi send --session my-session' plannotator-tui plan.md
```

## In Pi

| Pi gets | Does |
|---|---|
| Tool `plannotator_tui_note` | Leaves a note on text in a file you have open, or on a changed line in a code review. The note shows `pi · <session name>` and is sent with the rest of your review. |
| Command `/plannotator-review` | Runs `plannotator-tui review --pick` in Pi's terminal, in the session's folder. You pick what to review, and Send goes back to this session. Pi's screen returns when the review quits. |
| Command `/plannotator-tui` | Lists the running plannotator-tui apps and their files. |

`PLANNOTATOR_TUI_BIN` names the binary `/plannotator-review` runs, else `plannotator-tui` on
`PATH`. If the review cannot find the Pi session when you Send, it copies the feedback instead
of sending it anywhere else.

## How it connects

Each side lists itself in `clients/plannotator-tui/sessions/` in the
[data folder](data.md) and listens on 127.0.0.1 with a secret token. Nothing leaves your
computer. The protocol is in [spec-pi-link.md](spec-pi-link.md) and the extension in
[`integrations/pi/`](../integrations/pi/).
