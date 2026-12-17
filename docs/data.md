# Where data lives

This page lists the files plannotator-tui writes and how to move or turn them off.

## The data folder

Everything goes in one folder, the first of:

1. `$PLANNOTATOR_DATA_DIR` (a leading `~` is your home folder)
2. `~/.plannotator`, if it exists
3. `$XDG_DATA_HOME/plannotator`, when that is an absolute path
4. `~/.plannotator`

Nothing is written next to your files.

| Path under the data folder | Holds |
|---|---|
| `clients/plannotator-tui/annotations/<project>/<slug>/annotations.json` | A file's annotations |
| `feedback/<project>/index.jsonl`, `feedback/<project>/records/` | The feedback archive |
| `review-progress/` | Code review "viewed" marks for local changes |
| `clients/plannotator-tui/review-progress/` | "Viewed" marks for pull requests |
| `clients/plannotator-tui/review-settings.toml` | Diff settings you chose in the review |
| `clients/plannotator-tui/ui-state.json` | Whether you left the notes rail open |
| `clients/plannotator-tui/sessions/` | Running apps and Pi sessions, for the [Pi link](pi.md) |
| `clients/plannotator-tui/pulls/<host>/<owner>/<repo>.git` | Pull request cache, outside a clone |
| `config.json` | Shared Plannotator settings, such as `feedbackHistory` |

## Annotations

`<project>` is the git repository name. `<slug>` is the file's base name plus 8 hex digits of
the SHA-256 of its path. This is Plannotator's own layout, so both tools share one record per
file. The JSON is the Plannotator Workspaces format; any agent can read it.

Agent replies, terminal output and stdin are never saved.

## Feedback archive

A successful Send or Copy appends what you submitted to `feedback/<project>/index.jsonl`: the
feedback, the quoted text with its notes, and the file, folder or agent session it was about. A
Markdown copy goes under `records/`. A send that fails or is refused is not archived.

The format is the one the Plannotator browser app writes, so both tools share one history.

To turn it off, set `PLANNOTATOR_FEEDBACK_HISTORY=0`, or put `"feedbackHistory": false` in the
data folder's `config.json`. The variable wins. Once it is set, only `1` or `true` turn the
archive on.
