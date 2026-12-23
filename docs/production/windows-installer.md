# Windows installer (M236, ADR-0275)

The installer is a WiX package around the release binary:
`wix/main.wxs` is the source (`cargo-wix` renders the component group from
the binary, or `wix build` compiles the file directly).

## What is automated

- The WiX source: a per-user install, a Start-menu shortcut, a major-upgrade
  rule (a newer version replaces an older), and a stable `UpgradeCode`.
- The MSI build (needs the WiX toolset on a Windows host):
  ```powershell
  cargo install cargo-wix
  cargo wix --nocapture --package alacer
  ```

## What is human `[H]`

Code signing needs an Authenticode certificate; nothing in the repository
can hold it.

```powershell
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 ^
  /a alacer-counter.exe
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 ^
  /a target/wix/alacer-counter-<version>-x86_64.msi
signtool verify /pa target/wix/alacer-counter-<version>-x86_64.msi
```

The MSI is unsigned until then: SmartScreen warns, and Windows shows the
publisher as unknown. The installer's own build and the sign/verify commands
are the row's deliverables; the signed MSI is the `[H]` leg.

## Notes

- Per-user install avoids an elevation prompt; switch `InstallScope` to
  `perMachine` if an admin install is wanted.
- The a11y adapter needs no registration on Windows (UI Automation), unlike
  macOS's permission.
