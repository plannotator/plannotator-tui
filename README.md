<img src="https://raw.githubusercontent.com/plannotator/plannotator-tui/main/docs/assets/banner.webp" alt="Plannotator TUI" width="720">

plannotator-tui lets you review your coding agent's work in the terminal. You annotate plans,
replies and code changes, and it sends your notes back to the agent as numbered feedback.

[![crates.io](https://img.shields.io/crates/v/plannotator-tui?style=flat-square)](https://crates.io/crates/plannotator-tui)
[![release](https://img.shields.io/github/v/release/plannotator/plannotator-tui?style=flat-square)](https://github.com/plannotator/plannotator-tui/releases)
[![ci](https://img.shields.io/github/actions/workflow/status/plannotator/plannotator-tui/post-merge.yml?branch=main&style=flat-square&label=main)](https://github.com/plannotator/plannotator-tui/actions/workflows/post-merge.yml)

<img src="https://raw.githubusercontent.com/plannotator/plannotator-tui/main/docs/assets/review.png" alt="A plan open in plannotator-tui, with two comments and a looks-good note in the notes panel" width="1200">

## Install

```sh
brew trust plannotator/tap && brew install plannotator/tap/plannotator-tui   # macOS, Linux
cargo install plannotator-tui
```

Prebuilt binaries for macOS, Linux and Windows are on the
[releases page](https://github.com/plannotator/plannotator-tui/releases). See
[Install](https://github.com/plannotator/plannotator-tui/blob/main/docs/install.md) for details.

## Use

### Annotate a file or folder

```sh
plannotator-tui docs/plan.md
plannotator-tui docs
```

Select text with the mouse or `v`, then press `c` to comment, `a` for looks good or `d` for
delete. [More](https://github.com/plannotator/plannotator-tui/blob/main/docs/documents.md).

### Annotate your agent's latest reply

```sh
plannotator-tui last
plannotator-tui last --newest
```

`last` reads the transcript of the agent that started your shell (Claude Code, Codex, Pi and
others) and lets you pick a reply.
[More](https://github.com/plannotator/plannotator-tui/blob/main/docs/agent-replies.md).

### Review code

```sh
plannotator-tui review             # uncommitted changes
plannotator-tui review --pick      # choose staged, unstaged, the branch or a commit
plannotator-tui review 123         # a GitHub pull request
```

You comment on lines, suggest code, and can post the notes to the pull request.
[More](https://github.com/plannotator/plannotator-tui/blob/main/docs/code-review.md).

### Send the feedback

Press `E`. When an agent opened the review, or you pick one with `P`, the notes arrive as its
next message. Otherwise they go to the clipboard.
[More](https://github.com/plannotator/plannotator-tui/blob/main/docs/sending.md).

Add `--gate` when a script or agent needs your sign-off:
[Approval gate](https://github.com/plannotator/plannotator-tui/blob/main/docs/gate.md).

## Works with

- [Herdr](https://github.com/plannotator/plannotator-tui/blob/main/docs/herdr.md): install the Herdr Annotate plugin.
- [Rex](https://github.com/plannotator/plannotator-tui/blob/main/docs/rex.md): `plannotator-tui rex install`.
- [herdr-core](https://github.com/plannotator/plannotator-tui/blob/main/docs/herdr-core.md): `plannotator-tui hc open`, `hc last`, `hc review`.
- [Pi](https://github.com/plannotator/plannotator-tui/blob/main/docs/pi.md): `plannotator-tui pi install`.
- [Any other agent](https://github.com/plannotator/plannotator-tui/blob/main/docs/other-agents.md): set a delivery command that reads the feedback on stdin.

## Configure

[Configuration](https://github.com/plannotator/plannotator-tui/blob/main/docs/config.md) ·
[Keys](https://github.com/plannotator/plannotator-tui/blob/main/docs/keys.md) ·
[Where data lives](https://github.com/plannotator/plannotator-tui/blob/main/docs/data.md) ·
[Headless commands](https://github.com/plannotator/plannotator-tui/blob/main/docs/headless.md)

## License

MIT. Design notes are in
[docs/decisions.md](https://github.com/plannotator/plannotator-tui/blob/main/docs/decisions.md),
engineering rules in
[AGENTS.md](https://github.com/plannotator/plannotator-tui/blob/main/AGENTS.md).

The binaries include `cssparser`, `cssparser-macros` and `dtoa-short`, which are under the
[MPL-2.0](https://www.mozilla.org/MPL/2.0/). Their source is on [crates.io](https://crates.io), at the
versions in [Cargo.lock](https://github.com/plannotator/plannotator-tui/blob/main/Cargo.lock).
