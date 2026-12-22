# Security policy

Alacer is a Rust GUI framework: twelve crates, no `unsafe` code
(`unsafe_code = "forbid"`), with reactive state, incremental layout, text,
rendering, accessibility, widgets, platform services, a headless test harness
and a Causality inspector. This file says how to report a vulnerability, which
versions get fixes, what is in scope, and what is a documented limit rather
than a vulnerability.

## Supported versions

Alacer is pre-1.0: the current minor line is the one that receives security
fixes. Older lines get a fix only when it backports cleanly, and best effort
otherwise. The current line is the workspace version in `Cargo.toml`
(`0.17.0` at this writing).

| Version        | Supported                                                         |
| -------------- | ----------------------------------------------------------------- |
| `0.17.x`       | Yes — the current minor line: security fixes land here first       |
| `0.16.x`       | No — best effort only (a fix is backported when it applies cleanly) |
| `< 0.16`       | No — best effort only                                              |

A fix is released as a patch on the current line (and a backport when one is
made); the changelog names the advisory it closes. Because 0.x minor releases
may break API, upgrade within the line to receive fixes.

## Reporting a vulnerability

Report privately first. Do not open a public issue, pull request, discussion
or chat message that describes the vulnerability, and do not include a
weaponized proof in one. The private route is in the next section.

### What to include

- The affected crate(s) (`alacer-core`, `alacer-text`,
  `alacer-inspect`, …) and the version, commit or tag you tested.
- A reproduction: the smallest Rust snippet, `.alc` recording, input file or
  sequence of events that shows the problem, with the exact command.
- The platform (OS, backend, feature flags) if it matters.
- The impact you believe it has: what an attacker gains, and through which
  trust boundary (for example a malicious `.alc` file, a hostile document or
  font, a page talking to the inspector, a dependency).
- Any mitigation you know of, and whether you want credit in the advisory.

### What to expect

These are targets of the maintainers, not a contract:

- Acknowledgement within 3 business days.
- An initial assessment (severity, affected versions, a plan) within 10
  business days.
- A fix and a coordinated advisory: we aim to disclose within 90 days of the
  report. A hard problem may take longer; you get an update rather than
  silence, and we agree a date with you before publishing.
- Credit in the advisory under the name you choose, unless you prefer to stay
  anonymous. There is no bug bounty: Alacer is an unpaid open-source project
  and pays nothing for reports.

## GitHub Security Advisories

The private route is GitHub's Security Advisories on the Alacer repository:

<https://github.com/elcoosp/alacer/security/advisories/new>

That form creates a private advisory visible only to you and the maintainers,
and it is where the fix, the CVE request and the public advisory are
coordinated. If you cannot use it (no GitHub account, an air-gapped host),
open a public issue that says only that you need a private channel and how to
reach you — no details, no reproducer.

The advisory is published on GitHub (a GHSA id, a CVE when one is warranted)
and the fixed release's changelog links it. The repository setting that turns
the form on is the owner's (`ADR-0254` records the exact ask); if the link
404s, that is why, and the public-issue fallback above still works.

## Scope

All twelve crates in the workspace are in scope:

| Crate               | What                                                   |
| ------------------- | ------------------------------------------------------ |
| `alacer`            | the facade: app builder, window loop, examples         |
| `alacer-core`       | state, the pass pipeline, widget canon, input, testing seams |
| `alacer-macro`      | `rsx!` and `#[derive(Widget)]`                          |
| `alacer-layout`     | the persistent Taffy layout                             |
| `alacer-text`       | shaping, fonts, editing canon                          |
| `alacer-render`     | the render pipeline and backends                       |
| `alacer-a11y`       | the AccessKit sink and the action tier                 |
| `alacer-view`       | the view tree, keyed diff, journal                     |
| `alacer-widgets`    | the widget library                                    |
| `alacer-platform`   | winit, wgpu, dialogs, menus, tray, clipboard            |
| `alacer-testing`    | the headless harness, snapshots, record/replay         |
| `alacer-inspect`    | the Causality recorder, wire format and WebSocket server |

Also in scope: the inspector's local exposure. `alacer-inspect` binds a TCP
listener (the demo on `127.0.0.1:9217`, `bind("127.0.0.1:0", …)` for a free
port) and serves the embedded client at `/` and the WebSocket at `/ws`
(`docs/inspector-protocol.md` is normative). Treat it as a local devtools
surface with the trust of the machine it runs on. The listener address is the
caller's choice; binding it to a non-loopback interface exposes it to the
network, and that is the caller's decision, not a default.

Malicious input to parsers and decoders is in scope: `.alc` recordings, the
inspector's JSON frames, document and font bytes handed to the text stack,
and any dependency whose bug Alacer exposes.

## What is not a vulnerability

- **Documented refusals.** A named error or a panic documented under
  `# Panics` is the contract working: non-finite geometry is refused or
  clamped (`ADR-0173`), malformed wire frames are named refusals, an
  unsupported `.alc` schema is `UnsupportedSchema`, and a bound listener
  losing its descriptor is the inspector's documented fail-fast. A refusal is
  not a bug unless it crosses a trust boundary in a way the documentation
  does not admit (for example untrusted input causing memory unsafety,
  arbitrary code execution or an unbounded hang) — then report it.
- **The local-only inspector binding.** Binding to `127.0.0.1` is the
  intended exposure of a devtools server, not a vulnerability by itself. The
  WebSocket server has no Origin allowlist and no token yet; that hardening is
  milestone M200 and is tracked, not dismissed. A report showing a concrete
  attack (a hostile web page or local process escalating through the
  inspector) is welcome and in scope; "the port is open on localhost" alone
  is not.
- **Debug-only assertions.** `debug_assert!` and the thread-owner asserts
  (`ADR-0181`) are compiled out of release builds; a debug-build panic from
  them is not a vulnerability in a shipped binary. A check that is *missing*
  in release where it matters is a different question and worth a report.
- **Bugs in dependencies** that Alacer has no part in. Report them upstream;
  tell us too if Alacer's usage makes the impact worse, and `cargo-audit` /
  `cargo-deny advisories` (G19) will catch the advisory on our side.
- **The example apps and the docs site** as deployed services: there is no
  hosted service. A bug in an example that is also a framework bug is in
  scope as the framework bug.
- **Resource use by your own app.** A GUI app that the user drives into a
  large tree or a long recording is doing what it was asked; a crash or
  unbounded growth from *untrusted* input is in scope.

## Known hardening work

The roadmap tracks the remaining security rows: inspector Origin allowlist
and optional token (M200), the advisory/dependency automation (M166) and the
supply-chain set (`cargo-vet`, SBOM, provenance). Their absence is documented,
not hidden; a report that lands on one of them still gets an answer.
