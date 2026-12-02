# plannotator-tui

Annotate Markdown in the terminal: select text, comment, 👍 looks good, ✗ delete.

```bash
cargo build --release
./target/release/plannotator-tui samples/plugins.md     # one file
./target/release/plannotator-tui samples                # a folder: tree on the left
```

## Keys

| Where | Keys |
|---|---|
| anywhere | `Tab` cycle focus (tree · document · rail) · `z` hide/show the notes rail · `E` send feedback (clipboard) · `t` show/hide tree · `r` reload · `q` quit |
| document | drag with the mouse, or `v` then `hjkl` / `w` `b` `e` / `0` `$` to select; `a`, `c` or `d` acts on it, `y` copies it, `Enter` opens the toolbar · `V` selects whole rows · `i` moves the cursor with those keys first, so `v` can start mid-block · `j`/`k` or click selects a block · `c` comments on the block · `a` marks it looks good · `d` marks it for deletion · `x` clears the block's annotations · `X` clears every annotation on the document after a `y` · `/` searches the open file as shown, `n`/`N` step through the matches, `Esc` clears them · wide Markdown tables wrap by cell |
| selection toolbar | `a` 👍 looks good · `c` 💬 comment (opens a box at the selection) · `d` ✗ delete · `Esc` clears |
| comment box | `Enter` save · `Shift+Enter`, `Alt+Enter` or `Ctrl+J` new line · `↑`/`↓` move by display row · `Ctrl+←`/`Ctrl+→`, `Alt+←`/`Alt+→` or `Alt+B`/`Alt+F` jump by word · `Ctrl+A`/`Ctrl+E` line start/end · `Ctrl+W`, `Alt+Backspace` or `Ctrl+Backspace` delete the previous word · `Alt+D` or `Ctrl+Delete` delete the next word · `Ctrl+U`/`Ctrl+K` delete to line start/end · `Esc` cancel, asking first if the text changed |
| rail | `j`/`k` move · `e` / `Enter` edit body · `x` remove · `I` attach a local image by path · `D` remove the last image · click a bubble to focus it |
| reply review | `S` send feedback and quit; stays open if the agent is at a dialog |
| gated review (`--gate`) | `A` approve, with any unsent notes · `E` send and finish · `q` dismiss; the decision is printed (`--json` for JSON) and, with `--result-file`, written there |
| file/folder review | `E` send new · `m` review menu (`R` resend all · `F` finish review · `U` undo · `H` archive) |
| tree | `j`/`k` move · `Enter` open · `.` show/hide hidden (dot-prefixed) entries · `E` send new feedback across files, including collapsed folders · counts show active notes per file |
| quick open (folder) | `Ctrl+P` find a Markdown file by name anywhere in the folder · type to filter · ↑/↓ or wheel select · `Enter` or click open · `Esc` cancel |
| archive | `j`/`k` or ↑/↓ select · `Enter` or click restore · `Esc` close |

Selections and exports are copied to the terminal clipboard (OSC 52).

Sent notes remain visible. File reviews send only new or edited notes by default;
`R` explicitly includes the sent ones too. `F` archives only sent notes that have not
changed since delivery. Archived notes survive restarts, and restoring them keeps their
ids and delivery history. Failed sends keep the feedback pending. The send button reads
`Send 3 new ▸ <agent> (E)` with notes to send, `Sent ✓ ▸ <agent>` once they are sent, and
`<agent> at a dialog · retry (E)` when the agent cannot take them. The header shows the
send button and a `Review ▾ (m)` button; its menu lists the four actions with live counts,
dims the ones with nothing to act on, and runs a row on `Enter`, a click, or the row's own
key. The keys also work directly, without the menu.

## Where things live

Every annotation is saved the moment it is made, as JSON, in the Plannotator data directory:

```
~/.plannotator/clients/plannotator-tui/annotations/<project>/<slug>/annotations.json
```

`<project>` and `<slug>` follow Plannotator's own rules (git repo name; basename + 8 hex of
sha256 of the path), so one file maps to one directory in both tools. The records are in the
Plannotator Workspaces wire shape (`plannotator-tui-schema`); any agent can read them. Nothing is
written next to your files. `PLANNOTATOR_DATA_DIR` relocates the directory. Transient
documents (an agent's last message, a pane's terminal output, stdin) are never persisted.

## Headless tools

```bash
plannotator-tui --export <file.md>                     # all active feedback to stdout; does not mark it sent
plannotator-tui --bench <file.md>                      # parse / render / reflow timings
plannotator-tui --blocks <file.md>                     # block index, kind, first row
plannotator-tui --annotate <file.md> <quote> <text> [comment|looks_good|delete] [--occurrence N]
plannotator-tui --annotate-block <file.md> <block> <text> [comment|looks_good|delete]
plannotator-tui --snapshot <file|folder> [cols rows scroll] [select-quote]   # one frame as text + mark map
plannotator-tui herdr terminal [--lines N] --print     # the focused Herdr pane's recent output, as the review document
```

These cut a document as the default `[ui.blocks]` does, whatever the config says: each item
of a list and each term of a definition list is a block, a quote and a table are one, so
`--annotate-block` takes the index `--blocks` lists. Every block after a list or a
definition list therefore has a higher index than in 0.14, which kept a whole list as one
block: look the index up with `--blocks` again before scripting `--annotate-block`.

## Measured (Apple Silicon, release build)

| corpus | rows | render + align | reflow on resize | row lookup |
|---|---|---|---|---|
| plugins.md (16 KB) | 305 | 14 ms | 0.7 ms | 20 ns |
| big.md (2.5 MB, 50k lines) | 56,999 | 352 ms | 50 ms | 15 ns |

Per frame, only visible rows are touched. These were measured while a whole list was one
block. Each list item is a block now, which leaves the rows as they were but gives a
document with lists more blocks; the timings have not been measured again since.

## Known limits

- Reference-style links and footnotes lose their target when a block is rendered alone.
- By default a list is split at its top level only: an item keeps the lists nested in it,
  so a nested item is reached by roaming (`i`) or the mouse, unless `[ui.blocks]` sets
  `lists = "nested"`.
