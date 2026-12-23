# macOS app bundle, signing and notarization (M224, ADR-0272)

A macOS app is a directory, not a binary: `Contents/MacOS/<executable>`,
`Contents/Info.plist` (identity, version, the accessibility usage
description) and `Contents/Resources`. `scripts/bundle_macos.sh` builds the
counter example into `target/macos/<name>.app`.

## What is automated

```sh
scripts/bundle_macos.sh            # the bundle (release build + layout)
open "target/macos/Alacer Counter.app"
```

The `Info.plist` template is `scripts/macos/Info.plist`: bundle name and
id, executable, version (the workspace version), the 11.0 minimum, high-DPI
support and `NSAccessibilityUsageDescription` - the sentence the OS shows
when the app asks to drive assistive technology.

## What is human `[H]`

Signing and notarization need an Apple Developer ID certificate and an
Apple account; nothing in the repository can hold them.

1. **Sign** (hardened runtime, the entitlements are none):
   ```sh
   codesign --force --options runtime --timestamp \
     --sign "Developer ID Application: <you> (<TEAMID>)" "Alacer Counter.app"
   codesign --verify --deep --strict --verbose=2 "Alacer Counter.app"
   ```
2. **Package** for the notary:
   ```sh
   ditto -c -k --keepParent "Alacer Counter.app" AlacerCounter.zip
   ```
3. **Notarize** (the credentials live in a keychain profile, never here):
   ```sh
   xcrun notarytool submit AlacerCounter.zip --keychain-profile alacer --wait
   xcrun stapler staple "Alacer Counter.app"
   spctl --assess --type execute --verbose "Alacer Counter.app"
   ```
4. **Distribute** the stapled `.app` (or a `.dmg` made with
   `hdiutil create`).

The exit gate for this row is the bundle script plus this runbook; the
signed example is the human leg and is marked `blocked` until a certificate
signs it.

## Gatekeeper notes

- An unsigned bundle opens only via right-click → Open (or after
  `xattr -dr com.apple.quarantine`), never with a double click on another
  machine.
- The notarization service checks the hardened runtime: a bundle without
  `--options runtime` is notarized and still refused.
- The a11y permission (System Settings → Privacy & Security →
  Accessibility) is granted per signed identity: re-signing changes it and
  the user must re-approve.

## Recorded run (2026-12-23, Apple M4, macOS 26)

```
$ scripts/bundle_macos.sh "$TMPDIR/Alacer Counter.app"
bundled .../Alacer Counter.app (version 0.17.0)
$ ls .../Alacer\ Counter.app/Contents/MacOS
alacer-counter
```

The bundle builds and lays out correctly; it is unsigned (the `[H]` leg).
