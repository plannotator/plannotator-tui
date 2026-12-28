# Agent replies

This page covers `plannotator-tui last`: annotating your coding agent's recent replies.

```sh
plannotator-tui last            # pick one of the agent's recent replies
plannotator-tui last --newest   # open the newest reply at once
```

`last` finds the transcript of the agent that launched your shell and shows a picker of its
recent replies. Each row shows the reply's time and first line and, dimmed, the start of the
prompt it answers. The open reply quotes that prompt above it, dimmed, in up to four rows.
Press `L` to expand it, then press `L` again to collapse; the setting stays when stepping
between replies and keeps at least six rows for the reply when there is room. The quote is not
part of the review and is not sent.

In a reply:

| Key | Does |
|---|---|
| `[` / `]` | The next older or newer reply, without the picker. |
| `L` | Expand or collapse the quoted prompt, within the available space. |
| `p` | Back to the picker. |
| `M` | Comment on the whole reply. See [Comment on the whole document](documents.md#comment-on-the-whole-document). |
| `S` | Send and close. See [Sending feedback](sending.md#agent-replies). |

A reply review keeps its notes in memory only. The feedback you send or copy is still added to
the [feedback archive](data.md#feedback-archive).

## Supported agents

| Agent | `--host` |
|---|---|
| Claude Code | `claude` |
| Codex | `codex` |
| pi | `pi` |
| Oh My Pi | `omp` |
| GitHub Copilot CLI | `copilot` |
| Droid | `droid` |
| Hermes CLI | `hermes` |
| OpenCode (1 and 2) | `opencode` |
| Command Code | `cmd` |
| Antigravity CLI | `agy` |
| Grok Build (1 and 2) | `grok` |
| Devin CLI | `devin` |

Inside a shell Devin runs, name it yourself: `plannotator-tui last --host devin`. We found
nothing there that lets `last` detect it.

## Flags

| Flag | Effect |
|---|---|
| `--host <name>` | Use this agent instead of detecting it. |
| `--pid N` | Use the agent with this process id. |
| `--session <transcript>` | Read this transcript file. Its format is detected when no `--host` is given. |
| `--session-id <id>` | Use the session with this id. |
| `--stdin` | Read a document from stdin instead. |
| `--newest` | Open the newest reply. `p` still opens the picker. |
| `--pick N` | Offer N replies in the picker. Default: 25, or `[last] pick`. |
| `--print` | Write the newest reply to stdout and exit 0, even on failure. For hooks and scripts. |

`--session` and `--session-id` win over `--pid`. On Linux, an explicit Codex `--pid` selects the
rollout that process opened. If it cannot tell which one, `last` fails instead of guessing.

## Claude Code profiles

Claude Code sessions are looked up in `CLAUDE_CONFIG_DIR`, else `~/.claude`. If you run several
profiles, list them in the [config file](config.md#last):

```toml
[last]
claude_profile_dirs = ["~/.claude-max", "~/.claude-work"]
```

They are searched after that folder: by session id, by the agent's process id
(`sessions/<pid>.json`), then by folder. When the transcript comes from a listed profile, the
status line names it.

Inside Herdr, Rex and herdr-core, see [Herdr](herdr.md#finding-the-agents-transcript) for how
the pane finds the agent's transcript.
