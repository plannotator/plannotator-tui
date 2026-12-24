# Rex

This page covers Rex Annotate, which runs plannotator-tui inside
[Rex](https://www.superlogical.com/rex).

## Set up

```sh
plannotator-tui rex install    # writes ~/.config/rex/plannotator/annotate.lua
```

Add the line it prints to `~/.config/rex/init.lua`, then reload Rex:

```lua
require("plannotator.annotate").setup{}
```

```sh
rex config reload
```

`rex install` never edits `init.lua`. It writes the module beside it: under `$REX_CONFIG`'s
folder when that is set, else `$XDG_CONFIG_HOME/rex`, else `~/.config/rex`. The module names
this binary by its full path, because Rex runs actions with a bare `PATH`. Run `rex install`
again after you upgrade plannotator-tui. `--dry-run` shows what it would write; `--print`
writes the module to stdout.

Send goes to the agent in the pane the review was opened from:
`Send 3 new ▸ claude in a1d6db (E)`.

## Actions

| Key | Action (`rex do …`, palette: Annotate) | Opens |
|---|---|---|
| `Shift+Cmd+O` | `annotate_last` | the agent's recent replies |
| `Alt+Shift+Cmd+O` | `annotate_newest` | the agent's newest reply, with no picker |
| `Ctrl+Cmd+O` | `annotate_open` | the pane's folder |
| `Ctrl+Cmd+P` | `annotate_review_pick` | the [change picker](code-review.md#pick-what-to-review) for the pane's repository |
| | `annotate_gate` | the pane's folder, with **Approve** |
| | `annotate_terminal` | the pane's recent output |
| | `annotate_find` | the newest `.md` file the pane's output names |
| | `annotate_review` | a [code review](code-review.md) of the pane's uncommitted changes |

The module binds these keys. Rex for Mac binds none of them by default.

## Options

```lua
require("plannotator.annotate").setup{
  placement = "popup",   -- tab | split | popup; default: [rex] placement, else tab
  toggle = true,         -- with popups: the key also hides and shows the popup
  keys = { annotate_gate = "ctrl+cmd+a", annotate_last = false },
  resume = false,        -- don't let Rex reopen reviews after a restart
  -- bin = "/path/to/plannotator-tui",
}
```

- `keys = false` binds no keys. The actions stay in the palette.
- A key you give one action is taken from the action that had it by default.
- A key you bind yourself with `rex.bind` wins when that line comes after `setup{}`.

A key can have its own placement and toggle:

```lua
rex.bind("shift+cmd+o", "annotate_last", { placement = "popup", toggle = true })
-- or: setup{ keys = { annotate_last = { key = "shift+cmd+o", placement = "popup" } } }
```

A table without `key` keeps the action's default key. For an action with no default key,
`setup{}` stops with an error.

With `toggle`, the first press opens the review in a popup. A press while the popup has focus
minimizes it; the review keeps running. A press in the reviewed pane brings it back. Each pane
keeps one popup per action. The module forgets its popups when Rex reloads its config. Toggle
needs `session.set_layer_state`, which Rex preview.23 and preview.26 have. Without it, every
press opens a new review.

## Placement

```toml
# ~/.config/plannotator-tui/config.toml
[rex]
placement = "tab"   # tab (full size, default) | split | popup
```

A tab is a new Rex window in the agent's session, named `Annotate · ` and what it reviews. When
the review ends, Rex closes the tab. If you opened it with a key or from the palette, Rex picks
the tab to show next. If a shell or an agent opened it, focus returns to the pane it came from,
unless you have moved to another tab. Earlier releases opened a split by default; set
`placement = "split"` to keep that.

## Launchers

The actions run these. A script or an agent can run them too.

```sh
plannotator-tui rex last [--newest]
plannotator-tui rex open [file.md | folder] [--gate [--result-file <path>]]
plannotator-tui rex terminal [--lines N] [--print]
plannotator-tui rex find [--lines N]
plannotator-tui rex review [--staged | --unstaged | --base REF | --commit SHA | PR | --pick] [--gate]
```

| Flag | Effect |
|---|---|
| `--block <id>` | The pane to review. Default: `REX_BLOCK`, so an agent that runs a launcher reviews itself. |
| `--session <id>` | The Rex session. Default: `REX_SESSION`, else the one `REX_BLOCK` is in. |
| `--placement split\|popup\|tab` | Overrides the config. |
| `--paste` | Put the feedback in the agent's prompt without pressing Enter, and focus the agent's pane. |

A popup launch prints the popup's Rex layer ID on stdout. A tab launch prints the window ID.

`rex review` fails before any pane opens when the folder is not in a repository, or when the
scope you named has no changes. `--pick`, or no scope with nothing to review, opens the change
picker.

## Sending

`P` lists every other agent Rex runs, the ones in the review's window first. A review you start
yourself in a Rex pane asks which agent on the first Send. See
[Sending feedback](sending.md#choose-the-agent).

The agent is the one the pane reports to Rex (such as `pi` or `claude-code`), else the one its
process is named after. A pane with no agent copies instead.

Send needs the agent to report its state to Rex (Claude Code, Codex and pi do). Until it has,
the review copies instead; `--paste` still works. While Rex reports the agent blocked on a
prompt, nothing is sent and `E` retries.

Rex does not tell programs its theme. With a light Rex theme, set `[ui] theme = "light"`.

Everything works with the app's Remote Control setting off.

## Status and resume

While a review is open, it marks its tab as waiting on you with Rex's
[Program Status Protocol](https://www.superlogical.com/rex/docs/build/program-status)
(OSC 7501). Only a terminal the review draws on directly gets this; tmux and Herdr do not pass
it on.

With Rex's [Program Resume Protocol](https://www.superlogical.com/rex/docs/build/program-resume)
(OSC 7577), a Rex that restarts reopens file, folder and code reviews in the same pane. A code
review comes back as `review <folder> <scope flags>`. These do not come back:

- reviews run with `--gate`, `--json` or `--result-file`;
- reviews Pi drives (Pi resumes itself);
- agent replies and terminal output;
- code reviews a launcher opened;
- a pull request given without `--pr` (`review 12`, `review #12`, a link).

Quitting clears the record; a hang-up or crash keeps it.

Rex reruns only commands its trust rules allow. `setup{}` adds these rules under your home
folder:

- `resume.trust.plannotator-annotate`
- `resume.trust.plannotator-annotate-review`
- `resume.trust.plannotator-annotate-path`
- `resume.trust.plannotator-annotate-review-path`

`setup{ resume = false }` leaves them out. To turn one off, set it to `false` after `setup{}`:

```lua
rex.set("resume.trust.plannotator-annotate-review", false)
```

The rules need `rex.set` and `rex.match` (preview.26). If you pasted `resume.trust.plannotator-tui*`
rules from an earlier README, delete them.

To see what Rex would rerun in a pane, run
`rex block call -b "$REX_BLOCK" program_resume_records` there.
