# Production status

Append-only handoff log for the ratchet (`docs/roadmap-production.toml`).
One line per landed row, in the format of `docs/roadmap-production.md` §4:

    M157 done <sha> corpus=208 adr=ADR-0162 note="..."

New lines go at the bottom; never rewrite an old line.

M157 done 384c22f corpus=208 adr=ADR-0162 note="claims register: 71 README claims mapped to evidence or a labelled reason, every README section covered, check_claims.py + unit suite in CI"
M158 done 384c22f corpus=208 adr=ADR-0163 note="ratchet: all 165 roadmap rows seeded, check_ratchet.py (G12) + tamper suite + CI job, STATUS.md seeded"
M161 done 7dcf034 corpus=208 adr=ADR-0166 note="proptest: mask algebra + keyed-diff LIS minimality; a real LIS reconstruction bug on repeated values found and fixed"
M159 done 266227a corpus=208 adr=ADR-0164 note="coverage baseline committed (workspace 87.83% lines, host recorded) + G13 CI job; no floor until M178"
M164 done 4c1c4f3 corpus=208 adr=ADR-0167 note="17 rsx! compile-fail UI cases with reviewed .stderr + trybuild harness (G17)"
M165 done 149f3e1 corpus=208 adr=ADR-0168 note="budgets.json: 8 rows measured on Apple M4 (cold build 113s, incremental 21.6s, binary 10.29MB, idle RSS 40.5MB, startup 37ms) or labelled; check_budgets.py + 21 tamper tests"
M178 done c587874 corpus=208 adr=ADR-0174 note="per-crate coverage floors (line metric) from the M159 baseline with 2-point headroom; check_coverage_floor.py --update refuses to lower; G13 blocking CI"
M160 done 06318e6 corpus=208 adr=ADR-0165 note="cargo-fuzz rsx_reconcile target, 37 blessed seeds, patch==rebuild oracle; 60s smoke run completed without a crash"
M249 done 63eca64 corpus=208 adr=ADR-0175 note="per-OS snapshot tolerance (Linux 2%, foreign 10%, env override) + 512KiB blessed-PNG cap; m1_31_input_storm (13.82%) recorded as an M217 residual"
M167 done 7541f21 corpus=208 adr=ADR-0172 note="panic policy: clippy unwrap/expect/panic denied in lib code with reasoned seam expects; 4 panics removed, budget 90->86 (85 after the poison-lock resolution); G18 checker + 14 tamper tests"
M169 done 5421c19 corpus=208 adr=ADR-0173 note="non-finite geometry guards at every public door (refuse or clamp, table in ADR-0173); 11 proptest properties; fixed infinite-viewport tree corruption and non-finite damage"
M173 done 7a72666 corpus=208 adr=ADR-0177 note="inspector wire fuzz target: 35 seeds, 546k runs in 60s without a crash; invalid UTF-8 is now a named refusal instead of lossy munging"
M172 done 8c8453e corpus=208 adr=ADR-0176 note="edit-canon fuzz target vs an independent String+UTF-16 model; 53k executions in 60s (rss limit raised for ASan), no widget bug survived the oracle"
M177 done 4a6d42f corpus=208 adr=ADR-0178 note="mutation sampling on mask/flux/view-diff: 125 mutants, 24 survivors killed by new tests, 4 documented equivalents, 1 timeout excluded; weekly lane configured"
M168 done aac4beb corpus=208 adr=ADR-0179 note="one documented error taxonomy: 53 qualified species across 14 enums + LayoutError, thiserror Display everywhere, core mirrors platform refusals without depending on it; docs/production/errors.md"
M179 done f1f774a corpus=208 adr=ADR-0180 note="versioned .alc: schema-first parsing, named UnsupportedSchema/NonFiniteFloat refusals, replay fuzz target (710k runs, no crash), bug-report-as-test workflow; fixed committed conflict markers in fuzz/Cargo.toml"
M180 done c029366 corpus=208 adr=ADR-0181 note="main-thread contract documented; debug-only ThreadOwner asserts on 10 arena + 15 pipeline doors, zero-cost in release; inspector-thread -> frame-drain boundary pinned (64 ordered frames)"
M181 done d63537f corpus=208 adr=ADR-0186 note="public API surface: per-crate counts from cargo public-api, keep/change/seal classification feeding M182/M185/M188/M190/M200"
M174 done 3c164e1 corpus=208 adr=ADR-0184 note="rsx_reconcile hardened: nested random keyed trees with duplicate keys as named refusals, patch==rebuild oracle at every level; 19k fuzz runs, no divergence"
M175 done fa7508d corpus=208 adr=ADR-0185 note="10M-frame soak (341.8s, peak RSS 54MiB) + four eviction proofs; two real leaks fixed (arena tombstones, unbounded glyph coverage cache)"
M170 done 6ab8f11 corpus=208 adr=ADR-0182 note="incremental-layout oracle (epsilon 0.01px) vs full rebuild; 5 real layout bugs found and fixed (flex context, clamp convergence, candidate reuse, root walk, hidden subtrees); 102k fuzz runs"
M171 done 1889237 corpus=208 adr=ADR-0183 note="journal equivalence on the software present path (exact bytes) + wgpu_headless damage-coverage leg (UNVERIFIED: no adapter on this host); found and fixed the Q8 pixel-identity violation in scissored partial present"
M176 done 77018cb corpus=208 adr=ADR-0187 note="seeded event monkey (32 seeds x 500 events): pointer/key/IME/a11y/settings storms with mask-conservation, focus, a11y and arena invariants after every event; no violation"
M182 done 6a57fb2 corpus=208 adr=ADR-0188 note="176-type decision table: 36 growable enums non_exhaustive, 14 framework-record structs sealed, PaintSink sealed with trybuild UI proof; exhaustive tables kept with reasons"
M239 done fb0f6a8 corpus=208 adr=ADR-0189 note="unicode-bidi seam: logical UTF-16 <-> visual mapping (bijection proptested), RTL-aware caret/selection/hit-test in TextInput, mixed-paragraph snapshot; stale parley premise corrected in ADR"
M262 done 78c75ea corpus=208 adr=ADR-0190 note="per-phase tracing spans (frame, input drain, ten pass kinds, a11y emit) and a Chrome-trace export wired to a trace inspector command; frame_trace example"
M185 done 754938b corpus=208 adr=ADR-0191 note="WindowConfig builder (title/size/min-max/resizable/decorations/transparent/always-on-top/icon/position) + AppBuilder with widget/view doors and a headless probe; run_window is a deprecated shim"
M187 done fab5f48 corpus=208 adr=ADR-0192 note="typed theme tokens (palette, spacing scale, radius, typography) + comfortable/compact density; ad-hoc constants deprecated as token aliases; default paint byte-identical"
M188 done 12c3994 corpus=208 adr=ADR-0193 note="Widget extension contract frozen: 53-method table (3 required, 50 defaulted), derive attribute surface pinned with an unknown-attribute compile-fail case; docs/production/custom-widgets.md"
M240 done f62e678 corpus=208 adr=ADR-0194 note="Direction::Rtl mapped to taffy; logical start/end padding/margin/border; scroll origins and bring-into-view mirrored; LTR unchanged; RTL snapshot blessed"
M241 done a3b07c6 corpus=208 adr=ADR-0195 note="fontique system fallback per script + explicit app fallback list (precedence documented); multi-script snapshot; every script covered on macOS, other OSes labelled unverified"
