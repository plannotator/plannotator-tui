# Reviewing files and folders

This page covers annotating a Markdown file or a folder of them.

```sh
plannotator-tui docs/plan.md   # one file
plannotator-tui docs           # a folder: file tree on the left, note counts per file
```

Each annotation is saved the moment you make it (see [Where data lives](data.md)). `q` quits.
For every key, see [Keys](keys.md).

## Annotate

Select text by dragging with the mouse, or press `v`, move, then press a key:

| Key | Annotation |
|---|---|
| `c` | Comment. Opens a box at the selection. |
| `a` | Looks good. |
| `d` | Delete. |

Without a selection, the same keys act on the block under the cursor. `j`/`k` move between
blocks. A block is a heading, a paragraph, a code block, a quote, a table, or a list item.
[`[ui.blocks]`](config.md#uiblocks) changes how lists, quotes, definition lists and tables are
cut, and `J`/`K` join or split one for the session.

Notes appear in the notes rail on the right. `Tab` moves to it; `e` edits a note and `x`
removes it. `z` hides or shows the rail.

A note sits beside its text, and moves up when there is no room below. When the rail cannot hold
every note on screen, the selected one is always shown.

While you write, the mouse wheel, `PageUp` and `PageDown` scroll the document. The box stays in
place, and the note goes on the text you selected.

## Mermaid diagrams

A `mermaid` code block is drawn as a diagram. `T` switches the selected one to its source and
back.

- Flowcharts, sequence diagrams and state diagrams are drawn. Any other type, a diagram with a
  mistake in it, one wider than the text, and one inside a list or quote show their source. `T`
  says why.
- `T` holds until the document is closed, or the diagram's source changes.
- A drawing that takes longer than a moment does not replace text you are looking at. It is there
  once its block has been off screen, or when you press `T`.
- For one that is too wide, `>` widens the text.
- A note on a diagram is on its whole Mermaid source, and that is what the agent gets. To note
  one line, press `T` and select it.
- Search looks in the Mermaid source, and shows it while a match in it is the current one.

## Comment on the whole document

`M` comments on the whole document, or on the whole agent reply, instead of one block. Use it
for an instruction that covers all your notes. You can add several.

They sit at the top of the notes rail under `Whole document` (`Whole reply` for a reply), and
`e` and `x` work on them as on any note. The agent gets them last, after the numbered notes:

```
# Annotations on plan.md

## Annotation 1 (line 12)
Comment on: "PostgreSQL"
> Use SQLite for the prototype.

## Global comments
> Revise the plan, but wait for my approval before implementing.
```

`E` sends them with the other notes or on their own. In a folder, each file keeps its own.

## Attach an image

`I` attaches a local image to the selected note, or to the note on the block under the cursor.
Type, paste or drop its path, then press `Enter`.

- Quoted paths, `~` and `file://` work. A relative path starts at the document's folder.
- PNG, JPEG, GIF, WebP, BMP and SVG are accepted.
- The feedback lists each image as `Image: /absolute/path.png` under its note. Nothing is
  copied or uploaded.
- `D` removes the last image added.
- Adding or removing an image makes a sent note pending again.

## Search

`/` opens a search line. Matches are highlighted as you type, and the footer counts them.
`Enter` keeps the search; `Esc` closes it. `n` and `N` step through matches and wrap at either
end. `Esc` clears the highlights.

- The search is plain text, not a pattern.
- It ignores case unless you type a capital letter.
- It matches the text as shown, without Markdown markup. A match can cross a wrapped line, but
  not a hard line break, a list item or a table row.
- In a folder review it covers the open file only.

## Folders

The tree hides dot-prefixed entries until you press `.`. Notes in hidden folders are still
sent.

These folders are never read: `.git`, `.hg`, `.svn`, `.jj`, `.cache`, `.direnv`, `.venv`,
`venv`, `__pycache__`, `node_modules`, `vendor`, `target`, `build`, `dist`, `out`.

`Ctrl+P` finds a file by name, including in collapsed folders. Matching ignores case and
allows gaps (`prd` finds `product-requirements.md`). Type, pick with `↑`/`↓` or a click, then
press `Enter`.

## Edit the file

`o` opens the file in `$VISUAL`, else `$EDITOR`. The value may carry flags, such as `code -w`.
vim, nvim, nano, helix, emacs, micro and kak open at the current line. When the editor exits,
the file reloads if it changed, and notes move with their text. A GUI editor without its wait
flag returns at once; the footer tells you when the file changes later.

## Copy

A mouse selection is copied to the clipboard when you release the button. Set
[`copy_on_select = false`](config.md#ui) to stop that, then press `y` to copy.

Copies use OSC 52: they go to the clipboard of the terminal you are looking at.

## Send

`E` sends your notes to the agent, or copies them. See [Sending feedback](sending.md).
