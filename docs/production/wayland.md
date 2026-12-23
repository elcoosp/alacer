# Wayland depth (M207, ADR-0279)

## CSD or SSD

Decision: **client-side decorations by default**. `WindowConfig` defaults to
`decorations = true`; on Wayland winit draws the header bar itself (CSD)
because the protocol has no server-side decoration, while on X11 the window
manager draws SSD. An app that wants its own chrome sets
`decorations(false)` and paints it (the titlebar styles of M223 are macOS
only; a Wayland header is ordinary widgets).

## xdg activation

The protocol's "this window is the one the user asked for" mechanism.
winit handles it for windows created in response to user input; an app that
opens a window out of band can request attention instead
(`request_user_attention`, exposed through the platform seam where it
applies). Nothing in the framework raises a window behind the user's back.

## Fractional scale

Wayland's `wp_fractional_scale_v1` reports fractional factors (1.25, 1.5).
winit surfaces them as the window's scale factor, and the M205 contract
consumes them: layout is logical, the present target physical, one
conversion at the platform boundary. M206's snapping rounds physical edges
consistently.

## Cursor shapes

The `CursorStyle` vocabulary maps one-to-one to winit's `CursorIcon`
(the M182 table keeps that switch exhaustive: a new cursor word must be
given its native icon). On Wayland the cursor is a surface the client
draws; winit owns that.

## Compositor matrix (manual, UNVERIFIED)

| Compositor | CSD | fractional scale | xdg activation | cursors |
| --- | --- | --- | --- | --- |
| GNOME (Mutter) | not run | not run | not run | not run |
| KDE (KWin) | not run | not run | not run | not run |
| sway (wlroots) | not run | not run | not run | not run |

No Linux desktop session exists in this workspace: every cell is a human
leg (`[H]`), recorded rather than assumed. The run: on each compositor,
`cargo run -p alacer --example gallery` and check the four rows above.
