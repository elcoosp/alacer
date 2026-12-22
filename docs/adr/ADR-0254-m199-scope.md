# ADR-0254: M199 scope — the security policy: private first, loopback is the exposure

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M199 — `SECURITY.md`: disclosure policy, GitHub private advisories, supported-versions table
- **Companion suite:** `crates/alacer-testing/tests/m199_exit_criteria.rs`
- **Companion files:** `SECURITY.md`, `.github/ISSUE_TEMPLATE/config.yml`, `.github/ISSUE_TEMPLATE/bug_report.md`

## Decision

The truth ledger recorded one gap for this row: `.github` held only
`workflows` and `actions` (plus `dependabot.yml`), and the repository had no
`SECURITY.md` at all. A project that ships parsers for untrusted bytes
(`.alc` recordings, inspector frames, documents and fonts), a network
listener, and a large `panic`-bearing surface owes a reporter three things:
a private route, an honest statement of which versions get fixes, and a
scope that says what is a vulnerability and what is a documented limit.

M199 ships the policy, in the house shape (a file plus the config that
points at it):

- **Private first.** The report goes through GitHub's private Security
  Advisories (`https://github.com/elcoosp/alacer/security/advisories/new`),
  never a public issue. The advisory form is where the fix, the CVE request
  and the published GHSA are coordinated. `SECURITY.md` states the fallback
  for a reporter who cannot use GitHub (a public issue with no details,
  only a private channel request) because a policy that assumes every
  reporter has the one tool is not a policy.
- **What a report carries** (`SECURITY.md`): the affected crate and
  version, a minimal reproduction, the platform, the impact and the trust
  boundary crossed, mitigations, and the credit preference. The trust
  boundary is the field that decides scope, so it is asked for explicitly.
- **Response expectations**, labelled as maintainer targets rather than a
  contract: acknowledge in 3 business days, an initial assessment in 10,
  and coordinated disclosure aimed at 90 days, with an update instead of
  silence when a hard case runs long. There is no bounty, and the policy
  says so rather than implying one.
- **Supported versions.** Alacer is pre-1.0, so the table supports the
  current minor line (`0.17.x`, the workspace version) and marks older
  lines best effort. The table is the contract a backport decision is
  checked against, and the m199 suite pins it to the workspace version so
  the two cannot drift.
- **Scope.** The twelve workspace crates, plus the inspector's local
  exposure. `alacer-inspect` binds a TCP listener (`127.0.0.1:9217` in the
  demo, `127.0.0.1:0` for a free port) and serves the client at `/` and the
  WebSocket at `/ws`; the protocol document is normative. It is a devtools
  surface with the trust of the machine, and the bind address is the
  caller's choice.
- **What is not a vulnerability** (each named in `SECURITY.md`):
  documented refusals (the named errors and the `# Panics` contracts of
  ADR-0173 / ADR-0179), the local-only inspector binding, debug-only
  asserts (ADR-0181), pure upstream dependency bugs, and a user driving
  their own app into a large workload. A refusal *crossing a trust
  boundary* in a way the docs do not admit (memory unsafety, code
  execution, an unbounded hang on untrusted input) is still a report; the
  policy draws that line explicitly.

**The GitHub configuration** is the template set:
`.github/ISSUE_TEMPLATE/config.yml` points the "Report a security
vulnerability (private)" contact link at the advisory URL and the "Security
policy" link at `SECURITY.md`, and `bug_report.md` opens with the prohibition
on public security issues and the private URL. No other template is added
here; the PR template and the rest are M311–M312.

**What is not configured, and cannot be from a commit.** GitHub's private
vulnerability reporting is a repository-owner setting, not a file:
the advisory URL (and the "Report a vulnerability" button) only works once
the owner enables it.

> **[H] Exact ask (repo owner):** in the repository's **Settings → Code
> security and analysis**, enable **Private vulnerability reporting** (and
> the **Dependabot alerts / security updates** that `dependabot.yml` feeds).
> Until that switch is on, the advisory form returns a 404 for a non-owner
> and no private report can be filed. This ADR records the ask; it does not
> claim the setting is on.

## Consequences

- A reporter has one private route, one place to read the scope, and one
  table that says whether their version is supported; the templates keep
  the report out of the public issue tracker.
- The scope table is the twelve crate names, and the m199 suite reads the
  workspace members from `Cargo.toml` and requires each in `SECURITY.md`: a
  new crate fails the suite until the policy names it.
- The supported-versions table is pinned to the workspace version by the
  same suite: a version bump without a policy review fails the test.
- **Not done here.** No `CODE_OF_CONDUCT.md` or `GOVERNANCE.md` (M311–M312);
  no PGP key (the advisory form is the channel); no bug bounty; no
  automated advisory-to-issue flow; no inspector Origin allowlist or token
  (M200) and no supply-chain set (`cargo-vet`, SBOM, provenance) beyond the
  existing `cargo-audit` / `cargo-deny advisories` job (G19).
- **UNVERIFIED (`[H]`):** the private-advisory URL and the repository
  settings it depends on were not exercised for this cut (a report would
  need a real advisory, which only the owner can open). The suite checks the
  policy files, the link, and the versions table, not GitHub's setting.
