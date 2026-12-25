# Install

This page covers every way to install plannotator-tui.

## Homebrew (macOS, Linux)

```sh
brew trust plannotator/tap && brew install plannotator/tap/plannotator-tui
```

Homebrew 6 asks you to trust a third-party tap once before you install from it.

## Cargo

```sh
cargo install plannotator-tui
```

You need Rust 1.96 or newer.

## Prebuilt binaries

The [releases page](https://github.com/plannotator/plannotator-tui/releases) has one binary per
target, named `plannotator-tui-<target>`:

| Target | System |
|---|---|
| `aarch64-apple-darwin` | macOS, Apple silicon |
| `x86_64-apple-darwin` | macOS, Intel |
| `x86_64-unknown-linux-gnu` | Linux x86_64, glibc |
| `x86_64-unknown-linux-musl` | Linux x86_64, static |
| `aarch64-unknown-linux-gnu` | Linux ARM64, glibc |
| `x86_64-pc-windows-msvc` | Windows x86_64 (`.exe`) |
| `aarch64-pc-windows-msvc` | Windows ARM64 (`.exe`) |

1. Check the download against `SHA256SUMS` from the same release.
2. Make it executable.
3. Put it on your `PATH` as `plannotator-tui`.

On x86_64 Linux, use the `musl` build if the GNU build reports a missing `GLIBC_*` version, or
if you use Alpine. It is static: it needs no system glibc and no Rust toolchain.

## After an upgrade

Some integrations copy files at install time. Run their install command again after you
upgrade plannotator-tui:

- Rex: `plannotator-tui rex install` (see [Rex](rex.md)).
- Pi: `plannotator-tui pi install` (see [Pi](pi.md)).

## Check the install

```sh
plannotator-tui --version
plannotator-tui config     # the config file's path and the values in effect
```
