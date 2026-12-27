# Spec: annotate the agent's last message (`plannotator-tui last`)

Status: contract for phase 4, 2026-08-28. Detection and extraction rules are decision 9
(verified against Plannotator's source and this machine's `~/.claude` and `~/.codex`).

## Shape

- `plannotator-tui-hosts` (new lib crate): pure functions over strings and injected paths.
  Finds an agent's transcript and extracts its recent rendered messages. No spawning, no
  `~` lookups; the binary crate injects `sessions_dir`, `projects_dir`, a process-table
  snapshot, and env.
- `plannotator-tui last`: the CLI. Detects the host, finds the transcript, shows a picker of
  the newest messages, opens the chosen one as a transient document (`Provenance::AgentMessage`),
  and delivers feedback through the normal seam (clipboard standalone, the agent pane in Herdr).
- Herdr: `plannotator-tui herdr last` resolves the agent's pid from `herdr pane process-info`
  and opens the pane with `PLANNOTATOR_TUI_MESSAGE_PID`; `plannotator-tui herdr pane` is the
  pane entrypoint that reads the env and opens either a file or a message.

## `plannotator-tui-hosts` API (freeze this; F2 codes against it)

```rust
pub enum Host { ClaudeCode, Codex }
impl Host { pub fn label(self) -> &'static str }            // "claude", "codex"

pub enum Role { Human, Assistant }

/// One rendered message: every text block that shares the host's message id, in order.
pub struct Message { pub id: String, pub role: Role, pub text: String, pub at: Option<String> }

pub struct SessionMeta { pub pid: u32, pub session_id: String, pub cwd: PathBuf, pub started_at: u64 }

/// Env chain from decision 9; `PLANNOTATOR_TUI_HOST` overrides. Default Claude Code.
pub fn detect_host(env: impl Fn(&str) -> Option<String>) -> Host;

pub mod claude {
    pub fn parse_session_meta(json: &str) -> Option<SessionMeta>;
    pub fn project_slug(cwd: &Path) -> String;                       // [^A-Za-z0-9-] → '-'
    pub fn parse_ps(output: &str) -> Vec<(u32, u32)>;                // `ps -eo pid=,ppid=`
    /// The ladder (decision 9): ancestor pids → cwd scan → slug+mtime → parent dirs.
    /// `start_pid` is the process to walk up from (our ppid, or an explicit agent pid).
    pub fn find_transcript(
        sessions_dir: &Path, projects_dir: &Path, cwd: &Path,
        process_table: &[(u32, u32)], start_pid: u32,
    ) -> Option<PathBuf>;
    /// Newest `n` rendered messages on the active branch, newest first; falls back to file
    /// order when the chain is untrusted or the branch has no assistant text.
    pub fn parse_messages(jsonl: &str, n: usize) -> Vec<Message>;
}

pub mod codex {
    pub fn find_transcripts(codex_home: &Path, thread_id: Option<&str>) -> Vec<PathBuf>; // newest first, all files of the thread
    pub fn parse_messages(jsonl_files: &[String], n: usize) -> Vec<Message>;
}

pub enum HostError { NoTranscript(String), NoMessages(String), Io(std::io::Error) }
```

Human-prompt filter (decision 9) applies to `Role::Human`: not `isMeta`, not sidechain, not a
compact summary, and not a tool result (it has no text block). A slash command (`<command-name>`
with `<command-message>` and `<command-args>`, in either order) is kept as the command typed,
`/name args`; a name written without the slash gets one. Otherwise each text block is kept
unless it is machinery: it opens with a lowercase tag whose name holds a `-` or `_`, as the
tags Claude Code writes do (`<local-command-stdout>`, `<local-command-caveat>`, `<bash-input>`,
`<bash-stdout>`, `<system-reminder>`, `<task-notification>`, `<ide_opened_file>` and the like),
so a prompt that opens with pasted `<div>`, `<template>` or XML stays a prompt; or it is a marker
Claude Code writes (`[Request interrupted…`, `[This turn ended before it finished`,
`[Tool call did not complete`, `[Tool call interrupted`, `Operation stopped by hook:`). An
entry with no block left is not a prompt.

### The prompt each reply answers

The picker offers assistant messages only. Human messages are read to show what each reply
answers:

- `parse_messages(…, n)` returns, newest first, everything through the `n`th reply **and the
  prompt that reply answers**: past the `n`th reply, older replies are skipped and reading
  stops at the first human message. `n` still counts replies only.
- `pair_prompts(messages) -> Vec<Reply>` (`Reply { message, prompt: Option<String> }`) pairs
  each reply with the nearest human message before it. Replies in one turn share that prompt;
  a reply with none before it has `None`.
- What each host yields as `Role::Human`, so as a prompt:
  - Claude Code, Droid: the filter above.
  - Codex: the prompt event, which holds the text submitted: `user_message` (`message`) in a
    legacy rollout, `item_completed` with a `UserMessage` item (its `text` inputs) in a
    paginated one, the default since 0.147. A `user_message` with a `kind` other than `plain`
    (late-2025 versions logged context that way) is not a prompt. A rollout with no such events
    falls back to `user` message items, skipping any item with a context block (Codex's own
    list: `<environment_context>`, `# AGENTS.md instructions`, `<user_instructions>`, `<skill>`,
    `<user_shell_command>`, `<turn_aborted>`, `<subagent_notification>`, `<external_…>`,
    `<codex_internal_context …>`, `<hook_prompt …>` and the like, plus `<user_action>` review
    results and the compaction summary) and the label blocks around an attached image. Either
    way, context an editor adds before `## My request for Codex:` is cut, as Codex cuts it for
    thread titles.
  - pi, Oh My Pi, Command Code: `user` messages (content as blocks, or a plain string); tool
    results (`toolResult`), shell commands (`bashExecution`), OMP's `developer` messages and
    extension messages (`custom_message` entries) are not prompts. pi's expansion of
    `/skill:name args` into a `<skill name=… location=…>` element reads back as
    `/skill:name args`. Oh My Pi stores a skill invocation as a `custom_message` with
    `customType` `skill-prompt`; it reads as `details.prompt` (the draft as typed), else
    `/skill:<details.name> <details.args>`. A prompt template is stored expanded, so it reads
    as the expanded text.
  - Antigravity: the `<USER_REQUEST>` element of a `USER_INPUT` step, without the
    `<ADDITIONAL_METADATA>` around it.
  - Grok 1: a run of `user_message_chunk` updates, as typed (`displayText`) when Grok expanded
    it. Prompts Grok sends itself (`syntheticPrompt`, `hideFromScrollback`, `hostTurn`) and
    `!commands` are not prompts. Grok 2: a turn's user message, unless it is marked simulated
    or system-written; `!commands` are turns of another kind.
  - Devin: `user` messages with `metadata.is_user_input`; the rest is context Devin adds.
  - Copilot (`user.message` `content`, not `transformedContent`), Hermes (`user` rows) and
    OpenCode (`user` text parts that are not `synthetic` or `ignored`): as written.
- Picker: each row is two lines when any reply has a prompt: the time and first line, then
  the prompt on one line (whitespace collapsed), dimmed and cut to the width; a reply without
  one says `(no prompt in the transcript)`. The cursor marks both lines; a click on either
  opens the reply. With no prompts at all, or in a terminal too short for a box of two-line
  rows (fewer than 6 rows), rows stay one line. The box is never larger than the screen.
- Reply view: the prompt is quoted above the reply, dimmed, behind a bar in the gutter column,
  in at most 4 rows (blank lines left out); a longer prompt shows 3 rows and
  `… N more rows of the prompt`. The rows are carved out of the body before the document is
  laid out, so they are never document rows: no selection or note can reach them, feedback
  never quotes them, and line numbers are the reply's. The document keeps at least 6 rows, so
  a short pane shows fewer prompt rows, or none. With room for one row only, a longer prompt
  shows its first row ending in `…`.

Fixtures: `crates/plannotator-tui-hosts/tests/fixtures/claude-code.jsonl` and `codex.jsonl`,
cut from real transcripts on this machine with every text body replaced by a short
placeholder that keeps the structure: a `parentUuid` branch (rewind), streamed chunks sharing
one `message.id`, `thinking`/`tool_use` blocks, a `tool_result` user entry, an `isMeta`
user entry, an `isSidechain` entry, bookkeeping entries without uuids written last, and a
`/compact` root. Tests are pure functions over those strings.

## Environment (adds to the phase-3 contract)

```
PLANNOTATOR_TUI_MESSAGE_PID   open the last message of the agent with this pid (launcher → pane)
PLANNOTATOR_TUI_HOST          claude | codex; overrides detection (any context)
PLANNOTATOR_TUI_SESSION       explicit transcript path; skips detection (any context)
PLANNOTATOR_TUI_NEWEST        `1`: open the newest reply, no picker (launcher → pane)
```

`plannotator-tui herdr pane` precedence: `PLANNOTATOR_TUI_MESSAGE_PID` → `PLANNOTATOR_TUI_FILE`
→ `$PWD`. The delivery target is unchanged (`PLANNOTATOR_TUI_DELIVER_TO`).

## CLI

```
plannotator-tui last [--host H] [--pid N] [--session PATH] [--stdin] [--print] [--pick N] [--newest]
```
- default: detect → find → picker of the newest 25 assistant messages, each with its prompt →
  annotate → send.
- `--newest`: open the newest message instead of the picker. The other candidates are kept,
  so `p` opens the picker on them exactly as escaping it would have.
- `--print`: newest message text on stdout, exit 0 (the delivery contract from decision 9).
- `--stdin`: the document is stdin; no detection.
- Errors name what was searched: "no Claude Code transcript for pid 1234 (looked in …)".

## Herdr

- Action `last` in the manifest → `plannotator-tui herdr last`: target pane = context focused
  pane (agent) or `HERDR_PANE_ID`; `herdr pane process-info --pane <id>` → the process whose
  name identifies the agent (`claude`, `codex`; else the foreground group leader) → pid; host
  from that name; then `plugin pane open` as `herdr open` does, with
  `PLANNOTATOR_TUI_MESSAGE_PID`, `PLANNOTATOR_TUI_HOST`, `PLANNOTATOR_TUI_DELIVER_TO`.
- `herdr last --newest` adds `PLANNOTATOR_TUI_NEWEST=1`, which the pane reads as `--newest`.
  `herdr open` has no picker to skip and rejects the flag.
- In the pane, `find_transcript` starts at that pid (`sessions/<pid>.json` is a direct hit), in
  `CLAUDE_CONFIG_DIR` (else `~/.claude`) and then in each `[last] claude_profile_dirs` entry.
  The launcher adds `--env` for each agent home (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, …): the
  value the agent process was started with where macOS or Linux shows it, else its own
  (`src/agent_homes.rs`). Rex and herdr-core launchers do the same through `env`.
- Manifest pane command becomes `plannotator-tui herdr pane`.
