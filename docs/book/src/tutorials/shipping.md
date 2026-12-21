# Shipping

**Goal:** take the app you built and hand it to someone else: a release
binary, a package, and the platform-specific bundle each OS expects. This
chapter is honest about the line between what this repository ships today
and what the roadmap still owns.

## Build a release binary

During development you run the example
(`crates/alacer/examples/counter.rs`):

```sh
cargo run -p alacer --example counter
```

To ship, build with the release profile. This is the command the release
workflow itself runs:

```sh
cargo build --release -p alacer --examples
```

The binary lands under `target/release/examples/` (`counter.exe` on
Windows). The profile is the workspace's, in `Cargo.toml`:

```toml
[profile.release]
lto = "thin"
codegen-units = 1
strip = "symbols"
```

Thin LTO and one codegen unit trade build time for a smaller, faster binary;
`strip = "symbols"` drops the debug symbols you do not ship. These are the
knobs behind the [§13.5](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#135-zero-to-first-pixel-budgets-a-user-feels)
zero-to-first-pixel budgets: cold build, binary size (under 10 MB stripped),
and startup. A debug build is not a shipping build.

The release workflow ([`release.yml`](https://github.com/elcoosp/alacer/blob/main/.github/workflows/release.yml)) builds the examples on Linux, macOS and
Windows, stages the `counter`, `counter_view` and `scrolling_list` binaries as
platform-named artifacts, and attaches them to the GitHub release. That is
the whole distribution story the repository has today.

## Packaging: what exists, what is a row

Two different questions hide under "packaging":

- **The library on crates.io.** The pre-flight is
  [`scripts/check_publish.py`](https://github.com/elcoosp/alacer/blob/main/scripts/check_publish.py):
  it `cargo package`s the twelve workspace crates in DAG order and proves the
  published manifests resolve. The publish itself is the release train's,
  not this tutorial's.
- **The app on a user's machine.** This is where the roadmap rows live. The
  release runbook (`docs/production/release.md`) is roadmap row
  [M204](https://github.com/elcoosp/alacer/blob/main/docs/roadmap-production.md#r3--publish--supply-chain-0210-first-cratesio-cut--28-ad);
  it does not exist yet. The per-platform installers are future rows too, and
  this chapter will not invent their commands: there is no `cargo bundle`, no
  `cargo wix`, no AppImage recipe wired in this repository today. When the
  rows land, the runbook is the source.

## Platform notes

| Platform | Today | The row that owns the rest |
| --- | --- | --- |
| **macOS** | the release example binary runs from a terminal | [M224](https://github.com/elcoosp/alacer/blob/main/docs/roadmap-production.md#r5--platform-macos-0230--35-ad): a `.app` bundle script, `Info.plist` accessibility usage descriptions, codesign + notarization runbook |
| **Linux** | the release example binary runs from a terminal | [M216](https://github.com/elcoosp/alacer/blob/main/docs/roadmap-production.md#r4--platform-linux-depth--gpu-truth-0220--48-ad): `.desktop`/icon, AppImage, deb and flatpak recipes, portal dialogs |
| **Windows** | the release example binary runs from a terminal | [M236](https://github.com/elcoosp/alacer/blob/main/docs/roadmap-production.md#r6--platform-windows-0240--34-ad): a cargo-wix/WiX installer and a code-signing runbook |

Until those land, a terminal binary plus `ALACER_SOFTWARE=1` on a machine
with no GPU is the honest supported way to run an Alacer app.

## Exercise

Build the release examples, then compare the stripped `counter` binary's
size with the §13.5 budget (under 10 MB). Then build it again with
`strip = "none"` and explain where the difference went.

That is the series: [counter](counter.md), [todo](todo.md),
[dashboard](dashboard.md), shipping. The
[examples gallery](../reference/examples.md) is the next stop, and
[testing](../testing.md) shows how the framework proves each of these apps
headlessly.
