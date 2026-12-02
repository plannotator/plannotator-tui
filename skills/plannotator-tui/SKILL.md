---
name: plannotator-tui
description: Open a Markdown plan or document for the human to review and annotate in a Herdr or Rex pane or a herdr-core terminal; their feedback arrives as your next message. Use when you have written a plan, spec, or design document that needs human review before you act on it. Draft; not yet wired into an installer.
---

# plannotator-tui: hand a document to the human for review

Only when `HERDR_ENV=1` (you are running inside Herdr), `REX_BLOCK` is set (inside Rex) or
`HC_TERMINAL_ID` is set (inside herdr-core). Otherwise tell the human where the file is and ask
them to review it. Inside Rex, use `plannotator-tui rex open`, and inside herdr-core
`plannotator-tui hc open`, wherever this says `plannotator-tui herdr open`; `--gate` works the
same.

1. Write the document to a file. Do not paste it into chat as well.
2. Open it for review, from your own pane:

   ```bash
   plannotator-tui herdr open docs/plans/auth.md
   ```

   plannotator-tui opens beside you (or wherever the user configured it), already knowing that
   feedback comes back to this pane.
3. **End your turn.** Do not wait, poll, or read the pane. The review arrives as the next
   user message, as numbered feedback:

   ```
   # Annotations on docs/plans/auth.md

   ## Annotation 1 (line 12)
   Comment on: "Rotate the token on every…"
   > Rotation on every privilege change will log people out…
   ```

   Address every item, then continue.

   When you need an explicit sign-off before you act, open it with `--gate`:

   ```bash
   plannotator-tui herdr open docs/plans/auth.md --gate
   ```

   The human can then approve. An approval arrives as `The user approved.`, or as a message
   headed `# Approved with Notes` whose notes are guidance, not a request to revise. Numbered
   feedback still means revise; no message means they closed it without deciding.

In a code review (`plannotator-tui review`), a comment on code arrives as
`### Lines 8-10 (new)` (or `(old)`) under its file, with the code of those lines quoted under
`**Highlighted text:**`. Those are the lines the human selected, with `v` or by dragging
with the mouse.

To ask for sign-off on your changes, open a gated code review of your pane's repository
(`plannotator-tui rex review --gate` or `plannotator-tui hc review --gate` in those hosts; the
same scopes as `review`, such as `--staged`):

```bash
plannotator-tui herdr review --gate
```

End your turn as above. Feedback keeps arriving while the review stays open: verify each
finding before you change code. An approval ends it and arrives as `# Code Review` (`Code
review completed — no changes requested.`) or as `# Code Review — Approved with Notes`, whose
notes are non-blocking guidance: do not revise because of them. It approves to you only, not a
pull request on GitHub. No message means they closed it without approving.

When you list files you want the human to open, print them as `file://` hyperlinks (OSC 8)
so Ctrl-click in Herdr opens them in plannotator-tui:

```bash
printf '\e]8;;file://%s\e\\%s\e]8;;\e\\\n' "$PWD/docs/plans/auth.md" "docs/plans/auth.md"
```

If `plannotator-tui` is not on `PATH`, the raw Herdr command is:

```bash
herdr plugin pane open --plugin annotate --entrypoint doc --placement split \
  --direction right --target-pane "$HERDR_PANE_ID" --focus --cwd "$PWD" \
  --env PLANNOTATOR_TUI_FILE="$PWD/docs/plans/auth.md" --env PLANNOTATOR_TUI_DELIVER_TO="$HERDR_PANE_ID"
```
