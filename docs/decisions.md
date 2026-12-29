# Decisions

Short records of choices that shape the code. Newest last. Each has the reason and the
source, so a future change can revisit the reason rather than the conclusion.

## 1. Anchor wire shape (2026-08-28)

Validated with workspaces-ops against the Workspaces code.

```json
{
  "originalText": "<rendered selection text>",
  "quote": "<same>",
  "plannotator-tui": {
    "kind": "comment" | "looks_good" | "delete",
    "source": { "start": <byte>, "end": <byte>, "version": "<git blob sha of the raw markdown>" },
    "prefix": "<up to 32 chars of RAW source before>",
    "suffix": "<up to 32 chars of RAW source after>",
    "block": <top-level block index hint>
  }
}
```

- The server stores the anchor opaquely (16 KiB cap; only a top-level `point` is inspected).
- The web client renders from `originalText` (falls back to `quote`): exact substring over the
  rendered text, first occurrence, whitespace-collapsed fallback. It ignores everything else.
- Everything plannotator-tui-only lives under one `plannotator_tui` key. Top level carries only
  `originalText`, `quote`, and that namespace. Never claim `startMeta`, `endMeta`,
  `htmlAnchor`, `htmlAdditionalTargets`, `point`, `kind`, `state`, `source` at top level.
- `prefix`/`suffix` are RAW source, same coordinate system as the byte offsets. One system
  per object.
- The spec.yaml example `{block_id, start_offset, original_text}` is stale: it saves and
  renders as an unanchored card. Not used.

## 2. Kinds are not bodies (2026-08-28)

`looks_good` and `delete` are tags in the namespace, not body text. The body is the human
sentence a teammate should read (may be empty for looks_good). The web shows an ordinary
comment; plannotator-tui shows the glyph. No verdict convention exists on the annotation surface
(verdicts are approval rounds, a different object).

## 3. Cross-block selections join with no separator (2026-08-28)

Verified by workspaces-ops with an executed DOM test through the real viewer: the rendered
DOM contributes no character between blocks (`textContent` is `"...words.The second..."`),
so a cross-paragraph `originalText` resolves only when the block texts are joined with
**no separator**. `"\n\n"` and space joins both fail (the whitespace-collapse fallback
normalizes toward a space the haystack never has). This is what the browser's own
`Range.toString()` produces, which is why in-app cross-block annotations already work.

So: `originalText`/`quote` = rendered block texts concatenated directly. The raw-source
form with real newlines stays under `plannotator-tui.source`. No clamping. An upstream ask is
filed so `"\n\n"` eventually works too; we do not wait on it.

## 4. Document version = git blob sha (2026-08-28)

The document `ETag` is `sha1("blob " + len + "\0" + bytes)` over the exact bytes returned —
byte-identical to `git hash-object`. Computed locally; used as `plannotator-tui.source.version`.
When comparing, strip `W/` and quotes first.

## 5. Polling cannot use `?since=` for updates (2026-08-28)

`since` filters on created time. Resolves and edits do not appear. Phase 3 polls the full
per-document list (small) and diffs by id + state + updated_at. If that gets expensive it
becomes a contract ask for a changed-signal.

## 6. Documents are sources, not files (2026-08-28)

From plannotator-ops on the "last message" capability: the app opens a *document source* —
content, display name, `transient` flag, opaque provenance — not a path. A file is one
source; an agent's last message handed in as a string is another. Transient sources have
no sidecar, no history, no drafts. Delivery is a separate seam: on submit, feedback goes
back to wherever the source came from (a file's sidecar, a Workspaces document, an agent
pane via Herdr). Transcript extraction is its own crate behind the source seam (decision
8); the app core never sees transcript formats.

## 7. No abstraction ahead of a second caller (2026-08-28)

Traits exist only at seams to external systems: document source, delivery, Workspaces
client, clipboard. Everything else is concrete.

## 8. plannotator-tui owns "last message" extraction (2026-08-28)

A standalone app cannot depend on the Plannotator CLI (a Bun + browser install) to read an
agent's last reply. `plannotator-tui last` extracts it itself, in a `plannotator-tui-hosts` crate: one
small module per agent behind one trait — `detect`, `last_message`, `deliver`. Claude Code
first (JSONL session log: last assistant entry on the active branch, text blocks joined),
Codex second; others on demand. Each host module carries one real transcript fixture and
one test. The Plannotator sources (`apps/hook/server/session-log.ts`, `codex-session.ts`)
are the format reference — knowledge copied, not code. Decision 6 is unchanged: the
message is a transient document source, delivery is a seam, and inside Herdr `deliver`
may target the pane's agent.

## 9. `plannotator-tui last`: detection and extraction, from the Plannotator source (2026-08-28)

Read directly from `/Users/ramos/plannotator/plannotator` (`apps/hook/server/index.ts:505-520`,
`:1348-1520`; `session-log.ts`; `codex-session.ts`) and verified on this machine. This is the
reference for `plannotator-tui-hosts`; knowledge copied, not code.

**Host detection is an env-var chain, then a fallback.** `PLANNOTATOR_ORIGIN` override
(validated) > `CODEX_THREAD_ID` > `COPILOT_CLI` > `OPENCODE` > `GEMINI_CLI` > `OMPCODE`
(last: OMP exports it into every shell it spawns) > default Claude Code. We mirror it with
`PLANNOTATOR_TUI_HOST` as the override, and add `ANTIGRAVITY_AGENT` / `ANTIGRAVITY_CONVERSATION_ID`
(exported into `agy`'s shells) right after `COPILOT_CLI`,
then `GROK_SESSION_ID` / `GROK_AGENT=1`. `cwd` is never identity.

**Claude Code session resolution — the deterministic part.** Claude Code writes
`~/.claude/sessions/<pid>.json` per running session: `{pid, sessionId, cwd, startedAt, …}`
(verified: `1421.json` here belongs to the plannotator-ops session). Ladder, most precise
first, first hit wins:
1. **Ancestor-PID walk** (`resolveSessionLogByAncestorPids`): snapshot the process table
   once (`ps -eo pid=,ppid=`, parsed by a pure function), walk ≤8 parents from our ppid,
   read `sessions/<pid>.json` at each hop; match its `sessionId` to
   `~/.claude/projects/<slug(cwd)>/<sessionId>.jsonl`. Ghost check: if a NEWER jsonl exists
   in that project dir with no registered metadata, it is a `/clear` session — prefer it.
   This is why `plannotator last` works from a bare shell: the shell's ancestor IS claude.
2. **Cwd scan of session metadata**: all `sessions/*.json` whose `cwd` matches, newest
   `startedAt` first, matched to a jsonl.
3. **Slug + mtime**: `~/.claude/projects/<cwd with [^A-Za-z0-9-] → '-'>/*.jsonl`, newest
   first; case-insensitive dir fallback (Windows lowercases the slug).
4. **Ancestor-directory walk**: try each parent directory's slug (user `cd`'d deeper).
Each candidate is tried until one yields a message ("no messages" means "wrong file").

**Claude Code extraction** (`resolveActiveBranchIndices`, `extractRecentRenderedMessages`):
- Parse JSONL leniently (skip malformed lines). Entries carry `uuid`/`parentUuid`; bookkeeping
  types (`last-prompt`, `ai-title`, `mode`, `file-history-snapshot`) have none and are often
  written last, so "newest entry" = newest entry WITH a uuid.
- Active branch = walk `parentUuid` from that entry to the root (`parentUuid: null`).
  Untrusted chain (no ids, dangling parent, cycle) → fall back to file order.
- `/compact` writes a new root, so right after it the active branch may hold no assistant
  text: an empty result falls back to file order ("fail open, never fail empty").
- Skip: `progress`, `system`, `file-history-snapshot`, `queue-operation`; hidden visibility
  (`llm_only`, `assistant_only`, `hidden`); `isSidechain` subagent entries; non-text blocks
  (`thinking`, `tool_use`). Role = `type` or `message.role`.
- A rendered message = all `text` blocks of the same `message.id` (streamed chunks share
  it), concatenated in file order. Collect the newest N such messages for the picker
  (Plannotator uses 25); the newest is the default.
- A human prompt = `user` role, not hidden, has text, and does not start with
  `<local-command-`, `<command-name>`, `<local-command-stdout|stderr>`, `<system-reminder>`,
  `<system-notification>`.

**Codex.** `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<ts>-<uuid>.jsonl`; thread id = uuid in
the filename; scan date dirs newest-first. Entries: `type == "response_item"`,
`payload.type == "message"`, `payload.role == "assistant"`, text from `output_text` blocks.
Active turn: newest `event_msg` turn-start after the newest turn-complete → walk backward
from just before it. Multi-file threads (issue #1367, PR #1387 unmerged): collect ALL files
for the thread from day one and walk backward across them.

**Delivery contract** (`index.ts:338-350`, ours to freeze): plain mode prints feedback on
stdout, empty on close, "The user approved." on approve, **exit 0 always** (a non-zero exit
from a Bash bang-prefix aborts the prompt before the model reads it). `--json` prints one
`{"decision":"approved|dismissed|annotated","feedback":"…"}`. `--hook` prints nothing on
approve/close and `{"decision":"block","reason":"…"}` on annotate. No size framing, no
bracketed paste. Hosts may kill our process group on a shell timeout (OpenCode: 120 s).

**Explicit input first.** `plannotator-tui last --stdin` and `PLANNOTATOR_TUI_HOST`/`PLANNOTATOR_TUI_SESSION`
overrides ship before any detection, so the tool is usable and testable without a host.

**Tests.** Every resolver and parser is a pure function over strings/paths with injected
`sessions_dir`, `projects_dir`, and a `parent_pid` closure — never the real `~/.claude`,
never a spawned `ps`. Plannotator's `session-log.test.ts` (1,621 lines) is the regression
inventory: slug rules, human-prompt filtering, last-message extraction edge cases, picker,
active branch, rewind, compact, ancestor walk, ancestor pids, cwd scan, `ps` parsing,
cross-platform cwd compare. Freeze the JSONL entry shape and our stdout contract; do not
freeze Codex file layout or anything derived from process tables.

## 10. The anchor stores the raw quote; context only ranks (2026-08-28)

Found by a test in phase 1: reconstructing the quote from prefix/suffix is unsound — an
empty suffix matches anywhere, so a deleted quote "resolved" to whatever now sits after the
prefix. `plannotator-tui.quote` holds the selected raw-source text and is the only thing the
resolver searches for. The byte range is a shortcut (trusted only when it still holds the
quote between its context); prefix/suffix and the block hint only rank occurrences. A quote
that is not in the document is an orphan, always.

## 11. Submit is delivery, and delivery is a seam (2026-08-28)

The standalone app has no submit step: every annotation is saved to JSON as it is made, and
`E` copies the feedback text to the clipboard. "Send this review back to the agent" is a
Herdr concern, because only Herdr knows which agent sits in which pane.

The app is built so that is a plug, not a rewrite:

```rust
/// Where rendered feedback goes when the user sends it.
pub(crate) trait Delivery {
    fn describe(&self) -> String;              // shown in the footer: "send → clipboard"
    fn deliver(&self, feedback: &str) -> Result<()>;
}
```

- `Clipboard` is the only implementation in 2b, and the default everywhere.
- The Herdr plugin (phase 5) adds `HerdrAgent { pane_id }`: `herdr agent prompt <pane>
  <feedback>`. Verified in Herdr's source (2026-08-28): an overlay/split pane's
  `HERDR_PLUGIN_CONTEXT_JSON` is snapshotted **before** the new pane spawns
  (`src/app/api/plugins/panes.rs:51`), so `focused_pane_id` / `focused_pane_agent` name the
  pane that was focused when plannotator-tui was triggered — the agent's pane. An explicit
  `--deliver-to <pane>` overrides. `agent prompt` takes the text as one argument, honors
  the pane's bracketed-paste mode, sends Enter after 300 ms, and returns `agent_blocked`
  without sending if the agent is waiting on a dialog; the footer shows that. The footer
  always names the target.
- `plannotator-tui last` (phase 4) adds the host deliveries (stdout with exit 0, hook JSON).
- The feedback text is produced by one function (`export::feedback`) regardless of target,
  so what an agent receives from Herdr is byte-identical to what the clipboard gets.

This is decision 6's delivery seam made concrete. Nothing else in the app knows about
Herdr; `HERDR_ENV=1` only selects the implementation.

## 12. Placement is the user's, and one launcher serves humans and agents (2026-08-28)

Where plannotator-tui opens inside Herdr — full-screen overlay, split beside the agent, or a
modal popup — is a preference, not a property of the entry point. It lives in plannotator-tui's
own config (`[herdr] placement`, `~/.config/plannotator-tui/config.toml`), because Herdr has no
per-user plugin settings and a manifest cannot express "the user prefers". The parser is
strict: an unknown key is an error that names it, so a typo never silently falls back.
`PLANNOTATOR_TUI_PLACEMENT` and `--placement` override for one launch; the agent skill uses
`split` because watching the agent react is the point of that path.

All entry points run the same command, `plannotator-tui herdr open [PATH]`. A manifest action runs
it with Herdr's invocation context (the focused pane's folder, or the Ctrl-clicked
`file://` link, and the focused pane's agent as the feedback target); an agent runs it from
its own pane, where `HERDR_PANE_ID` is the caller and therefore the target. The launcher
resolves file, target and placement, then execs `herdr plugin pane open` with explicit
`PLANNOTATOR_TUI_FILE` / `PLANNOTATOR_TUI_DELIVER_TO` / `PLANNOTATOR_TUI_DELIVER_AGENT`, so the pane never
has to guess where it came from. Inside the pane `HERDR_PANE_ID` is plannotator-tui's own pane
and is never a target. `argv` construction is a pure function with exact-string tests.

Verified live (Herdr 0.8.2, disposable named session, a `cat` renamed `claude` standing in
for the agent): `agent prompt` delivers a multi-line feedback body verbatim; the manifest
action opens the overlay in folder mode on the agent's cwd; `--placement` on `plugin pane
open` overrides the manifest, so one `doc` entrypoint serves all three placements.

## 13. Sending is a button, and the record remembers it (2026-08-28)

Herdr is mouse-first, so the send is a visible control in the header, not only `E`. Its
label is derived from the delivery target and the send state — `Send 3 to claude ▸`,
`Sent ▸ claude`, `claude at a dialog · copied · click to retry`, or `Copy 3 as feedback`
outside Herdr — so the user always knows where feedback goes before pressing anything.
The button and `E` call the same function; there is no second path.

Delivery outcomes are typed (`Blocked`, `Unavailable`, `Failed`) because the app reacts
differently: a blocked agent means "retry later", so the text is also put on the clipboard
and nothing is lost; a missing agent means the clipboard is the target now.

Amended 2026-11-19: a blocked agent no longer copies. With the agent picker, the agent at a
dialog is a target you chose, and a copy you did not ask for overwrote your clipboard while the
notes stayed pending anyway. Now a blocked send sends and copies nothing, keeps the notes
pending, and the button and footer say the agent is at a dialog; `E` retries. This holds for
every agent target (Herdr, Rex, herdr-core, a delivery command's exit 75) in document and code
reviews. A missing agent (`Unavailable`) still copies.

Amended 2026-11-23: once everything is sent the button reads `Sent ✓ ▸ claude` (`Copied ✓`
for the clipboard) instead of a zero count, and a blocked agent reads
`claude at a dialog · retry (E)` in document and code reviews alike. Each state takes its text
and background colours from the 256-colour table, never from the 16 ANSI colours a terminal
theme remaps, at 4.5:1 or more in the dark and light themes. The same holds for the Approve and
Review buttons, the floating toolbar's labels, the current search match and the light cursor;
one table-driven test (`ui::chips`) checks every pair.

`annotations.json` gains `deliveries: [{at, target, annotation_ids}]`. It is what lets the
button say "Sent" after a restart and, later, lets Workspaces know which comments the agent
has already seen. It is append-only and absent until the first send, so records written by
earlier builds load unchanged. A folder-wide send is recorded on the open file only; the
per-file state is a UI convenience, not an audit log.

## 14. What the real transcripts changed in decision 9 (2026-08-28)

`plannotator-tui-hosts` was built against decision 9 and then checked against this
machine's live Claude Code and Codex files. Four things the rules did not say:

- `attachment` entries carry `uuid`/`parentUuid` and sit inside the parent chain. The branch
  walk passes through them and rendering skips them; skipping them from the walk would make
  every chain look dangling.
- `/compact` is a `system` entry with `subtype: "compact_boundary"`, `parentUuid: null` and a
  `logicalParentUuid`, followed by a `user` entry flagged `isCompactSummary` /
  `isVisibleInTranscriptOnly`. The summary is not a human prompt. The file-order fallback
  after a compact works as specified.
- `<task-notification>` is another machine-written prefix on `user` entries; it joins the
  human-prompt filter.
- Codex assistant messages carry `phase` (`commentary` | `final_answer`); both are returned
  newest first so the final answer is the default pick. Subagent rollouts
  (`payload.source.subagent`) have their own thread ids and are excluded when choosing a
  thread — grouping by `session_id` would merge a reviewer's output into the main thread.

`visibility` and `isSidechain` did not appear in the sampled transcripts; the rules stay,
covered by synthesized fixture entries. The stdout contract (`--print`: newest reply, exit 0
always, errors on stderr) is frozen as decision 9 required.


Peer-reviewed against Plannotator's source at main by the plannotator-ops session
(2026-08-28): the attachment-in-chain rule matches Plannotator exactly; the compact-summary
exclusion, the `<task-notification>` prefix, the explicit Codex subagent skip, and
multi-rollout grouping are stricter than Plannotator (which has an open bug, #1367, on the
last one). Keep them; do not regress to match.

Reference survey (plannotator-ops, 2026-08-28, Plannotator at main): only Claude Code,
Codex, Copilot CLI and Droid have on-disk transcript readers there. Copilot sessions
(`~/.copilot/session-state/<uuid>/`) are found through `inuse.<pid>.lock` files matched
against the ancestor pids — in Herdr the pane's pid is a direct hit — with a cwd ladder as
the fallback (`copilot-session.ts`); a lock only counts while its pid still names a Copilot
process. Droid (`~/.factory/sessions/<slug>/`) reuses Claude's entry shape with `id` /
`parentId`, has no rewind tree and no per-process metadata, so its current session is the
newest log for the cwd's slug (else the first ancestor directory with logs), read in file
order and never falling through to an older sibling. Both are mirrored here with fixtures
cut from real sessions on this machine. OpenCode is an API bridge in Plannotator and Gemini
CLI is env-detected only; neither has a format to mirror, so in Herdr they fall back to the
pane's screen text.

**Pi** (2026-08-28). Sessions live in `~/.pi/agent/sessions/--<cwd with its leading slash
dropped and `/`, `\`, `:` as `-`>--/<timestamp>_<uuid>.jsonl` (`PI_CODING_AGENT_SESSION_DIR`
or `PI_CODING_AGENT_DIR` override; legacy flat files directly under `sessions/` still
exist). Every entry carries `id`/`parentId` — messages, model and thinking-level changes,
compactions, custom entries — so the active branch is the chain from the newest entry with
an id, which is what pi's own `getBranch()` returns (no lane records are written to v3 files;
operation records are in-memory only, so there is no on-disk turn marker). Unlike Claude
Code there is **no file-order fallback**: a chain that cannot be reconstructed yields nothing
rather than the wrong messages. Rendering matches Plannotator's `pi-extension/assistant-message.ts`
exactly: a `message` entry whose `content` is an array, text = the `text` blocks joined with
`\n`, whitespace-only (toolCall-only) entries skipped, one entry = one message keyed by the
entry id, timestamps normalized to ISO (numbers are Unix ms). There is
no pid registry, so a running pi is matched by cwd (the Herdr launcher passes the agent
pane's cwd as `PLANNOTATOR_TUI_CWD`), newest first, skipping sessions that hold no message
yet. pi exports `PI_CODING_AGENT=true` and `AI_AGENT=pi` into the shells it spawns; both
select the pi host after the Codex marker.

**Oh My Pi and Hermes CLI** (2026-08-29, plannotator-tui#24, #25). OMP is a pi harness: same
entry format, same encoded-cwd layout, rooted at `~/.omp/agent/sessions`, and it reuses pi's
`PI_CODING_AGENT_SESSION_DIR` / `PI_CODING_AGENT_DIR` overrides (`oh-my-pi/packages/coding-agent/src/cli/args.ts`),
so `omp` is pi's reader over another root. Its `OMPCODE` marker selects it last of all the
markers, as Plannotator orders them, and `AI_AGENT=omp` first, before pi's own flag which OMP
also sets. Hermes CLI has no transcript files: conversations are rows in SQLite
(`~/.hermes/state.db`, `HERMES_HOME` override, WAL mode), addressed by the session id Herdr
reports. The reader opens the database read-only (`mode=ro`, so the live WAL is visible),
falls back to `immutable=1` only when the shared-memory index cannot be mapped (a stale read
beats touching a running agent's store), and issues one query over
`idx_messages_session_active`, newest first. Both arrive from Herdr through `agent_session`
(`kind: path | id`) rather than host+pid discovery; a transcript path handed over without a
host name is recognised by its first lines (`sniff`), so any Herdr-integrated agent that
writes one of the known formats works without a host table entry.

Source-verified 2026-08-29 against `NousResearch/hermes-agent` (`hermes_state_common.py`,
`hermes_state.py`, `hermes_state_search.py`, `hermes_constants.py`) and `oh-my-pi`
(`packages/utils/src/procmgr.ts`): Hermes writes `messages.timestamp` with `time.time()`
(Unix seconds); `active=0, compacted=0` rows are rewinds the user took back and
`active=0, compacted=1` rows are compaction archives, so `active = 1` is the right filter;
the session id Herdr reports is `sessions.id`; `HERMES_HOME` else `~/.hermes`
(`%LOCALAPPDATA%\hermes` on Windows). omp exports only `OMPCODE=1` and `CLAUDECODE=1` to
child shells, no pi marker, so the marker chain reaches `OMPCODE` correctly.

**OpenCode** (2026-08-29). OpenCode 1.x keeps sessions, messages and parts in one SQLite
database, not transcript files: `$OPENCODE_DB`, else `<xdg data>/opencode/opencode.db` where
the xdg data dir is `$XDG_DATA_HOME` or `~/.local/share` on every platform (`packages/core/src/global.ts`
uses `xdg-basedir`, which has no Windows branch; `packages/core/src/database/database.ts`
names the file). A message's text is its `part` rows of type `text` in creation order;
parts flagged `synthetic` (context OpenCode injects) or `ignored` are not something the user
or model wrote and are skipped, as are `reasoning`, `tool` and `step-*` parts, so an
aborted assistant turn with no text does not take a picker slot. Herdr's OpenCode manifest
carries no session id, so the reader picks the newest top-level (`parent_id IS NULL`,
subagent sessions excluded), unarchived (`time_archived IS NULL`) session whose
`session.directory` equals the agent pane's cwd (`PLANNOTATOR_TUI_CWD`), falling back to the
newest session started in an ancestor of that cwd, since OpenCode records its launch
directory and the pane may have moved. `--session-id` addresses a session directly. The
database is opened read-only exactly as for Hermes (shared opener, `mode=ro` then
`immutable=1`); one query joins `message` and `part` newest-message-first. `OPENCODE=1` in the
environment now selects this host instead of reporting it unsupported. Verified live against
opencode 1.18.23 (`~/.local/share/opencode/opencode.db`, 45 MB, WAL) on 2026-08-29.

**OpenCode 2** (2026-08-30, plannotator-tui#40). The `opencode2` binary (`anomalyco/opencode`,
branch `beta`, `packages/cli`) keeps the same data directory and, on the standard channels
(`latest`, `dev`, `beta`, `next`, `prod`), the same `opencode.db`, but writes to new tables:
`session_v2` (the columns this reader uses are unchanged: `directory`, `parent_id`,
`time_updated`, `time_archived`) and `session_message` (`type` is the role, `seq` the order,
`data` the payload; an assistant's text is `content[].type == "text"`, a user's is `text`;
`synthetic`, `system`, `skill`, `shell`, `compaction` and the `*-switched` rows are not
rendered). This version has no part table; 2.4 adds one (below). Other channels use
`opencode-<channel>.db` beside it (`packages/cli/src/server-process.ts`). After the v1 migration both table families hold data,
so the reader now considers every `opencode*.db` in the data dir and both schemas, and picks
the newest top-level unarchived session for the cwd across all of them; a `--session-id` is
looked up in whichever table holds it. Verified against the `beta` source
(`packages/core/src/session/sql.ts`, `packages/schema/src/session-message.ts`,
`packages/util/src/global-roots.ts`) and a mixed-schema fixture reproducing the report.

**OpenCode 2.4** (2026-11-25, plannotator-tui#209, #203). OpenCode 2.4 (migration
`20261029002625_session_part`) writes each part of an assistant message as its own
`session_part` row (`message_id`, `session_id`, `ordinal`, `type`, `data`) and leaves
`session_message.data.content` empty, so the reader found no recent replies. A session
resumed under 2.4 holds both shapes. A reply's text is its inline `content[]` text when it has
any, else its `text` parts in `ordinal` order, so no reply is listed twice; `reasoning`,
`tool` and `step` parts, and parts flagged `synthetic` or `ignored`, are not reply text. The
shape is decided per reply, not by `session_v2.version`, which a resumed session keeps.
OpenCode's own reader (`withParts` in `packages/core/src/session/history.ts`) shows the parts
and then any inline content; both exist only when an older build wrote to a message 2.4 had
split. A database without `session_part` reads as before, and the part query is prepared on
the first reply that needs it, so a session whose replies are all inline never depends on that
table's columns. A part row that will not parse fails the read and names the session, message
and database: it was selected for that reply, so skipping it would drop text silently.
Verified against the `dev` source (the migration, `packages/core/src/session/sql.ts`,
`history.ts`, `projector.ts`) and a synthetic 2.4 database.

**Command Code** (2026-10-27, plannotator-tui#106). Command Code writes pi's session format:
a `session` header with the `cwd`, then `id`/`parentId` entries (`message`, `session_info`,
`model_change`, ...), so it is pi's reader over another layout,
`~/.commandcode/projects/<slug>/<uuid>.jsonl`. The slug is `@sindresorhus/slugify(cwd)` or
`root` (`getProjectDirName` in `command-code` 1.88.0): lowercased, camel case split into
words, every run of other characters one `-`. That is lossy (`/w/My Proj` and `/w/my-proj`
share a directory) and non-ASCII is transliterated, which we do not reproduce, so a session
counts for a cwd only when its header names that cwd: the slug directory is searched first,
then every project directory, newest by last write as pi ranks them, and a cwd with no
session of its own yields nothing rather than another folder's reply. The same directories
hold `<uuid>.checkpoints.jsonl` sidecars; only uuid-named files are sessions. Herdr labels the
agent `cmd` (the foreground process is `node`, which names no agent), so the label selects the
host and the pane's cwd selects the session. Command Code reports its session id to Herdr
when it runs its own Herdr integration; that id is looked up as `<id>.jsonl`, slug directory
first.

**Antigravity CLI** (2026-10-27, herdr-annotate#70). `agy` keeps one directory per
conversation in its app data directory (`$ANTIGRAVITY_CLI_HOME` or `$ANTIGRAVITY_APP_DATA_DIR`, else
`~/.gemini/antigravity-cli`, `%USERPROFILE%` on Windows):
`brain/<conversation id>/.system_generated/logs/transcript_full.jsonl`, one step per line.
`transcript.jsonl` beside it truncates long `content` and is never read. A reply is a
`PLANNER_RESPONSE` step's non-empty `content`, verbatim; a step that only calls tools has
none. Prompts are `USER_INPUT` steps wrapped in `<USER_REQUEST>`/`<ADDITIONAL_METADATA>`,
returned as written because only replies are shown. Each step's `step_index` is its message
id. Herdr labels the agent `agy` and reports the conversation id as `agent_session`
(`kind: id`), which names the transcript directly. Without an id, the conversation is chosen
by folder, and a transcript does not record its folder. Two other files do:
`conversation_summaries.db` (`workspace_uris`, a JSON array of `file://` URIs, per
`conversation_id`) and `history.jsonl` (each prompt's `workspace`, and its `conversationId`
from the second prompt on). Both are read, the database read-only through the same
`immutable` fallback as the other `SQLite` hosts. Subagent rows (`parent_conversation_id`
set) are skipped. A conversation whose workspace is the cwd wins over one whose workspace only
contains it, and the newest transcript by last write wins within each. When the database is
missing or unreadable, the history alone decides. A transcript nobody ties to the cwd is never
shown, so an unverified newer conversation does not stand in for this folder's. The error
names both files and the database failure. Verified against `agy` 1.2.7's files on macOS and
the sample in herdr-annotate#70. The `presence/<id>.lock` files outlive their sessions and are
not used.

**Grok Build** (2026-12-27, plannotator-tui#281). One home (`$GROK_HOME`, else `~/.grok`) holds
two generations of sessions, and the installed base has both. In either, `active_sessions.json`
lists the sessions open in a terminal with their process ids, and shells get `GROK_SESSION_ID`.
Herdr labels the agent `grok` and reports that id. `sessions/<folder>/prompt_history.jsonl` holds
prompts only, so it cannot pair a reply with its prompt and is not read.

- Grok 1 (`updates.jsonl`): one update per line. Replies are `agent_message_chunk` runs; thinking,
  tool calls and turn bookkeeping are other kinds. `/rewind` appends a `rewind_marker` whose
  `target_prompt_index` counts prompts, hidden ones included; we drop everything from that prompt
  on, as Grok does when it reopens the session. Compaction leaves the file alone. Checked against
  the published source (`xai-org/grok-build`) and sessions 1.0.116 wrote.
- Grok 2 (`session.sqlite`): protobuf records addressed by hash. We read the wire format with a
  few lines of our own (`grok/wire.rs`) rather than add a protobuf dependency, and take field
  numbers from the schema 2.0.25 ships. The root names the turns that are still in the
  conversation, so rewound ones are never seen. A manifest version other than 1 is an error, not
  a guess. Checked against sessions 2.0.25 wrote.
- A session continued from Grok 1 keeps its id and is in both stores. The database has all of it,
  so it is read, unless the old file's last line is newer than the database's last update.
- A process that registered one session is showing it: exact, and the "no reply yet" page when
  nothing is written. A crash leaves the registration behind and the pid can go to another
  program, so it counts only while `ps` names the process as Grok; where there is no `ps`
  (Windows) it never does. An id that is listed there but not on disk is a new session, not an
  unknown one. After `/new` it is listed with both, and nothing says which one is on
  screen, so the newest with a reply is shown as a guess. Without a registration, so is the
  newest top-level, visible session started in the folder.

**Devin CLI** (2026-12-27, plannotator-tui#281). One database, `sessions.db`, in
`$DEVIN_SESSIONS_DIR/cli`, else `$XDG_DATA_HOME/devin/cli`, else `~/.local/share/devin/cli`
(`%APPDATA%\devin\cli` on Windows, not verified); `$CHISEL_SESSION_DB` names the file itself.
Messages are nodes with parents, and `sessions.main_chain_id` is the conversation's newest
node, so the parents of that node are the conversation: rewound branches and subagents are
other chains in the same table and are never reached. After a compaction the new chain starts
at a summary node whose metadata has `summarized_from`; the summary is hidden and the older
messages continue from there. A reply whose `message_id` was already seen is shown once: a
third-party reader of the same database reports that compaction writes messages again under
their old ids (Asymptote-Labs/agent-beacon#972); we have not seen it ourselves, but devin has
the metadata key for it, `compact/prior_node_ids`. Herdr labels the agent `devin` and reports
the session id. Without one, the newest visible session started in the folder is a guess.
`session_locks/<session id>.lock` beside the database holds the id of the process that opened
the session, but stays after the session is closed and after Devin exits, so it only puts this
process's sessions before the folder's others; the choice remains a guess. Devin's shells carry
no session id that we found, so inside one `last` needs `--host devin`. Checked against the
schema and queries in devin 3000.18.13, and against how that binary, signed out, replays
databases we filled; we have not seen a session written with a model behind it.


## 15. The cursor can roam before selecting, and list items are blocks (2026-09-18, 2026-12-01)

Keyboard selection always anchored at the selected block's first row, because block mode
had no row movement: commenting on the seventh bullet of a list meant the mouse. `i` now
enters roaming: the visual-mode motions move the cursor with nothing selected, `v` anchors
there, `Esc` (or any block key) returns to block mode.

A vim-style `o` that swaps anchor and head inside visual mode was rejected: it still forces
the selection to start at the top and be shrunk from below.

Splitting a top-level list into one block per item was first built here and dropped, because
it changed rendering (a gap row between every bullet). It came back on 2026-12-01 as the
default, with rendering unchanged:

- **Each item of a top-level list and each term of a definition list is a block.** `j`/`k`
  step to the next bullet and `c`, `a`, `d` and `x` act on one, as in Plannotator, where a
  list item is a block of its own. An item keeps the lists nested in it, and a quote stays
  one block by default. `[ui.blocks]` keeps any kind whole; `--blocks` and
  `--annotate-block` always use the default, so their indices after a list differ from 0.14.
- **Rendering is row for row what the whole list draws.** The renderer starts every item on
  the line after the one before, tight or loose, so items have no gap row between them; an
  item whose last code block the next item follows keeps the blank row the closing fence
  leaves; an item of a loose list is drawn loose, though alone it may read as a tight list
  of one; an ordered item keeps its number in the list. A test compares split and whole
  output, rows, styles and source cells, over tight, loose and nested lists, code, a table
  or HTML in an item, ordered and task lists, definition lists and a list in a quote.
- **`lists = "nested"` cuts the lists in items too.** The whole list is rendered once and
  its lines dealt out to the items by the source they show; a line that shows none, such
  as an empty item's bullet, goes with the item it was drawn for, so an empty item owns its
  bullet row. A nested item starts on its marker's line, wherever the parser opens it.
- **Saved notes don't move or go missing.** A note's block hint is still the index of the
  top-level block, whatever the cut. `x`, the rail's highlight and the image keys match a
  note to every block it covers, not only the block its range starts in, so a note made on
  a whole list before is found from each of its items.

Roaming stays: it reaches any line, inside an item or a nested list too.

## 16. Images on a note are local paths under `plannotator_tui` (2026-10-27)

A note can carry images, rebuilt from plannotator-tui#73. Workspaces' `attachments` holds
uploaded `https://` URLs and rejects anything else, so a local file cannot go there. The
paths live in the annotation's own `plannotator_tui` namespace (`{"images": ["/abs/a.png"]}`),
omitted when empty, so a note without images keeps the server shape and older records load
unchanged. Feedback writes one `Image: <absolute path>` line per image: the whole line is the
path, so spaces need no escaping, and agents open a path more readily than a `file://` URL.
Nothing is copied or uploaded; uploading belongs to a future Workspaces sync.

## 17. Gate mode: an explicit Approve and one decision per review (2026-10-28)

Rebuilt from plannotator-tui#121. Quitting with no notes was ambiguous: a wrapper could not
tell "approved" from "closed", and had to guess. `--gate` adds an Approve action (`A`, and a
header button on the edge), separate from Send and quit, and makes the review end with one
decision: `approved` (Approve; unsent notes ride along as approval notes), `annotated` (a
successful Send) or `dismissed` (quit). Decision 2 still holds: approval is not a kind of
annotation, it is this per-review object.

The output contract is Plannotator's `annotate --gate`, read from
`apps/hook/server/strict-annotate-result.ts`, `annotate-output.ts`, `host-result.ts` and
`packages/shared/prompts.ts`, `feedback-archive.ts`, `packages/server/annotate.ts`:

- Plaintext (`--gate`): `The user approved.`, or the `approvedWithNotes` prompt with a
  `File:`/`Folder:` line when notes ride along; the feedback on a send; nothing on quit.
- `--json`: one line, `{"decision":…,"feedback":…}`, plus `annotationCount` and `target`
  as the browser adds them. `--json` alone decides without an Approve, as in the browser.
- `--require-approval` exits 0 only on approval and 1 otherwise. `--result-file` publishes
  the strict record (decision and feedback only) atomically: a `0600` temporary file beside
  it, then a hard link, which fails rather than overwrite. Both need `--gate --json`, and
  under either one every failure of the gate itself exits 2, so a typo never reads as a
  rejection. Stdout is written before the file, as in the browser.
- The feedback archive gets the browser's decision words: `approved`,
  `approved-with-notes`, `feedback`, `dismissed`. A dismissal is archived only in a gated
  review; an ordinary quit still records nothing.

Where the TUI differs, and why:

- A send ends a gated review. An ordinary review stays open across sends; a gate cannot,
  because a script waits for exactly one answer.
- The review draws on stdout, so a gated review refuses to start when stdout is not a
  terminal (`$(…)` capture would hide it and wait forever). Scripts read `--result-file`.
- With no agent pane the target is the caller (`Send 2 new ▸ caller`): sending copies
  nothing to the clipboard, because the decision is the output.
- Plannotator's prompts can be overridden in its `config.json`; this client always uses the
  default wording. There is no free-text "Approve with a note…": a note on a block is the
  same thing here. The content digest in #121's last point is not built.

Inside Herdr, `herdr open --gate [--result-file PATH]` passes `PLANNOTATOR_TUI_GATE=1` and
`PLANNOTATOR_TUI_RESULT_FILE` to the pane, which delivers the approval message (or the
numbered feedback, as an ordinary send would) to the agent and publishes the result file.
The launcher returns when the pane opens, so it has no exit-code contract; it checks the
result path first so a taken name fails before anyone reviews.

`approve` is a new rebindable action. Its default key yields when a config already gives
`A` to an action that is live at the same time, so a config that loaded before still loads.

## 18. Approve in the code review (2026-12-02)

A code review that an agent waits on had no way to say "approved": quitting reads as closed,
and Send carries notes. `review --gate` (and `herdr review`, `rex review`, `hc review`, which
hand it to the pane) adds the same Approve as decision 17: `A`, rebindable as `approve`, and a
header button before Send. It delivers Plannotator's code review wording, not annotate's:
`DEFAULT_REVIEW_APPROVED_PROMPT`, or `DEFAULT_REVIEW_APPROVED_WITH_NOTES_PROMPT` when unsent
notes ride along (`composeReviewApprovedMessage` in `packages/shared/prompts.ts`). The archive
records `lgtm` or `approved-with-notes`, as the browser's code review does
(`packages/server/review.ts`). The notes it carries count as sent. They are Send's feedback,
`Review directory:` line included, without the review suffix that asks the agent to discuss
findings before changing code: the browser adds that suffix only when the review is not
approved (`apps/hook/server/review-output.ts`). The archive gets them the same way.

Approve goes where Send goes, through the same agent picker when nothing named a target and an
agent is within reach, so the two buttons never disagree about the agent. Where Send would fall
back to the clipboard, Approve copies nothing (a gate never does, decision 17): the approval is
for whoever ran the review, printed on stdout once the screen is restored, exit 0, as a gated
document review prints its plaintext decision. The picker's first row says so. Notes left
unsent on another scope this session showed are named first, as quitting names them.

Approve sits before Send in both reviews, and the document review moved its button off the edge to match. Send keeps the edge, where it has been in every review. On a narrow code review header Approve gives way after every chip but `no ws`.

`approve` is in no code review key context: a key given to it never takes one from a code
review action, and a gated review keeps only the `approve` keys they leave free.

Where it differs from decision 17, and why:

- Send does not end a gated code review. The diff moves as the agent answers notes, and the
  review follows it. Ending on each send would make the person reopen it every round. The
  agent reads the approval from the delivered message, so nothing waits on the pane's exit.
- No `--json`, `--require-approval` or `--result-file`. The code review draws on the terminal,
  so stdout is a terminal (it refuses to start otherwise), and a launcher's pane delivers to
  its agent. A pane opened where no agent is has nobody waiting: its approval is archived and
  printed into the pane as it closes. These can come when a caller needs them.
- Quitting delivers, prints and archives nothing, where decision 17 (and the browser's code
  review) archives `dismissed`. Send keeps a gated code review open, so a quit after sends is
  not "closed without feedback". Telling the two apart needs a rule no caller has asked for.

## 19. A review tells the terminal it waits on the person (2026-12-02)

A review in a tab out of sight waits without a sign. Rex's Program Status Protocol (OSC 7501,
<https://www.superlogical.com/rex/docs/build/program-status>) lets a program tell its terminal
what it is doing, and Rex marks the tab. Both reviews now use it
(`crates/plannotator-tui/src/program_status.rs`).

What is reported, and when:

- While a review is open, `state=blocked:kind=permission`, with a line that says what for:
  `Review a.md`, `Review 3 files · Uncommitted`. Under `--gate`, in either review, the line
  says `Approve` instead. A report goes out only when the line changes.
- When the review ends, `state=clear`, whatever it sent or approved, and whether the loop
  ended normally or a panic unwound it.
- When the event loop fails, `state=error` with the error, in place of the clear. A panic
  reports `error` too. The spec keeps `error` after the process exits, so the person sees it.

To whom: every report carries `id=plannotator` (and `app=plannotator`), so it goes to a record
of its own, a child of the root record. A program that runs the review in its own terminal, as
Pi does, keeps the root record for itself, and the review never touches it. The clear always
carries the id: a clear without one removes every record on the terminal.

The report is written only when stdout is a terminal, between frames. tmux and Herdr do not
pass OSC 7501 on, so a review inside them reports nothing that reaches Rex. Terminals that do
not know the sequence ignore it.

Every open review is flagged, gated or not: an open review is the person's turn, and an agent
behind it usually waits for the result. The change picker on its own is not flagged, and reports
nothing: no review is open yet, and the person is choosing what to review. The picker over an
open review keeps the review's mark.

The mark is cleared at the end, not left as `done` or `idle`. The spec drops `blocked` when the
process at the prompt exits. Under Pi that process is Pi, which goes on running, so the mark
would stay. A `done` would stay as well, and mark a tab for a review the person has already
finished.

## 20. A session with no reply yet is a page, not the screen (2026-12-03)

Inside Herdr, `last` shows the agent pane's recent output when it cannot open a reply
(`locate::screen_fallback`), with the reason in the status line. Right after Pi's `/new` that
was the usual result: Herdr names the new transcript at once, Pi writes it only with the first
message, and a first turn of tool calls has no reply text. Annotate opened on the raw terminal.

A session that is known exactly and has nothing to show yet is now its own case
(`locate::NoReplyYet`), not an error read as text. It applies when the transcript was named
for a named host and is not there yet, or when the transcript of an exact session (a path,
an exact id, a pid's registered session) holds no assistant text anywhere. Inside Herdr it
opens a transient page, `<host> · no reply yet`, that says so, with that reason (the
transcript, missing or empty) in the status line so a wrong or stale path shows. When the
pane can be read, `s` (`show-screen`, rebindable, a late action so older configs keep their
`s`) puts the pane's recent output in place of the page, the same document the fallback
shows. Notes on the page that are not sent yet keep it open: `s` asks to send or remove them
first rather than drop them.

"Anywhere" matters because some readers return less than the whole session. Codex reads only
the active turn, and Pi, Oh My Pi and Command Code read only the branch the session stands
on. A turn or branch with no reply in a session that has replied before is not a new session,
so the reader reports the plain "no assistant messages yet" error and the screen fallback
applies (`codex::has_reply`, `pi::has_reply`). The other readers already cover the whole
session: Claude Code falls back to file order when its branch has no reply, and Copilot,
Droid, Antigravity, Grok, Devin, Hermes and OpenCode read every message.

Unchanged: every other failure shows the screen with the reason, as before; outside Herdr
both cases are errors; `--print` prints nothing and exits 0. Hermes, OpenCode and Devin name a
shared database, so a missing one stays an error. The page is an ordinary transient document: notes
on it are possible and Send would send them, as on a folder's placeholder page.

## 21. A review tells the terminal how to bring it back (2026-12-04)

A terminal that restarts loses the review in its panes. Rex's Program Resume Protocol (OSC 7577,
<https://www.superlogical.com/rex/docs/build/program-resume>) lets a program tell its terminal
the command that reopens the screen, and Rex reruns it in the same pane
(`crates/plannotator-tui/src/program_resume.rs`). The terminal turns reporting on by putting
`OSC7577_TOKEN` in the program's environment. Each report is signed with it. Without it no
command is built and nothing is sent. A terminal that does not know the sequence ignores it.

What resumes:

- `plannotator-tui <file|folder>`, and the Rex, Herdr and hc pane launchers, resume as
  `[exe, <absolute path>]`. Notes persist in the data folder. The path alone restores the work.
- A code review that is not gated, run as `plannotator-tui review`, resumes as it was launched,
  rebuilt from its parsed arguments as `[exe, review, <absolute folder>, <scope flags>]`
  (`review/resume.rs`). Seen on Rex preview.26: a report with a flag before the folder matched
  no rule (`no_rule`), and the same report with the flag after it was trusted, so the flags go
  last. For a rule with `flags`, the record takes its flags from the command line the process
  started with, not from the report: a review started with `--staged` that reported no flag
  came back with `--staged`, and a reported `--pr 12` the process was not started with was
  dropped. A scope picked after launch is never reported. A pull request given without `--pr`
  (`12`, `#12`, a link) doesn't report: Rex would drop the `--pr` and bring back
  `review <folder>`, a review of the uncommitted changes. The pane launchers' code review
  (`pane review`) doesn't report, since its argv names pre-restart panes.

`exe` is the bare `plannotator-tui` when `PATH` finds this same binary by that name, and the full
path otherwise. A Rex trust rule names a program, and a path would tie the rule to one install.

Rex Annotate's `setup{}` (`src/rex/annotate.lua`) adds the trust rules, by the bare name and by
the path `rex install` wrote, after the actions and inside `pcall`, so a Rex that rejects a rule
still loads the actions and keys. `setup{ resume = false }` leaves them out. A test fails when
the rule's flag list and `scope_flags` in `review/resume.rs` disagree.

The rules are on unless turned off. They only rerun a review of a path under the home folder
(the home folder itself does not match), which the person had open in that pane, so they are
narrow, and Rex's built-in `claude` rule trusts more. The six rules the README asked people to
paste by hand meant nobody got the feature.

What does not, and why:

- `--gate`, `--json` and `--result-file` runs. The caller reading stdout or the result file is
  gone after a restart, so a reopened review would have nobody to answer.
- A review Pi drives. It only means something inside Pi, and Pi resumes itself.
- `last` and `terminal` show a snapshot of another pane or a transcript. `find` and the headless
  tools don't draw a screen.

When it clears: only when the person quits, which is the event loop returning `Ok`. A hang-up,
SIGHUP or SIGTERM, a panic and a loop error all exit without a clear, since those are the
restarts resume exists for. The terminal drops a record itself when its owner exits outside a
terminal shutdown. For that reason the reporter has no `Drop`, unlike decision 19's, which
clears on drop.

A report goes out when the command changes, and again after the editor gives the terminal back,
since the editor may have reported over it.

No child inherits `OSC7577_TOKEN`, as the spec asks of a program that reports. A program the
person runs in the foreground, such as `nvim`, reports resume itself, and it must not do that as
this review. Every program the app starts, the editor and the deliver command as well as `git`,
`gh`, `rex` and `herdr`, is made by one function that removes the variable
(`plannotator_tui_review::children::command`). Removing it from the process environment at
startup would cover every child at once, but `std::env::remove_var` is `unsafe` in Rust 2024,
and the workspace forbids `unsafe`.

Out of scope: scroll and cursor position, resuming `last`, and carrying the delivery target
across a restart. After a restart Send falls back to the deliver command, then the clipboard,
and the agent picker can aim it again.

## 22. A comment on the whole document is a note without text (2026-12-25)

`M` (`change-comment`) works in documents and agent replies as it does in the code review. The
comment is an ordinary annotation with an empty anchor and `{"global": true}` in its
`plannotator_tui` namespace, omitted otherwise, so older records load unchanged and records
without one keep their shape. An older plannotator-tui keeps such a note, flag included, and
counts it as an orphan. The Plannotator browser app does not read these records; its own name
for the same thing is `GLOBAL_COMMENT`. The feedback archive, which it does read, gets its
`scope: "general"`.

The feedback lists these comments after the numbered notes, so an instruction can refer to the
notes above it. The code review keeps them first, as the browser does. The notes rail shows them
first in both, where they stay in view.

`change-comment` stays out of the document contexts the key check reads. A config that gave `M`
to a document action, or `change-comment` a document action's key, loads as before, and the
document's own action wins.

## 23. Notes near the bottom move up, and the box stays while the text scrolls (2026-12-28)

A note starts at its text's row or right below the note before it. When the last ones would run
past the rail's end, they move up just enough to fit and push the ones above only as far as
needed (`app/rail_place.rs`). If the notes on screen are taller than the rail together, the
highlighted ones get their rows first, the newest of them leading, so a note just saved is always
shown. The comments on the whole document keep their place at the top.

While a text box is open, scrolling moves the document alone. The box is placed by the scroll
position it was first drawn at, because a box that followed its text would leave the screen with
it. Saving leaves the view where the reader scrolled to.

## 24. A Mermaid block is drawn as a diagram, and its source stays the text (2026-12-28)

A top-level `mermaid` block shows its drawing in place of its source, and `T` (`toggle-diagram`)
switches. Showing both would push the plan apart for something the reader has already seen.

`merman` draws. On six diagrams and sixteen bad inputs it gave a drawing or an error every time,
207 ms at the slowest, and it takes a deadline and can be stopped. The other two crates tried,
`mermaid-text` and `mmdflux`, each ran out of memory on one of those inputs and hung on another,
and a process out of memory cannot fall back to anything. `merman` costs some fifty packages and
about 5 MB of binary (Linux x86_64, measured with and without it under today's release profile).
That is with full LTO and the renderer compiled for size; in 0.27.0, without them, it was 6 to
8 MB. Measure size on a release build: `cargo install` ignores the workspace's release profile.
Only flowcharts, sequence diagrams and state diagrams are compiled in.

The drawing replaces rows only. The block's text and its source map stay the Mermaid source, so
notes, search, the records and the feedback are the same whichever is shown, and a note on a
drawing is on the whole block: no cell of a drawing says which source it came from.

Whenever there is no drawing the block is the code block it was: another type, a mistake, a
drawing wider than the text, a panic, or more than two seconds of drawing. `T` says which.

Drawings are made on at most four threads, in document order, and the first frame waits 50 ms for
them. One that is ready later is held while its block is on screen, since its height is not the
source's and the text under it would move. None is placed while a selection, a comment box or the
cursor is out.
