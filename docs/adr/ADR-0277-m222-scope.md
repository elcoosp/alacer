# ADR-0277: M222 scope — the clipboard carries images, one pixel vocabulary

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M222
- **Companion suite:** `crates/alacer-testing/tests/m222_exit_criteria.rs`

## Context

The clipboard seam spoke text only: a copied screenshot or a chart could not
be pasted into an Alacer app, and an app could not put one on the clipboard.
Every OS has its own image pasteboard type (`NSPasteboard` TIFF/PNG on macOS,
`DIBV5` on Windows, `image/png` on X11/Wayland), and arboard already maps
them all.

## Decision

- One seam vocabulary: `ClipboardImage { width, height, rgba }` (RGBA8,
  row-major) with a validating constructor (`new` refuses a buffer that is
  not exactly `width * height * 4` - a truncated paste is never silently
  accepted).
- `ClipboardSeam::read_image`/`write_image` are provided doors (default
  `None`/`false`: an engine without an image door is honest).
- The `arboard` adapter maps them to the OS type through
  `arboard::ImageData` on every platform - this code is compiled and linted
  on this host, unlike the Linux-only primary selection of M208.
- The memory engine stores an image beside the text slots, so tests drive
  both formats without an OS.

## Consequences

- A widget can advertise an image paste only where the engine answers.
- The pasteboard conversion stays arboard's; the seam only names pixels.
- A future rich-text or file-list format grows the same way (a validated
  type and a provided door).
