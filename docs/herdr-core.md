# herdr-core

This page covers using plannotator-tui with [herdr-core](https://github.com/herdrdev/herdr-core)
(`hc`) and its window, [herdr-app](https://github.com/herdrdev/herdr-app).

Neither has Herdr's plugins, so you start a review with a command. Run it in an hc terminal:

```sh
plannotator-tui hc last [--newest] [--session <transcript>]   # the agent's replies
plannotator-tui hc open [file.md | folder]                    # a document, or the terminal's folder
plannotator-tui hc open plan.md --gate [--result-file <path>] # adds Approve; see the gate page
plannotator-tui hc review [--staged | --unstaged | --base REF | --commit SHA | PR | --pick] [--gate]
```

Each command starts plannotator-tui in a terminal of its own, named `annotate-<terminal>`, and
shows it in herdr-app. The terminal is removed when the review ends. One review per terminal
at a time.

| Flag | Effect |
|---|---|
| `--terminal <t>` | The terminal to review, by address or name. Default: `HC_TERMINAL_ID`, so an agent that runs a launcher reviews itself. |
| `--placement overlay\|split\|popup` | `overlay` and `popup` show it over the tab; `split` in a pane beside the focused one. Default: [`[herdr] placement`](config.md#herdr). |
| `--session <transcript>` | For `hc last`: the transcript file to read. |

`hc review` reviews the git repository of the terminal's folder. It fails before any terminal
starts when the folder is not in a repository, or when the scope you named has no changes.
`--pick`, or no scope with nothing to review, opens the
[change picker](code-review.md#pick-what-to-review). See [Approval gate](gate.md) for `--gate`.

## Theme

The review waits until herdr-app shows it, for up to 3 seconds, so it can read your terminal
colours. If herdr-app does not answer, the launcher prints the reason and the `hc attach`
command, and the review starts without your colours. Set [`[ui] theme`](config.md#ui) for that
case.

## Sending

Send uses `hc send` to make the review the agent's next message:
`Send 3 new ▸ pi in t7 (E)`. A terminal with no agent copies instead.

Send needs the agent to still be the terminal's foreground program, and to have reported its
state to hc (OSC 7501). `hc send` also refuses an agent that reports it is blocked. Either way
nothing is copied, and `E` retries.

The feedback goes to `hc send` as one argument, so the operating system limits its size. A
review that is too long is copied instead, and the footer says why.

## Limits

- hc has no exact session for an agent, so `hc last` reads the newest transcript in the agent's
  folder. If another agent in that folder wrote more recently, name the right one with
  `--session`.
- Terminals on another machine are not supported yet.
- Reviews of a terminal's recent output are not supported yet.
- `P` does not list herdr-core agents. You reach them only through these launchers.
