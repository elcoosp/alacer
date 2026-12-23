# ADR-0275: M236 scope — the MSI is source, the Authenticode signature is human

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M236
- **Companion source:** `wix/main.wxs`
- **Companion runbook:** `docs/production/windows-installer.md`
- **Companion suite:** `crates/alacer-testing/tests/m236_exit_criteria.rs`

## Context

Windows users install software through an MSI (or an appx/msix), not by
copying a binary. The project had no installer source, and the signing that
makes an installer trustworthy needs an Authenticode certificate - a
credential.

## Decision

- `wix/main.wxs` (WiX v3) is a complete product: per-user install scope (no
  elevation), a Start-menu shortcut, a stable `UpgradeCode` with a
  `<MajorUpgrade>` rule (a newer version replaces an older), and the
  version supplied by `$(var.Version)` from the manifest - never a literal.
- The MSI is built on a Windows host with `cargo wix` (or `wix build`), as
  the runbook documents.
- `signtool sign` / `verify` for the binary and the MSI are recorded as the
  `[H]` leg: without a certificate the MSI is unsigned and SmartScreen warns.
- Nothing is claimed to have run: the suite pins the source's structure and
  the runbook's commands, and the ADR labels the signed MSI as unverified.

## Consequences

- The installer is reproducible source; the signature stays an explicit ask.
- The upgrade path (same UpgradeCode) is designed now, before the first
  release, so a later 1.0.1 upgrades 1.0.0 instead of stacking beside it.
- The per-user choice is one attribute away from per-machine if an admin
  install is ever wanted.
