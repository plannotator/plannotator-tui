# Keys

This page lists every default key, and how to rebind them.

`?` in the code review shows its keys. `plannotator-tui config` prints every action with the
keys you have.

## Rebinding

Every action in the tables below has a name. Bind it under `[keys]` in the
[config file](config.md):

```toml
[keys]
left = ["j", "Left"]   # jkl; instead of hjkl
down = ["k", "Down"]
up = ["l", "Up"]
right = [";", "Right"]
line-start = ["^", "Home"]
```

- An entry replaces that action's keys. Every other action keeps its defaults.
- `[]` unbinds an action.
- A key is one character (`G` is Shift+g), `ctrl+<character>`, or one of `Up`, `Down`, `Left`,
  `Right`, `Home`, `End`, `PageUp`, `PageDown`, `Enter`, `Esc`, `Tab`, `Delete`, `Backspace`,
  `Space`.
- An action means the same everywhere it applies: `down` moves down in the document, the tree,
  the notes and every picker.
- Binding one key to two actions that are active at the same time is an error that names both.
- The hints at the bottom of the screen show your keys.
- When a release adds an action whose default key your file already uses, your binding wins
  and the new action gets no key.
- If you give `approve` a key that a code review action also uses, the code review keeps it.
- If you give `change-comment` a key that a document action also uses, the document keeps it.
- A file that sets only `copy` gives the same keys to `copy-lines`.

## Everywhere

| Key | Action | Does |
|---|---|---|
| `k` `j` `h` `l`, arrows | `up` `down` `left` `right` | Move. In the document, `left`/`right` start the cursor. In the tree, `right` opens. |
| `ctrl+u` `ctrl+d`, `PageUp` `PageDown` | `page-up` `page-down` | Half a page. |
| `g` `G`, `Home` `End` | `top` `bottom` | First or last block, or message in the picker. |
| `Enter` | `confirm` | Finish, open, run. |
| `Esc` | `back` | Cancel, close. |
| `q`, `ctrl+c` | `quit`, `interrupt` | Quit. |
| `Tab` | `cycle-focus` | Move focus: tree, document, notes. |
| `z` | `toggle-notes` | Hide or show the notes rail. Remembered for the next session. |
| `E` | `send` | Send the feedback. See [Sending feedback](sending.md). |
| `P` | `pick-target` | Choose the agent Send goes to. |
| `m` | `review-menu` | Open the Review menu. |
| `t` | `toggle-tree` | Show or hide the file tree. |
| `r` | `reload` | Reload the file. |
| `o` | `open-in-editor` | Open the file in `$VISUAL` or `$EDITOR`, then reload it. |
| `y` `n`, `Y` `N` | `yes` `no` | Answer the send-before-quitting and clear-all questions. |

## Document

| Key | Action | Does |
|---|---|---|
| `c` | `comment` | Comment on the block, or on the selection. |
| `a` | `looks-good` | Mark the block, or the selection, as looks good. |
| `d` | `delete` | Mark the block, or the selection, for deletion. |
| `M` | `change-comment` | Comment on the whole document or reply. Works from every pane. |
| `x` | `clear-block` | Clear the block's annotations. |
| `X` | `clear-all` | Clear every annotation on the document, after you confirm. |
| `v` | `visual` | Start a selection at the cursor. |
| `V` | `visual-line` | Select whole rows. |
| `i` | `move-cursor` | Move the cursor first, then `v` selects from there. |
| `w` `b` `e` | `word-forward` `word-back` `word-end` | Cursor to the next or previous word start, or the next word end. |
| `0` `$`, `Home` `End` | `line-start` `line-end` | Cursor to the start or end of the line. |
| `y` | `copy` | Copy the selection. |
| `/` | `search` | Search the open document. |
| `n` `N` | `next-match` `previous-match` | Next or previous match. |
| `I` | `attach-image` | Attach an image to the block's note. |
| `D` | `remove-image` | Remove the last image added. |
| `J` | `join-block` | Make the list, quote, definition list or table one block. |
| `K` | `split-block` | Split it into its items. |
| `T` | `toggle-diagram` | Switch a Mermaid block between its diagram and its source. |
| `<` `>` | `narrow-column` `widen-column` | Narrow or widen the reading column by 8. |

After a selection, `a`, `c` or `d` act on it, `y` copies it and `Enter` opens the toolbar. The
toolbar takes `a`, `c`, `d`, `y` and `Esc`.

## Comment box

These keys are fixed.

| Key | Does |
|---|---|
| `Enter` | Save. |
| `Shift+Enter`, `Alt+Enter`, `Ctrl+J` | New line. |
| `↑` `↓` | Move by display row. |
| `PageUp` `PageDown` | In a document or reply: scroll the text half a page. The box stays in place. |
| `Ctrl+←` `Ctrl+→`, `Alt+←` `Alt+→`, `Alt+B` `Alt+F` | Jump by word. |
| `Ctrl+A` `Ctrl+E` | Line start or end. |
| `Ctrl+W`, `Alt+Backspace`, `Ctrl+Backspace` | Delete the previous word. |
| `Alt+D`, `Ctrl+Delete` | Delete the next word. |
| `Ctrl+U` `Ctrl+K` | Delete to line start or end. |
| `Esc` | Cancel. Asks first if the text changed. |

## Notes rail

| Key | Action | Does |
|---|---|---|
| `j` `k` | `down` `up` | Move between notes. |
| `e` | `edit` | Edit the note. |
| `x`, `Delete` | `remove` | Remove the note. |
| `I` `D` | `attach-image` `remove-image` | Attach an image, or remove the last one. |

## File and folder review

| Key | Action | Does |
|---|---|---|
| `R` | `resend-all` | Send every active note, sent or not. |
| `F` | `finish-review` | Archive sent, unchanged notes. |
| `U` | `undo-finish` | Undo the last finish this session. |
| `H` | `archive` | Open the archive. `Enter` restores a note. |
| `.` | `toggle-hidden` | Show or hide dot-prefixed entries in the tree. |
| `ctrl+p` | `quick-open` | Find a file by name in a folder review. |

## Agent replies

| Key | Action | Does |
|---|---|---|
| `S` | `send-and-close` | Send and close. |
| `p` | `pick-message` | Choose another reply. |
| `[` `]` | `older-message` `newer-message` | The next older or newer reply. |
| `s` | `show-screen` | On a session with no reply yet: show the pane's recent output. |

## Approval gate

| Key | Action | Does |
|---|---|---|
| `A` | `approve` | Approve, with any unsent notes. See [Approval gate](gate.md). |

## Code review

| Key | Action | Does |
|---|---|---|
| `v` | `visual` | Start a selection; `v` again ends it. |
| `c` | `comment` | Comment on the lines. |
| `s` | `suggest` | Suggest code for the lines. |
| `C` | `file-comment` | Note on the whole file. |
| `M` | `change-comment` | Note on the whole change. |
| `y` | `copy-lines` | Copy the selected lines. |
| `]` `[` | `next-hunk` `previous-hunk` | Next or previous hunk. |
| `n` `N` | `next-file` `previous-file` | Next or previous file. |
| `h` `l` | `left` `right` | Old or new side of a line. |
| `x` | `toggle-viewed` | Mark the file viewed, or unmark it. |
| `ctrl+n`, none | `next-unviewed` `previous-unviewed` | Next or previous file not viewed. |
| `o` `O` | `whole-file` `whole-base` | The whole file now, or before the change. Again to go back. |
| `d` | `go-to-definition` | Go to the definition of an identifier on the line. |
| `ctrl+o` `ctrl+i` | `jump-back` `jump-forward` | Back or forward through jumps. `ctrl+i` needs a terminal that tells it from `Tab`. |
| `u` | `toggle-layout` | Split or unified. |
| `w` | `toggle-wrap` | Wrap long lines. |
| `W` | `toggle-whitespace` | Hide or show whitespace-only changes. |
| `(` `)` | `split-left` `split-right` | Move the line between the sides by a twentieth of the width. |
| `,` | `diff-settings` | Open the diff settings menu. |
| `f` | `toggle-files` | Open the file list and move to it, or close it. |
| `/` | `filter-files` | Filter files by name. |
| `t` | `filter-kinds` | Filter files by kind. |
| `H` | `hide-viewed` | Hide viewed files. |
| `<` `>` | `narrow-files` `widen-files` | File list width, by 4. |
| `}` `{` | `narrow-notes` `widen-notes` | Notes panel width, by 4. |
| `r` | `reload` | Read the diff again. |
| `p` | `pick-changes` | Open the change picker. |
| `ctrl+g` | `post-to-github` | Post the notes to the pull request, after a summary. |
| `E` `S` | `send` `send-and-close` | Send; send and close. |
| `?` | `help` | Show every key. |

## Change picker

| Key | Action | Does |
|---|---|---|
| `j` `k`, `g` `G`, `PageUp` `PageDown` | movement | Move. |
| `Enter` | `confirm` | Review the row, or the marked commits. On `more…`, list 20 older commits. |
| `Space` | `mark-commit` | Mark a commit, or unmark it. Two marks make a range. |
| `r` | `reload` | List again. |
| `Esc`, `p` | `back`, `pick-changes` | Clear your marks, then go back to the review. |
| `?` | `help` | Show these keys. |
| `q` | `quit` | Quit. |
