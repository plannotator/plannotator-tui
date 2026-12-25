# Sending feedback

This page covers how your notes reach the agent: Send, the agent picker, resend, finish and the
archive.

## Send

`E` sends your notes as numbered feedback:

```
# Annotations on plan.md

## Annotation 1 (line 12)
…
```

Comments on the whole document (`M`) follow under `## Global comments`.

Where it goes, in order:

1. The agent that opened the review: through a [Herdr](herdr.md), [Rex](rex.md) or
   [herdr-core](herdr-core.md) launcher, or Pi's [`/plannotator-review`](pi.md).
2. A [delivery command](other-agents.md), if you set one.
3. An agent you pick, when one is within reach (see below).
4. The clipboard.

`P` switches the target at any time.

The header button shows the target, for example `Send 3 new ▸ claude in w1:p2 (E)`, or
`Copy 3 new (E)` for the clipboard.

When the agent is at a dialog, nothing is sent and the notes stay pending. The button reads
`claude in w1:p2 at a dialog · retry (E)`. Press `E` again later. A failed send also keeps the
notes pending.

Every successful send or copy is added to the [feedback archive](data.md#feedback-archive).

## Only new notes

In a file or folder review, `E` sends only new or edited notes. Send A and B, then add C: the
next send carries only C.

- Sent notes stay visible with a marker. Editing one makes it pending again, also after a
  restart.
- With nothing pending, `E` says "nothing new to send" and the button reads
  `Sent ✓ ▸ claude in w1:p2` (`Copied ✓` for the clipboard).
- `R` (**Resend all**) sends every active note.
- In a folder review, `E` sends the new notes of every file, as one message.

## Finish and archive

| Key | Does |
|---|---|
| `F` | **Finish review**: archive sent, unchanged notes. Pending notes stay. |
| `U` | Undo the last finish this session. |
| `H` | Open the archive. `Enter` or a click restores a note, even after a restart. |

A restored note keeps its id and sent status. The archive works even when the feedback archive
is turned off.

`m` opens the Review menu, which lists these actions with counts. The keys also work without
the menu.

## Agent replies

On a review of an agent's reply, `S` sends and closes in one key. When the agent is at a
dialog the window stays open; press `S` again to retry. With nothing to send, `S` closes like
`q`. See [Agent replies](agent-replies.md).

## Choose the agent

`P` opens a picker of every agent Send can reach:

- running Pi sessions with the [Pi extension](pi.md);
- inside Herdr, every pane with an agent, named by agent, folder, state and
  `workspace › tab · pane`;
- inside Rex, every pane with an agent in every session and window, named by agent (with the
  pane's label or title), folder, state and `session › window · pane`.

The review's own pane is never listed. Inside Rex, agents in the review's window come first;
then agents in the review's folder, then by name. An agent that has not reported its state to
Rex shows `no state`, and Send refuses it.

```
╭ send to which agent? ─────────────────────────────────────────────────────────────────╮
│ claude · Fix login redirect  ~/work/api      idle     work › api · 9ba798             │
│ codex                        ~/work/api/src  working  work › api · 31496a             │
│ pi · π - notes               ~/work/notes    idle     work › web · eda7cc             │
╰ ↑↓ move · enter send here · esc close ────────────────────────────────────────────────╯
```

`Enter` sends to the agent under the cursor and keeps it as the target. `Copy to clipboard`
copies once. `Esc` sends nothing. The last row goes back to the target the review started with.

When you start plannotator-tui yourself, with no launcher and no delivery command, Send opens
this picker whenever an agent is within reach. The button then reads
`Send 1 new ▸ choose agent (E)`. herdr-core agents are reachable only through the
[`hc` launchers](herdr-core.md).

## Quit

`q` asks first when notes are unsent: `y` sends them, `n` quits.
