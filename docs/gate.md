# Approval gate

This page covers `--gate`, for a script or an agent that must know whether you signed off.

```sh
plannotator-tui docs/plan.md --gate
plannotator-tui docs/plan.md --gate --json --require-approval --result-file /tmp/decision.json
```

`--gate` adds **Approve** (`A`). The review ends with one decision:

| You | Decision |
|---|---|
| Approve | `approved` |
| Send | `annotated` |
| Quit | `dismissed` |

Unsent notes go along with an approval: the button reads `Approve with 2 notes (A)`.

The output matches `plannotator annotate --gate`:

- Plain `--gate` prints `The user approved.`, an approved-with-notes message (the notes and the
  file they are about), the feedback, or nothing for a dismissal.
- `--json` prints one line: `{"decision":"approved|annotated|dismissed","feedback":"…"}`.
  `feedback` is absent for a plain approval and a dismissal. Without a strict flag, the line
  also carries `annotationCount` (except on dismissal) and the reviewed `target`.
- `--json` without `--gate` decides between `annotated` and `dismissed` only.

## Strict flags

Both need `--gate --json`.

| Flag | Effect |
|---|---|
| `--require-approval` | Exit 0 only on approval, 1 on `annotated` or `dismissed`. |
| `--result-file <path>` | Also write `{"decision":…,"feedback":…}` to `<path>`. |

With either flag, a failure of the gate itself (a bad flag, a missing file, a result file that
cannot be written) exits 2.

`--result-file` writes atomically and never over an existing file. The folder must exist and
the file must not. A relative path starts at the current directory.

The review draws on stdout, so a gated review refuses to start when stdout is not a terminal.
Read the decision from `--result-file` instead of capturing stdout.

Each decision is added to the [feedback archive](data.md#feedback-archive) as `approved`,
`approved-with-notes`, `feedback` or `dismissed`.

## In a pane

The launchers take `--gate` too. They return as soon as the pane opens, so a script waits for
the result file. Approve sends the agent `The user approved.` (or the approved-with-notes
message), Send sends the feedback, and quitting sends nothing.

```sh
plannotator-tui herdr open plan.md --gate [--result-file <path>]
plannotator-tui rex open plan.md --gate [--result-file <path>]
plannotator-tui hc open plan.md --gate [--result-file <path>]
```

## Code review

`plannotator-tui review --gate` adds Approve to a code review. See
[Code review](code-review.md#approve).
