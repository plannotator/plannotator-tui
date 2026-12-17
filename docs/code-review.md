# Code review

This page covers `plannotator-tui review`: reviewing local changes, commits and pull requests,
and posting to GitHub. Code review is not available on Windows yet.

```sh
plannotator-tui review                 # uncommitted changes in this repository
plannotator-tui review --staged        # only what is staged
plannotator-tui review --unstaged      # only what is not staged yet, untracked files included
plannotator-tui review --pick          # pick from a list of changes and commits
plannotator-tui review --base main     # everything since this branch left main
plannotator-tui review --commit 1a2b3c # one commit
plannotator-tui review ../other-repo   # another repository
plannotator-tui review 123             # pull request 123 of this repository; also #123
plannotator-tui review https://github.com/owner/repo/pull/123
plannotator-tui review --gate          # adds Approve, for an agent waiting on your sign-off
```

With nothing uncommitted, a bare `review` opens the [change picker](#pick-what-to-review)
instead. In a repository with no commits it fails with `No uncommitted changes`. A folder named
only by digits must be written `./123`.

For every key, see [Keys](keys.md#code-review), or press `?`.

## Write notes

Move with `j`/`k`, `]`/`[` by hunk, `n`/`N` by file. `h`/`l` go to the old or new side.

Select lines with `v` (and `v` again to end), or drag with the mouse. A selection stays inside
one hunk. Then:

| Key | Note |
|---|---|
| `c` | Comment on the lines. |
| `s` | Suggest code. The box opens with the lines, ready to edit. |
| `C` | Note on the whole file. |
| `M` | Note on the whole change. The agent gets these first, under `## Global comments`. |

After a drag, a toolbar offers `💬 comment` and `✎ suggest`. The comment box grows up to eight
lines. While it is open, clicks outside it and the wheel do nothing.

Notes appear in the notes panel, grouped by file, with a mark in the diff. `Tab` moves to the
panel, where `e` edits and `x` removes a note. `U` brings back the last note you removed this
session. `z` shows or hides the panel.

To draw notes in the diff, under their lines, set **Notes** in the `,` menu, or
[`[review] notes`](config.md#review), to `inline` or `both`. A pane under 10 rows shows no
boxes.

## Send

`E` sends new notes, `S` sends and closes, and `P` picks the agent. Sends go where a document
review's go; see [Sending feedback](sending.md). `q` asks first when notes are unsent.

`m` opens the Review menu: note on the whole change, post to GitHub, resend all, finish
review, undo.

## Approve

`review --gate` adds **Approve** (`A`). It tells the agent the change is approved and closes
the review. Unsent notes go along as non-blocking notes (`Approve with 2 notes (A)`).

- Approve goes where Send goes and never copies. With no agent, the approval is printed on
  stdout when the review closes.
- Quitting sends nothing.
- In a pull request review, Approve tells the agent only. It does not approve on GitHub.

## Navigate

| Key | Does |
|---|---|
| `o` / `O` | The whole file as it is now, or before the change. `Esc` goes back. |
| `d` | Go to the definition of an identifier on the line, using `git grep`. `ctrl+o`/`ctrl+i` go back and forward. |
| `x` | Mark the file viewed. `ctrl+n` goes to the next file not viewed. |
| `/` | Filter files by name. Every word must be in the path. |
| `t` | Filter by kind: code, tests, docs, config, generated, other. |
| `H` | Hide viewed files. |
| `f` | Open or close the file list. |

In the whole-file view, `c` on lines outside the diff makes a note **not in the diff**. The
base view is read-only. Files over 5 MiB, binary files, an added file's base and a deleted
file's current version are not shown.

Filters never hide notes: Send sends them all.

File kinds follow the browser app's rules:

| Kind | Examples |
|---|---|
| tests | `tests/`, `__tests__/`, `spec/`, `fixtures/`, `*.test.ts`, `*.spec.js`, `*_test.go`, `test_*.py`, `*.snap`, `*.stories.tsx` |
| generated | lockfiles, `*.min.js`, `*.map`, `*.pb.go`, `*.g.dart`, `vendor/`, `node_modules/`, `dist/` |
| docs | `*.md`, `*.rst`, `*.txt`, `README`, `LICENSE`, `docs/` |
| config | `*.json`, `*.yaml`, `*.toml`, dotfiles, `Dockerfile`, `Makefile`, `*.config.ts` |
| code | source files by extension |
| other | the rest |

Viewed marks for local changes are saved in the browser app's format under the data folder
(`review-progress/`), so a review started in the browser continues here. A mark clears when its
file changes. `PLANNOTATOR_REVIEW_PROGRESS=0` keeps marks for the session only.

## Refresh

The review checks for changes on disk every few seconds. When something changed, the footer
says `the diff changed on disk · r refreshes`. It never reloads by itself. `r` reads the diff
again, and notes follow their lines. A note whose lines changed moves to **Outdated** and is
still sent, marked outdated. Commit and pull request reviews are not checked.

## Layout and settings

| Key | Does |
|---|---|
| `u` | Split or unified. |
| `w` | Wrap long lines. |
| `W` | Hide or show whitespace-only changes. A `no ws` chip shows while they are hidden. |
| `(` / `)` | Move the line between split sides by 0.05. Or drag it; double-click evens it. |
| `<` / `>` | File list width. |
| `{` / `}` | Notes panel width. Or drag the line between panes; double-click resets it. |
| `,` | Diff settings menu. |

The settings menu holds layout, split ratio, wrap, notes, line numbers, whitespace, tab width,
changed text, colours and background. `↑`/`↓` pick a row, `←`/`→` change it, `Esc` closes.

Every change is remembered for the next review. **Reset to defaults**, the menu's last row,
goes back to [`[review]`](config.md#review) in the config file.

## Pick what to review

`review --pick`, or `p` in a review, opens the change picker:

```
  Uncommitted                       (no changes)
  Unstaged                          (no changes)
  Staged                            (no changes)
  Branch vs origin/main         +120 −30 · 9 files   2h
▸ a1b2c3d feat: login redirect   +12 −3 · 4 files   5m  Ada   2 unsent
  9f8e7d6 fix: session timeout    +4 −1 · 1 file    1d  Ada
  more…
```

- The branch row shows when `origin/HEAD` is known and the branch has moved past it.
- The list shows the last 20 commits. `more…` lists 20 older ones.
- `2 unsent` counts notes saved on that row and not sent yet.
- `Enter` reviews the row. `r` lists again. `Esc` or `p` goes back to the review.

To review a range, mark the first and the last commit with `Space`, then press `Enter`. The
review is one diff, `git diff <oldest>^ <newest>`. Each range keeps its own notes.

A commit row is the diff `--commit` shows: a merge commit against its first parent. A patch
over 8 MiB does not open.

Notes you had not sent stay saved on their own review. Quitting asks about unsent notes on
every review you opened this session.

## Pull requests

`review` with a number, `#123`, a link, or `--pr PR` reviews a GitHub pull request: its head
commit against where it left its base branch.

You need the [GitHub CLI](https://cli.github.com), logged in with `gh auth login`. A number is
looked up in the GitHub repository of the current folder. A link works from any folder.

The pull request's commits are fetched into your clone as the private ref
`refs/plannotator-tui/pull/<n>/head`. Your branch, index and files are not touched. Outside a
clone, they are fetched into a cache under the data folder,
`clients/plannotator-tui/pulls/<host>/<owner>/<repo>.git`. The first review of a repository
there downloads its history once.

The header shows `PR #123 · title · base ← head`. `r` fetches new pushes. Notes are saved once
per pull request.

## Post to GitHub

`ctrl+g`, or **Post to GitHub…** in the Review menu, posts your notes to the pull request as one
GitHub review. It also keeps them for the agent.

A summary comes first. Nothing leaves your computer until you press `Enter` there; `Esc`
cancels. The summary shows:

- the repository and pull request;
- how many notes become inline comments, how many go in the review body, and what is skipped;
- the verdict: **Comment** by default, or **Approve** or **Request changes** with `h`/`l`;
- whether the pull request has new commits, or is closed or merged;
- any note over GitHub's limit of 65,536 characters.

How notes are posted:

- Line notes become inline comments. A suggestion becomes a GitHub `suggestion` block, except
  on removed lines, where it is posted as a plain comment.
- Notes on the whole change, notes on a file, and outdated notes go in the review body.
- Notes outside the diff go at the end of the body under **Comments outside the diff**.

The post is one `gh api` request under your `gh` login. GitHub takes all of it or none of it.
Comments are anchored to the commit you reviewed. `gh` is stopped after a minute. When a post
fails, the summary says why. When no answer came back, the post may have gone through: check
the pull request before you post again.

After a post, the footer shows the review's link and the notes are marked **posted**. A later
post carries only new or edited notes. An edited note is posted as a new comment.
