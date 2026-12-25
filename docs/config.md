# Configuration

This page lists every setting in the config file and every environment variable.

## The file

plannotator-tui reads one TOML file, the first of:

1. `$PLANNOTATOR_TUI_CONFIG`
2. `%APPDATA%\plannotator-tui\config.toml` (Windows)
3. `$XDG_CONFIG_HOME/plannotator-tui/config.toml` (when that is an absolute path)
4. `~/.config/plannotator-tui/config.toml`

A missing file means defaults. Every key is optional. An unknown key or a bad value is an
error that names it. When the file does not load, the app starts with every default and the
footer says `config not loaded: …; using defaults`.

`plannotator-tui config` prints the file's path and every value in effect, keys included.

The app never writes this file. Choices you make in the app are remembered apart, in the data
folder (see [Where data lives](data.md)).

## `[ui]`

```toml
[ui]
theme = "auto"
doc_width = 80
max_width = 0
horizontal_margin = 0
comment_width = 48
notes_rail = "when-notes"
copy_on_select = true
```

| Key | Default | Values |
|---|---|---|
| `theme` | `auto` | `auto` asks the terminal for its background colour at startup and picks light or dark. `light` and `dark` skip the question. |
| `doc_width` | `80` | Width of the reading column, in columns. `0` lets the text fill the pane. `<` and `>` change it by 8 for the session. |
| `max_width` | `0` | Center the whole app in this many columns. `0` fills the terminal. |
| `horizontal_margin` | `0` | Blank columns on each side of the app. |
| `comment_width` | `48` | Widest the comment box gets. The minimum is 38; a narrower pane still narrows it. |
| `notes_rail` | `when-notes` | How the notes rail starts. `when-notes` shows it once there is a note, `shown` always, `hidden` never. |
| `copy_on_select` | `true` | Copy a mouse selection to the clipboard when you release the button. With `false`, press `y` to copy. |

`max_width` and `horizontal_margin` give way before the app drops below 80 columns.

On `auto`, a key you press while the app waits for the terminal's answer is lost. Set `light`
or `dark` if you type ahead. A terminal that does not answer gets the dark palette.
`PLANNOTATOR_TUI_THEME=light|dark` overrides `theme` for one run.

`z` hides or shows the notes rail, and the app remembers that choice for the next session. A
remembered choice wins over `notes_rail`.

## `[ui.blocks]`

A block is what `j`/`k` move between and `c`, `a`, `d` and `x` act on: a heading, a paragraph,
a code block, a quote, a table, a list item, or a definition-list term. This table sets, per
kind, whether a block is split into its items or kept whole.

```toml
[ui.blocks]
lists = "split"
quotes = "whole"
definitions = "split"
tables = "whole"
```

| Key | Default | Values |
|---|---|---|
| `lists` | `split` | `split`: each top-level item. `nested`: each item of nested lists too. `whole`: the list. |
| `quotes` | `whole` | `split`: each paragraph, list or code block in a quote. |
| `definitions` | `split` | `whole`: the definition list as one block. |
| `tables` | `whole` | `split`: the header and each row. |

`J` joins the list, quote, definition list or table under the cursor into one block. `K` splits
it. Both last until you close the file.

## `[colors]`

`[colors]` replaces single colour roles of the light or dark palette. A role you leave out keeps
its palette value. A colour is a name (`yellow`, `light-cyan`), a 256-colour index (`238`) or
`#rrggbb`.

```toml
[colors]
accent = "magenta"
comment-bg = "#3b3a1e"
```

| Role | Dark | Light | Used for |
|---|---|---|---|
| `accent` | `cyan` | `cyan` | focused borders and gutter, the open file, menu and picker frames |
| `heading` | `cyan` | `cyan` | every heading level |
| `comment` | `yellow` | `yellow` | comment titles, the comment box, commented rows in the gutter |
| `looks-good` | `green` | `green` | looks-good marks |
| `delete` | `red` | `red` | delete marks and struck-through text |
| `comment-bg` | `58` | `222` | tint under commented text |
| `looks-good-bg` | `22` | `157` | tint under looks-good text |
| `block` | `236` | `254` | the focused block and tree row |
| `toolbar` | `238` | `253` | the floating toolbar and idle header buttons |
| `cursor` | `240` | `238` | the keyboard cursor cell |
| `selection` | reverse video | `153` | a selection, a picker row, a menu row |
| `code` | `light-yellow` | `94` | inline code, and fenced code without a known language |
| `code-keyword` | `magenta` | `magenta` | keywords in fenced code |
| `code-string` | `green` | `28` | strings |
| `code-number` | `yellow` | `130` | numbers and constants |
| `code-function` | `blue` | `blue` | functions |
| `code-type` | `cyan` | `30` | types |
| `code-comment` | `dark-gray` | `dark-gray` | code comments, the bar beside code, its language label |
| `search` | `24` | `117` | every search match |
| `search-current` | `208` | `214` | the match under the cursor |

When set, `cursor`, `selection`, `search` and `search-current` are plain backgrounds: the text
on them keeps the terminal's colour. The text on header buttons and the toolbar is not a role.
A `toolbar` colour far from the default grey can make that text harder to read.

## `[review]`

How the [code review](code-review.md) draws its diff. Changes you make in the review (the `,`
settings menu, the header switches, `u`, `w`, `W`, `(`, `)`, a drag) are remembered and win
over this table. **Reset to defaults** in the settings menu forgets them.

```toml
[review]
layout = "auto"
split_ratio = 0.5
wrap = false
notes = "panel"
line_numbers = true
theme = "auto"
background = "terminal"
whitespace = "show"
tab_width = 4
inline_changes = "word"
# theme_file = "~/.config/plannotator-tui/kanagawa-wave.json"
```

| Key | Default | Values |
|---|---|---|
| `layout` | `auto` | `auto`, `split`, `unified`. `auto` splits in a terminal 141 columns wide or more, or 120 for a one-file review. |
| `split_ratio` | `0.5` | The old side's share of a split row, `0.1` to `0.9`. Each side keeps at least 20 columns. |
| `wrap` | `false` | Wrap long lines instead of scrolling them sideways. |
| `notes` | `panel` | `panel`: in the notes panel. `inline`: in boxes under their lines. `both`. |
| `line_numbers` | `true` | `false` keeps only the `+`/`-` signs. |
| `theme` | `auto` | `auto` follows `[ui] theme`; `dark`; `light`. Affects the diff only. |
| `background` | `terminal` | `terminal` uses the terminal's background; `theme` uses the diff theme's. |
| `whitespace` | `show` | `show`; `ignore-all` hides whitespace-only changes, like `git diff -w`; `ignore-change` hides changes in the amount of whitespace, like `git diff -b`. |
| `tab_width` | `4` | Columns a tab advances, `1` to `16`. |
| `inline_changes` | `word` | Changed text inside a line: `word`, `word-alt` (two changes one character apart marked as one), `char`, `none`. |
| `theme_file` | unset | A VS Code or Shiki JSON theme to draw the diff with. |

`theme_file` must be plain JSON, without comments or trailing commas. `~/` is your home folder,
and a relative path starts at the config file's folder. The theme's `type` says dark or light;
`theme` decides for a file without one. The diff takes syntax colours from the theme's token
colours and tints added and removed lines from its Git colours. A file the diff cannot use
leaves the default colours, and the footer says so.

## `[herdr]`

```toml
[herdr]
placement = "overlay"
split_direction = "right"
popup_width = "90%"
popup_height = "85%"
```

| Key | Default | Values |
|---|---|---|
| `placement` | `overlay` | `overlay` (full tab), `split`, `popup`. Also used by [herdr-core](herdr-core.md). |
| `split_direction` | `right` | `right`, `down`. Split only. |
| `popup_width` | `90%` | Cells or a percentage. Popup only. |
| `popup_height` | `85%` | Cells or a percentage. Popup only. |

See [Herdr](herdr.md).

## `[rex]`

| Key | Default | Values |
|---|---|---|
| `placement` | `tab` | `tab` (full size), `split` (right of the pane), `popup`. |

See [Rex](rex.md).

## `[deliver]`

| Key | Default | Values |
|---|---|---|
| `command` | unset | A shell command that takes the feedback on stdin. |

See [Other agents](other-agents.md).

## `[last]`

| Key | Default | Values |
|---|---|---|
| `pick` | `25` | How many recent replies the picker offers. `--pick N` overrides it. |
| `claude_profile_dirs` | `[]` | Extra Claude Code config folders to search, in order. `~/` is your home folder. |

See [Agent replies](agent-replies.md).

## `[keys]`

See [Keys](keys.md).

## Environment variables

| Variable | Effect |
|---|---|
| `PLANNOTATOR_TUI_CONFIG` | Path of the config file. |
| `PLANNOTATOR_TUI_THEME` | `light` or `dark`; overrides `[ui] theme`. |
| `PLANNOTATOR_TUI_PLACEMENT` | Placement for the Herdr launchers; overrides `[herdr] placement`. `--placement` overrides this. |
| `PLANNOTATOR_TUI_DELIVER_CMD` | Delivery command; overrides `[deliver] command`. |
| `PLANNOTATOR_DATA_DIR` | The data folder. See [Where data lives](data.md). |
| `PLANNOTATOR_FEEDBACK_HISTORY` | `0` turns off the feedback archive. Once set, only `1` or `true` turn it on. |
| `PLANNOTATOR_REVIEW_PROGRESS` | `0` keeps code review "viewed" marks for the session only. |
| `PLANNOTATOR_TUI_BIN` | The binary Pi's `/plannotator-review` runs. Default: `plannotator-tui` on `PATH`. |
| `VISUAL`, `EDITOR` | The editor `o` opens. |
| `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `PI_CODING_AGENT_DIR` | Where `last` looks for those agents' transcripts. |
