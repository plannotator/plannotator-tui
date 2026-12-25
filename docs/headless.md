# Headless commands

This page lists the commands that run without opening the screen, for scripts and tests.

```sh
plannotator-tui --export <file|folder>
plannotator-tui --annotate <file> <quote> <text> [comment|looks_good|delete] [--occurrence N]
plannotator-tui --annotate-block <file> <block> <text> [comment|looks_good|delete]
plannotator-tui --blocks <file>
plannotator-tui --snapshot <file|folder> [cols rows scroll] [quote] [menu]
plannotator-tui --bench <file>
plannotator-tui herdr terminal [--lines N] --print
plannotator-tui rex terminal [--lines N] --print
```

| Command | Does |
|---|---|
| `--export` | Prints every active note as feedback. Does not mark anything sent or archive it. |
| `--annotate` | Adds an annotation on the quoted text. `--occurrence N` picks the Nth match. |
| `--annotate-block` | Adds an annotation on a block, by the index `--blocks` prints. |
| `--blocks` | Lists the blocks: index, kind and first row. |
| `--snapshot` | Prints one frame as text. `quote` selects that text; `menu` opens the Review menu. |
| `--bench` | Prints parse and layout timings. |
| `herdr terminal --print`, `rex terminal --print` | Print a pane's recent output as a review document. |

`--annotate` and `--annotate-block` save to the same place the app does; see
[Where data lives](data.md).

`--blocks` and `--annotate-block` cut blocks as the default [`[ui.blocks]`](config.md#uiblocks)
does, whatever your config says.
