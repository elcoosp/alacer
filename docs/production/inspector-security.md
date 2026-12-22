# Inspector security threat model

- **Scope:** the Causality inspector's WebSocket server
  (`alacer-inspect`), the embedded client, and the attach seam (M200,
  ADR-0255).
- **Transport:** plain WebSocket (RFC 6455) over TCP, loopback by default
  (`127.0.0.1:9217` in the demo, an OS-picked port for `:0`).
- **Trust boundary:** the developer's machine and their user account.

## What the server exposes

The server is a **read-mostly window onto the running app's recording**,
not a command channel into the app:

| Door | What it can do |
|---|---|
| `GET /` | Serve the embedded single-file HTML client (static). |
| `GET /ws` | The event stream and the control messages below. |

The controls (`docs/inspector-protocol.md`) are:

- **Reads** (no ring drains, no app mutation): `replay` (the rings' history),
  `stats` (ring occupancy/caps/evictions), `trace` (the Chrome Trace export
  of the frame journal), `provenance` (write and edge rings plus the latest
  pass ledger), `tree_dump`, `hit`, `region`, `path`, `descendants`,
  `siblings`, `find`.
- **Session controls:** `subscribe` (gate this session's fan-out by tier),
  `bye`.
- **One destructive control:** `clear` empties the recorder's rings. It
  destroys debugging history on the server, never app state.

What crosses the wire is deliberately **secret-free by construction**
(`docs/inspector-protocol.md`'s payload rule): labels, roles, bounds,
counts, shapes, lengths, refusals, and ids. Field *contents* (text values,
clipboard payloads, preedit text) never ride; they are named by length.

The one piece of state that outlives a session is the tier gate: the
server remembers the last `subscribe` ask and the next session starts
under it (M145). A client can therefore mute later sessions until the
process restarts; that is a nuisance, not a compromise.

## Who can connect

- **Any local process of the same user** (and, on a shared machine, any
  process that can reach the port). Loopback TCP has no caller identity.
- **Any browser page the user visits**, because a browser attaches an
  `Origin` header to WebSocket handshakes and `ws://127.0.0.1:…` is
  reachable from any site: the cross-site WebSocket hijacking shape.
- **Anything else that can route to the bound address** if the app binds
  beyond loopback (`InspectorOptions::addr("0.0.0.0:9217")`) or a proxy
  forwards the port. The default is loopback.

The inspector runs in the app's process and needs no elevated privilege:
whoever can connect reads what the app recorded.

## Mitigations

1. **Loopback bind by default.** The canon address is `127.0.0.1`; a
   non-loopback bind is an explicit caller choice, and the threat model
   widens with it.
2. **Origin allowlist (default deny for browsers).** An `http://` or
   `https://` `Origin` is refused with `403 Forbidden` unless explicitly
   allowlisted (`OriginAllowlist::allow`, `InspectorOptions::allow_origin`).
   The wildcard (`allow_any`) is an explicit opt-in, never a default. A
   request with no `Origin`, or a native origin (`null`, `file://`, an app
   scheme), is treated as a non-browser client and allowed.
3. **Optional token.** When `ALACER_INSPECT_TOKEN` is set (or the options
   field supplies one), the client must present it as `/ws?token=…`. The
   handshake upgrades and then closes with code `1008` and the named reason
   `missing token` or `invalid token`. The token is compared without an
   obvious timing short-circuit, is never logged, and never rides a wire
   event; the query is stripped from the path before anything is stored.
4. **Secret-free wire.** The payload rule keeps field contents off the
   stream, so even a hostile reader learns the app's *shape*, not its data.
5. **Bounded memory.** Every ring and the frame buffer is capped, so a
   hostile client cannot grow the process without bound.

The embedded client reads a token from its own page URL (`/?token=…`) and
appends it to the socket URL. Opened as a browser page without an
allowlisted origin, it is refused by rule 2; the native/embedded clients
that send no `Origin` connect by default.

## Residual risks

- **No token by default.** The default posture is loopback plus origin
  deny; a same-user process needs no credential. Set
  `ALACER_INSPECT_TOKEN` where that matters.
- **The `Origin` header is client-controlled.** It defends against
  browsers (which set it honestly), not against a local process that can
  omit or forge it. The token is the answer to that adversary.
- **The token is a bearer secret in a URL.** Shell history, `ps` output,
  browser history, and referrers can capture it; the environment variable
  is readable by same-user processes. Prefer a short-lived value, and do
  not bind beyond loopback with it.
- **No transport encryption.** Plaintext on loopback; a local sniffer with
  the user's privileges sees the stream (which carries no field contents).
- **`clear` is destructive** to the debugging history, and `subscribe`
  persists the gate: a connected client can degrade later sessions.
- **No per-connection identity or rate limit.** Connection count is
  bounded only by the OS and the accept loop's threads.
- **The HTML client is served unauthenticated.** It is static and carries
  no recording; the stream behind `/ws` is the guarded door.
- **A wildcard origin allowlist** reinstates the cross-site browser risk:
  it is for local tooling that genuinely needs it, never a production
  setting.
