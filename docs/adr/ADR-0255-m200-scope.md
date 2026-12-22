# ADR-0255: M200 scope — the inspector handshake grows an origin allowlist and an optional token

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M200
- **Companion suite:** `crates/alacer-testing/tests/m200_exit_criteria.rs`
- **Companion doc:** `docs/production/inspector-security.md` (the threat model)
- **Crates:** `alacer-inspect` (the server, the attach options, the wire's version)

## Context

The inspector's WebSocket server was bound to loopback and open to anyone
who could reach the port. That is two populations: same-user local
processes (unavoidable without a credential), and **any browser page the
user visits** — a browser attaches an `Origin` header to every WebSocket
handshake, so `ws://127.0.0.1:9217/ws` is reachable from any site: the
cross-site WebSocket hijacking shape. The stream itself is secret-free by
the payload rule, but a hostile page could still read the app's tree shape,
drain the rings, and send `clear` or a persistent `subscribe` gate.

The roadmap row asks for three things: an `Origin` allowlist that rejects
browser origins by default, an optional `ALACER_INSPECT_TOKEN`, and a
threat model. The handshake grows fields, so the protocol version moves.

## Decision

**Deny browser origins by default, allow the native shapes, and make the
token an opt-in second lock. Bump the protocol to 3.**

### The origin rule

`OriginAllowlist` (`crates/alacer-inspect/src/server.rs`) decides the
handshake:

- **No `Origin`** → allowed. The native/embedded client shape.
- **A non-browser origin** (`null`, `file://`, an app scheme such as
  `tauri://localhost`) → allowed. Only `http://` and `https://` are the
  browser shape the check guards.
- **An `http(s)://` origin** → allowed only when it is explicitly listed
  (`OriginAllowlist::allow`, exact match, case-insensitive) or when the
  wildcard was explicitly opted into (`allow_any`). The default allowlist
  is empty, so **every browser origin is refused by default**.

A refusal answers `HTTP/1.1 403 Forbidden` with the body naming the reason
(`origin not allowed`) — it never upgrades. The wildcard is an explicit
method, never a default (a wildcard origin check is no origin check).
`InspectorServer::origin_allowlist` and `InspectorOptions::allow_origin` /
`allow_any_origin` are the doors.

### The token flow

The token's source is `ALACER_INSPECT_TOKEN` read at bind, overridden by
`InspectorServer::token` / `InspectorOptions::token`. The client presents it
as the **`/ws?token=…` query parameter** (percent-encoded when needed; the
server decodes `%XX` and `+`). The choice is the query because it costs no
protocol message and no client state machine, and the token is stripped
from the request path before anything is stored, so it never reaches a log
line. `InspectorOptions`' `Debug` redacts it.

The handshake upgrades first, then the server closes with code `1008`
(policy violation) and the named reason `missing token` or `invalid token`
when the credential is absent or wrong. A correct token proceeds to
`hello`. The token never rides a wire event.

### The threat model summary

`docs/production/inspector-security.md` records what the server exposes
(read-only asks, the session controls, and the one destructive `clear`;
secret-free payloads), who can connect (same-user local processes, browsers
via loopback, anything that can route to a non-loopback bind), the
mitigations (loopback bind, origin deny-by-default, the optional token, the
bounded rings), and the residual risks (no token by default, the
client-controlled `Origin`, the bearer token in a URL, no transport
encryption, `clear`/`subscribe` as nuisances).

### The version bump

`PROTOCOL_VERSION` moves **2 → 3** (`crates/alacer-inspect/src/wire.rs`).
The message vocabulary is unchanged from version 2; the handshake's
security policy is the change. The embedded client's own
`const PROTOCOL_VERSION` moves with it, and `docs/inspector-protocol.md`
documents the new handshake fields and close reasons. Older clients that
ignore unknown fields keep working; a stale client sees the disagreement
in its log (the M276 rule).

## Consequences

- A browser page can no longer reach the stream unless its origin is
  explicitly allowed; local native clients are unaffected (no `Origin`).
- The default posture needs no configuration; a token is one environment
  variable away.
- The `m200` suite pins the decision in-process (the allowlist) and over a
  real socket (refused/allowlisted origin, missing/wrong/correct token, the
  token absent from the wire), following the `protocol.rs` pattern.
- **Not done here.** No TLS, no per-connection identity beyond the token,
  no rate limiting, no Host-header validation, and no token rotation: the
  threat model names each as residual. The token is a bearer secret in a
  URL; a header or subprotocol carriage would be a later protocol change.
