# Other agents

This page covers sending feedback to any agent through a delivery command: tmux, a script, or
another agent's CLI.

Name a command that takes the feedback on stdin:

```sh
export PLANNOTATOR_TUI_DELIVER_CMD='tmux load-buffer - && tmux paste-buffer -p -t agent && tmux send-keys -t agent Enter'
```

Or, for every review:

```toml
# ~/.config/plannotator-tui/config.toml
[deliver]
command = "~/bin/send-to-agent"
```

The environment variable wins over the file. Send (`E`) then runs the command, and the header
names it by its first word: `Send 3 new ▸ cmd · tmux (E)`.

## How it runs

- The value is one shell command line: `sh -c` on macOS and Linux, `cmd /S /C` on Windows.
  Pipelines, `&&` and variables work.
- The feedback is on stdin: the same text `E` would copy.
- `PLANNOTATOR_TUI_REVIEW_PATH` holds the file or folder under review, when there is one.
- The command inherits the review's environment.
- The review waits for the command and stops it after 30 seconds. A child left running in the
  background (`cmd &`) does not hold the review up.

## Exit status

| Exit | Means | The review |
|---|---|---|
| `0` | delivered | Marks the notes sent. The first line on stdout, if any, joins the status. |
| `75` | the agent cannot take a message now, for example it is at a dialog | Keeps the notes pending and copies nothing. `E` retries. |
| `69` | there is no agent to send to | Copies the feedback. `E` retries. |
| other | the send failed | Shows the first line of stderr. `E` retries. |

75 and 69 are `EX_TEMPFAIL` and `EX_UNAVAILABLE` from `sysexits.h`. For 75 and 69, the first
line of stderr (else stdout) says why in the status.

## Precedence

- A target a Herdr, Rex or herdr-core launcher named comes first. The command replaces the
  clipboard everywhere else.
- `P` can still switch Send to another agent.
- A gated document review (`--gate`) with no launcher gives its decision to whoever ran it, not
  to the command.
- A gated code review (`review --gate`) sends its approval to the command. With no command, it
  prints the approval.

For Pi, `plannotator-tui pi send` is already such a command; see [Pi](pi.md).
