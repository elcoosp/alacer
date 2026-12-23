# ADR-0272: M224 scope — the bundle is machine work, the signature is human

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M224
- **Companion script:** `scripts/bundle_macos.sh` + `scripts/macos/Info.plist`
- **Companion runbook:** `docs/production/macos-bundle.md`
- **Companion suite:** `crates/alacer-testing/tests/m224_exit_criteria.rs`

## Context

A macOS app is a directory the OS reads: the executable under
`Contents/MacOS`, an `Info.plist` carrying the identity, the version and
the accessibility usage description, the resources beside them. Nothing in
the repository built one, and the signing/notarization half needs an Apple
Developer ID certificate - a credential, not code.

## Decision

- `scripts/bundle_macos.sh` builds the counter example in release and lays
  out the `.app` from the versioned workspace (the version is read, never
  hard-coded), filling `scripts/macos/Info.plist` (name, id, executable,
  version, 11.0 minimum, high-DPI, `NSAccessibilityUsageDescription`).
- The signing, notarization and stapling commands are a runbook
  (`docs/production/macos-bundle.md`) with the real invocations
  (`codesign --options runtime`, `notarytool`, `stapler`, `spctl`), the
  Gatekeeper notes, and the a11y-permission consequence of re-signing.
- The human leg is marked `blocked` in the ratchet: no certificate exists
  here, and the row's signed example cannot be produced without one.

## Consequences

- The bundle layout is tested; the signature is an explicit ask, never
  claimed.
- The `[H]` leg is one command sequence away for anyone with the certificate.
- The a11y usage description ships with the bundle, so the VoiceOver
  permission prompt has the sentence it shows.
