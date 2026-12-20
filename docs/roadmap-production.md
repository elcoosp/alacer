# Alacer — Production-Readiness Roadmap (M157–M321)

|                 |                                                                                                                                |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| **Version**     | 1.0.0 (this roadmap)                                                                                                           |
| **Status**      | ratified plan; extends `docs/architecture.md` §18 (M0–M156 complete)                                                           |
| **Base commit** | `489aafb` (0.17.0 + README)                                                                                                    |
| **Target**      | `alacer 1.0.0` on crates.io — stable API, three-OS parity, live-AT verified, internationalized, published, secured, documented |
| **Scale**       | 165 milestones, 14 release trains, ~483 agent-days pre-1.0 (1 agent-day = one 10-hour agent session)                           |
| **Companion**   | `docs/roadmap-production.toml` (machine-readable ratchet), `docs/production/CLAIMS.md` (claims ledger)                         |

---

## 0. Agent operating contract (read before every session)

These rules exist because the failure mode of a milestone agent on this repo is **looping on knob-sized commits and re-auditing the whole tree** instead of landing roadmap-scale vertical slices. They are binding.

1. **One session = one contiguous block of roadmap rows.** Pick the next `pending` block from the ratchet (suggested packs are listed per release). Do not cherry-pick scattered rows. Do not re-plan the roadmap.
2. **Bounded recon: ≤ 30 minutes.** Read only the crates/files named in the row plus their direct seams. The truth ledger (§2) already did the audit; do not redo it. If a row's premise is stale, record a one-line correction in the ratchet and proceed — do not open a re-diagnosis spiral.
3. **Every milestone is a vertical slice.** It lands: implementation in its assigned crate(s) + an exit-criteria test suite `crates/alacer-testing/tests/m{N}_exit_criteria.rs` + a scope ADR (next free number in `docs/adr/`, starting `ADR-0162`) + an example `crates/alacer/examples/{name}.rs` where the row names one + bench cases joined to the corpus by the coordinated rule where the row names them + docs. A milestone that is only a bench, only a refactor, only a "capacity sizing", or only an ADR is **not a milestone** — fold it into its parent row.
4. **Assigned-crate placement is fixed by the row.** Do not build a simulated lookalike of a platform/text/render seam inside `alacer-core` or `alacer-testing`. Wire the real adopted crate (`muda`, `rfd`, `any_spawner`, `usvg`, `winit`, `parley`, …) in the crate the row names. A2: adopt proven cores; own only the composition.
5. **Ratchet in the same commit.** Update `docs/roadmap-production.toml` (`status`, `evidence`, `corpus_pin`) and append one line to `docs/production/STATUS.md` in the same commit that lands the slice. No PR-body scoreboards.
6. **Corpus coordinated rule.** Any new criterion case ships its baseline in `benchmarks/baselines/baselines.json` and its regression gate in `benchmarks/contracts.json` in the same commit; the suite pins re-agree at the new total. Never add an uncontracted bench.
7. **Conventional commits, git-cliff changelog.** `feat(scope): …`, `test(scope): …`, `fix(scope): …`. The release workflow regenerates `CHANGELOG.md`.
8. **Forbiddances.** Do not (a) add knob/flag milestones, (b) defer implementation to a "future ADR", (c) delete or weaken CI infrastructure to go green, (d) fork an adopted core (A5 — upstream first; the only sanctioned fork path is reactive_graph per ADR-6), (e) claim a measurement you did not run — label it `UNMEASURED`/`UNVERIFIED` in the claims ledger instead, (f) ship a platform you cannot make accessible (§15).
9. **Evidence labels.** `[H]` = needs a human action (live AT, signing, review). `[HW]` = needs declared hardware (GPU rig, Apple Silicon, Windows host). For these, land the headless-drivable proxy + the recorded-evidence file (§7), and mark the human/hardware leg `blocked` in the ratchet with the exact ask. Never fake the leg.
10. **Definition of done (global).** `cargo fmt --all --check` · `cargo clippy --workspace --all-targets --all-features -- -D warnings` · `cargo test --workspace --all-features` · `cargo test --workspace --doc` · `python3 scripts/check_dag.py` · `python3 scripts/check_perf_contracts.py` · `python3 scripts/check_ratchet.py` · new `m{N}` suite green · corpus re-agreed · ADR merged · ratchet updated. All green before the row flips to `done`.

---

## 1. Definition of production-ready (the 1.0 exit)

`alacer 1.0.0` ships only when **all** of these hold, each with evidence in `docs/production/CLAIMS.md`:

- **Published & installable.** All 12 crates on crates.io in DAG order; `cargo add alacer` + counter builds in a clean project; docs.rs green for every crate with `--all-features`.
- **API frozen & enforced.** Public-API snapshot committed as the 1.0 baseline; `cargo-semver-checks` blocking; deprecation policy live; MSRV 1.99 job green.
- **Three-OS parity, real hardware.** Linux (Vulkan + llvmpipe), macOS (Metal, Apple Silicon), Windows (DX12) each run the full headless suite plus a declared perf rig; W1–W5 and the §13.5 budgets measured or honestly labeled per host.
- **Live assistive technology.** VoiceOver, NVDA, and Orca walkthrough matrices recorded green; findings regression-gated headlessly (the `at_action_loop` pattern); WCAG 2.2 AA widget mapping + accessibility statement published.
- **Internationalized.** Bidi/RTL, font fallback (CJK/emoji/symbols), custom fonts, complex scripts, IME on all three OSes, locale-aware numerics; per-OS snapshot tolerances.
- **Platform services.** Native menus, file dialogs, tray, clipboard text+image, DPI/fractional scaling, multi-window, device-loss recovery, window lifecycle.
- **Robust.** cargo-fuzz targets (reconcile, layout, journal, edit canon, wire, replay) + proptest + coverage ratchet + mutation sampling + soak/leak + event monkey, all CI-gated; lib-path panic budget ratcheted; typed error taxonomy.
- **Secured & supply-chain.** Inspector WS Origin allowlist + optional token; `cargo-audit` + `cargo-vet` + `cargo-deny` green; SBOM + build provenance on releases; `SECURITY.md` disclosure path.
- **Complete DX.** Production widget gaps closed per §15; async bridge; animation; virtualization; context menus; SVG; templates; hot-reload workflow; inspector v2.
- **Documented.** mdBook + tutorials + per-widget docs + cookbook + migration guides + demo assets + two real example apps.
- **Governed.** `SECURITY.md`, `CODE_OF_CONDUCT.md`, `GOVERNANCE.md`, issue/PR templates, triage SLA, dependency automation, release runbook.
- **Thesis still true.** The §18 portfolio kill criterion re-evaluated on real rigs and passed (or a pre-registered pivot taken).

---

## 2. Truth ledger (current state at `489aafb`)

**Exists and is strong** (do not rebuild): 12-crate DAG, ~172k LOC, 1,810 `#[test]`s, 83 benches / 208-case gated corpus; one-currency mask pipeline; persistent-Taffy incremental layout (W1 14.82×); frame-batched input (40.36×); incremental AccessKit sink + action tier (M156) + headless AT-loop suite; deep editing canon (UTF-16 selection, UAX #29 words, clipboard, undo/redo, IME preedit, secure entry); six OS-setting facts; Causality inspector (bounded rings, named refusals, secret-free, replay/stats/subscribe/hit/find); `rsx!` + keyed LIS diff + `#[derive(Widget)]`; headless harness = real pipeline + software raster, `.alc` record/replay, blessed snapshots; wgpu + softbuffer backends + `wgpu_headless` + equivalence fuzz; CI hot-patch binary simulation; `check_publish.py` packaging pre-flight; `check_dag.py`, `check_perf_contracts.py`, `perf_dashboard.py`; git-cliff release workflow with 3-OS example binaries.

**Absent or unverified** (this roadmap's work):

| Gap                                                                | Evidence                                                                                  | Milestones                       |
| ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------- | -------------------------------- |
| No crates.io publish; no docs.rs metadata                          | `release.yml` has no publish job; no `[package.metadata.docs.rs]`                         | M193–M196                        |
| No DPI/scale-factor handling                                       | `scale_factor`/`ScaleFactor`/`Dpi` = 0 hits in `alacer-platform/src`                      | M205–M206, M234                  |
| Single window only                                                 | facade exposes only `pipeline_default/mount_view/run_window`; no multi-window             | M213–M215                        |
| No native menus/dialogs/tray/file-watch                            | `muda`/`rfd`/`tray-icon`/`notify` absent from lockfile (planned in §12/§20)               | M220–M222, M231–M233             |
| No exposed async bridge                                            | `any_spawner` present only transitively via `reactive_graph`; no public spawn API         | M272                             |
| No bidi/RTL                                                        | `unicode-bidi` absent from lockfile; `bidi`/`rtl` = 0 hits in `alacer-text`               | M239–M240                        |
| No font fallback/custom-font API, no SVG                           | `fontique` named but no fallback-chain API; `usvg`/`resvg` absent; `image.rs` raster-only | M241–M243, M267                  |
| No l10n/ICU formatting                                             | `icu_plurals`/`icu_decimal`/`icu_datetime`/`fluent` absent                                | M245–M246                        |
| No cargo-fuzz/proptest/trybuild/coverage/semver-checks/vet/mutants | none present; "fuzz" today = deterministic in-test scene fuzz                             | M159–M164, M170–M178, M198       |
| Lib-path panics unbounded                                          | ~1,094 `unwrap`/`expect`/`panic!` across crate `src` (incl. inline tests)                 | M167                             |
| Inspector WS unauthenticated                                       | `server.rs` binds 127.0.0.1 but no Origin check / token                                   | M200                             |
| No W4/startup/build/binary/RSS budgets                             | `contracts.json` has no `w4`/startup/size/build budgets; §13.5 targets unmeasured         | M165, M252, M256–M258            |
| GPU/real-hardware perf unmeasured                                  | recorded rig = 2-core Xeon, no GPU; W3 lost on software raster                            | M211–M212, M225, M237–M238, M260 |
| No live-AT verification                                            | ADR-0161 marks live screen-reader sessions `UNVERIFIED`                                   | M219, M230, M282–M283            |
| No virtualization/context-menu/combobox/SplitPane/SVG              | `list.rs` no virtualization; `menu.rs` no context/right-click; no combobox/splitpane      | M264–M268                        |
| No SECURITY/CoC/Governance/templates/dep-automation                | `.github` has only `workflows`+`actions`                                                  | M199, M311–M312, M166            |
| No book/tutorials/cookbook/demo assets                             | `docs/` = spec + ADRs + examples catalog + protocol + migration only                      | M290–M301                        |
| No per-OS snapshot tolerances                                      | harness has no threshold/oxipng config                                                    | M249                             |

---

## 3. Global gates (always-on CI contracts)

Existing (keep green): **G0** fmt · **G1** clippy pedantic `-D warnings` · **G2** headless tests + doctests · **G3** docs `-D warnings` · **G4** crate-DAG · **G5** hot-patch binary simulation · **G6** backend feature matrix · **G7** cargo-deny licenses/bans · **G8** benches compile + perf contracts + dashboard · **G9** screenshot gate · **G10** Windows smoke · **G11** macOS smoke.

Added by this roadmap (each becomes blocking when its milestone lands):

| Gate                       | Contract                                                                       | Lands               |
| -------------------------- | ------------------------------------------------------------------------------ | ------------------- |
| **G12** ratchet            | `check_ratchet.py`: schema, dep DAG, contiguous-block, status/evidence present | M158                |
| **G13** coverage           | per-crate line-coverage floor, ratchet-up only                                 | M159/M178           |
| **G14** fuzz-smoke         | each cargo-fuzz target runs 60s, no crash                                      | M160                |
| **G15** semver             | `cargo-semver-checks` vs last tag (advisory → blocking at M190)                | M162/M190           |
| **G16** MSRV               | `cargo check --workspace --all-features` on 1.99                               | M163                |
| **G17** macro-UI           | trybuild compile-fail diagnostics suite                                        | M164                |
| **G18** panic budget       | per-crate lib-path unwrap/expect/panic counts ratchet down                     | M167                |
| **G19** advisories         | `cargo-audit` + cargo-deny advisories                                          | M166                |
| **G20** feature powerset   | `cargo hack --feature-powerset` on facade/platform/core                        | M184                |
| **G21** supply chain       | `cargo-vet` + SBOM + provenance on release                                     | M197–M198           |
| **G22** real-GPU lane      | equivalence fuzz + W3 on declared GPU rig                                      | M211/M238           |
| **G23** budgets            | §13.5 build/binary/RSS/startup + W4 enforced or labeled                        | M165/M252/M256–M258 |
| **G24** live-AT regression | headless AT-loop suites derived from live findings                             | M283                |
| **G25** a11y contrast      | WCAG contrast + target-size checks on theme/widgets                            | M280/M284           |

---

## 4. Machine-readable ratchet

`docs/roadmap-production.toml` is the single source of session state. Schema:

```toml
schema = 1
base_commit = "489aafb"
corpus_pin = 208          # re-agreed total; updated by the coordinated rule

[[milestone]]
id = "M157"
release = "R0"
title = "Production gap ledger & claims register"
crates = ["scripts", "docs"]
deps = []
agent_days = 2
kind = "agent"            # agent | human | hardware | mixed
status = "pending"        # pending | in_progress | done | blocked
evidence = []             # test paths / commit shas / ledger rows proving exit
corpus_added = 0
adr = ""                  # filled when the scope ADR lands
block = ""                # if blocked: the exact human/hardware ask
```

`scripts/check_ratchet.py` (G12) validates: unique ids, deps exist and are `done` before a row is `in_progress`, every `done` row has non-empty `evidence`, `corpus_pin` equals the baselines total, and the next `pending` block is contiguous. `docs/production/STATUS.md` is an append-only handoff log: `M157 done <sha> corpus=208 adr=ADR-0162 note="…"`.

---

## 5. Release trains

Legend: **AD** = agent-days. **Dep** = prerequisite milestone ids. `[H]` human leg, `[HW]` hardware leg (§7). Gate column is the machine-verifiable exit beyond the global DoD.

### R0 — Truth, ratchet & instrumentation (`0.18.0`) · ~20 AD

**Goal:** make every claim measurable and every session resumable before cutting anything. **Entry:** main green at base. **Exit:** ratchet live; coverage/fuzz/semver/MSRV/trybuild scaffolds merged; claims ledger covers the README; §13.5 budgets measured or labeled. **Sessions:** [M157–M160] [M161–M163] [M164–M166].

| ID   | Slice & deliverables                                                                                                                                                                                             | Exit gate                                                | Crates        | Dep  | AD  |
| ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- | ------------- | ---- | --- |
| M157 | Claims register: `docs/production/CLAIMS.md` mapping every README/architecture claim → evidence or `UNMEASURED`/`UNVERIFIED`; `scripts/check_claims.py` validates schema + link existence; seed from §2          | `check_claims.py` green; ledger covers all README claims | scripts/docs  | —    | 2   |
| M158 | Ratchet: `docs/roadmap-production.toml` (all 165 rows) + `scripts/check_ratchet.py` + CI job (G12) + `STATUS.md` seed                                                                                            | G12 green; tamper test (bad dep/status) fails CI         | scripts/docs  | M157 | 2   |
| M159 | Coverage: `cargo-llvm-cov` CI job (headless/software), `coverage.json` artifact + per-crate baseline report committed                                                                                            | job green; baseline recorded (no floor yet)              | CI/testing    | M158 | 2   |
| M160 | cargo-fuzz scaffold: `fuzz/` crate, target `rsx_reconcile` seeded from blessed scenarios; CI fuzz-smoke 60s (G14)                                                                                                | 60s run no crash; G14 green                              | fuzz/view     | M158 | 3   |
| M161 | proptest dev-dep; properties: mask algebra (union/intersect/idempotence/conservation) + LIS-diff minimality                                                                                                      | proptest suites green                                    | core/view     | M158 | 2   |
| M162 | `cargo-semver-checks` CI job vs last tag (advisory), baseline report artifact (G15)                                                                                                                              | job runs; report committed                               | CI            | M158 | 1   |
| M163 | MSRV job on 1.99 (`cargo check --workspace --all-features`) + `docs/production/msrv.md` policy (G16)                                                                                                             | G16 green                                                | CI            | —    | 1   |
| M164 | trybuild scaffold: `alacer-macro/tests/ui` compile-fail cases for rsx! error classes (G17)                                                                                                                       | UI suite green                                           | macro         | —    | 2   |
| M165 | Budget truth: measure cold build, incremental rebuild, stripped binary, idle RSS, startup-to-first-frame on the declared rig → `benchmarks/budgets.json` + `scripts/check_budgets.py`; unmeasurable rows labeled | ledger rows exist with evidence or label                 | scripts/bench | M157 | 3   |
| M166 | `cargo-audit` + cargo-deny advisories CI (G19); renovate/dependabot weekly grouped config                                                                                                                        | G19 green; config merged                                 | CI            | —    | 2   |

### R1 — Correctness & robustness (`0.19.0`) · ~42 AD

**Goal:** the engine survives adversarial input, time, and scale without panics, leaks, or corruption. **Exit:** six fuzz targets + proptest + soak + monkey + mutation lane green; panic budget ratcheted; typed errors. **Sessions:** [M167–M169] [M170–M172] [M173–M175] [M176–M178] [M179–M180].

| ID   | Slice & deliverables                                                                                                                                                                                                              | Exit gate                        | Crates                | Dep  | AD  |
| ---- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- | --------------------- | ---- | --- |
| M167 | Panic-freedom audit: classify all lib-src unwrap/expect/panic; clippy `unwrap_used`/`expect_used`/`panic` deny in lib code with reasoned `#[expect]` at documented seams; `scripts/check_panic_budget.py` per-crate ratchet (G18) | G18 green; budget file committed | all                   | M158 | 5   |
| M168 | Error taxonomy: adopt `thiserror` (already in graph); unify `PlatformError` + seam refusals into a documented hierarchy; every public fallible API typed; `docs/production/errors.md`                                             | m168 suite; doc merged           | core/platform         | M167 | 3   |
| M169 | Geometry guards: non-finite/negative guards at every public geometry door (geom/scroll/value/layout); proptest that NaN/inf never corrupts the tree                                                                               | proptest + m169 green            | core/layout           | M161 | 3   |
| M170 | Fuzz target `incremental_layout`: dirty-propagation vs full-rebuild oracle                                                                                                                                                        | 60s no crash; G14                | fuzz/layout           | M160 | 3   |
| M171 | Fuzz target `journal_equivalence`: partial vs full render oracle on both backends incl `wgpu_headless`                                                                                                                            | 60s no crash; G14                | fuzz/render           | M160 | 3   |
| M172 | Fuzz target `edit_canon`: random edit/selection/word/clipboard/undo sequences vs reference model                                                                                                                                  | 60s no crash; G14                | fuzz/widgets          | M160 | 4   |
| M173 | Fuzz target `inspect_wire`: malformed WS frames, bounds, serde limits; never panic                                                                                                                                                | 60s no crash; G14                | fuzz/inspect          | M160 | 2   |
| M174 | Fuzz target `rsx_reconcile` hardened: random keyed trees, patch-result == rebuild oracle                                                                                                                                          | 60s no crash; G14                | fuzz/view             | M160 | 3   |
| M175 | Soak & leak: time-compressed 10M-frame headless soak; RSS/arena/cache growth assertions; eviction proof for every cache (text, atlas, rings, history)                                                                             | soak + eviction tests green      | testing/core          | M167 | 4   |
| M176 | Event monkey: random pointer/key/IME/a11y/settings storms with invariant checks (mask conservation, focus validity, a11y consistency); corpus seeded                                                                              | monkey suite green               | testing               | M169 | 4   |
| M177 | Mutation sampling: `cargo-mutants` on core mask/flux + view diff (weekly lane); survivors triaged into tests                                                                                                                      | lane green; triage log           | CI/core/view          | M159 | 3   |
| M178 | Coverage ratchet: per-crate floors from M159 baseline, ratchet-up only (G13 blocking)                                                                                                                                             | G13 blocking green               | CI/scripts            | M159 | 2   |
| M179 | Record/replay hardening: `.alc` format versioning + cross-version refusal + replay-parser fuzz target; bug-report-as-test workflow doc                                                                                            | m179 + fuzz target green         | testing               | M160 | 3   |
| M180 | Threading audit: document main-thread contract; debug asserts arena/paint main-thread-only; inspector-thread ↔ frame-drain boundary tested                                                                                        | m180 + doc                       | core/platform/inspect | M167 | 3   |

### R2 — API freeze candidate (`0.20.0`) · ~35 AD

**Goal:** a reviewed, sealed, documented public surface that can be frozen at 1.0. **Exit:** public-API snapshot + semver blocking + feature powerset green; window/platform/theme/widget/rsx surfaces frozen. **Sessions:** [M181–M184] [M185–M188] [M189–M192].

| ID   | Slice & deliverables                                                                                                                                                                  | Exit gate                        | Crates             | Dep       | AD  |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- | ------------------ | --------- | --- |
| M181 | Public-surface audit: `cargo-public-api` diff for all 12 crates → `docs/production/api-surface.md`; classify keep/change/seal                                                         | report + scope ADR               | all                | M162      | 3   |
| M182 | `#[non_exhaustive]` on growable public enums/structs; seal extension traits                                                                                                           | semver-checks + compile tests    | core/platform      | M181      | 3   |
| M183 | Prelude curation: minimal stable `alacer::prelude`; re-export audit (no accidental adopted-core leaks)                                                                                | public-api diff + doc            | alacer             | M181      | 2   |
| M184 | Feature unification: `cargo hack --feature-powerset` on facade/platform/core (G20); hot-reload off ⇒ no subsecond in tree                                                             | G20 green                        | CI/platform        | M181      | 3   |
| M185 | Window/app config API: `WindowConfig` builder (title/size/min-max/resizable/decorations/transparent/always-on-top/icon/position) + `AppBuilder`; `run_window` kept as deprecated shim | m185 + example                   | alacer/platform    | M181      | 4   |
| M186 | Platform seam trait: extract thin `Platform` trait (§12) behind `AlacerApp`; document `raw-window-handle` escape hatch                                                                | m186 + custom-platform mock test | platform           | M185      | 4   |
| M187 | Theme/style freeze: typed style props, theme tokens, density; deprecate ad-hoc constants                                                                                              | m187 + gallery snapshot          | widgets/core       | M181      | 3   |
| M188 | Widget trait freeze: required role/label + defaulted hooks; custom-widget extension contract doc; derive attribute surface frozen                                                     | m188 + derive_widget example     | core/widgets/macro | M181      | 3   |
| M189 | rsx! grammar freeze: documented grammar; miette-style labeled spans + did-you-mean for every error class                                                                              | trybuild UI suite + grammar doc  | macro              | M164      | 4   |
| M190 | Semver contract: `docs/production/semver.md` (breaking-change definition, ≥1-minor deprecation runway); semver-checks becomes blocking (G15)                                          | G15 blocking + policy ADR        | CI/docs            | M182      | 2   |
| M191 | Docs pass: example-bearing docs on every public item; doctest-coverage ratchet; terminology glossary (flux/mask/pass/journal)                                                         | doctest ratchet + glossary       | all                | M183      | 3   |
| M192 | `[H]` API review board: maintainer review of api-surface.md + freeze candidate; recorded decision                                                                                     | signed review ADR                | docs               | M181–M191 | 1   |

### R3 — Publish & supply chain (`0.21.0`, first crates.io cut) · ~28 AD

**Goal:** the library is installable from the registry with a verified, signed, auditable supply chain. **Exit:** 0.21.0 on crates.io; clean-room install green; docs.rs green; SBOM+provenance+vet; SECURITY.md; inspector secured. **Sessions:** [M193–M196] [M197–M200] [M201–M204].

| ID   | Slice & deliverables                                                                                                                                                                  | Exit gate                                  | Crates       | Dep  | AD  |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ | ------------ | ---- | --- |
| M193 | Name reservation + metadata: verify `alacer` + 11 sibling names on crates.io (or rename ADR); `[package.metadata.docs.rs]` all-features/targets; per-crate categories/keywords/readme | check_publish.py + metadata lint           | manifests    | M190 | 2   |
| M194 | Publish pipeline: release.yml `cargo publish` job in DAG order (trusted publishing or `CARGO_REGISTRY_TOKEN`); dry-run mode                                                           | workflow_dispatch dry-run green            | CI           | M193 | 3   |
| M195 | First cut 0.21.0: execute publish; clean-room `cargo add alacer` + counter builds from registry                                                                                       | clean-room install script green            | CI           | M194 | 2   |
| M196 | docs.rs green: all 12 crates render with all-features; fix doc-build issues                                                                                                           | docs.rs build logs in ledger               | docs         | M195 | 2   |
| M197 | SBOM + provenance: cargo-cyclonedx/auditable on release binaries; `actions/attest-build-provenance`                                                                                   | release artifacts carry SBOM + attestation | CI           | M194 | 3   |
| M198 | cargo-vet: initialize vettings (adopt Mozilla/Google/BA audits where available); CI `cargo vet` (G21)                                                                                 | G21 green                                  | CI           | M166 | 4   |
| M199 | SECURITY.md: disclosure policy, GitHub private advisories, supported-versions table                                                                                                   | file + GitHub config                       | docs         | —    | 1   |
| M200 | Inspector security: WS Origin allowlist (reject browser origins by default) + optional `ALACER_INSPECT_TOKEN`; threat-model doc; protocol version bump                                | m200 + protocol doc                        | inspect      | M168 | 3   |
| M201 | Reproducible builds: pinned toolchain + lockfile; two builds byte-identical                                                                                                           | repro-check script green                   | CI/scripts   | M194 | 3   |
| M202 | License/attribution audit: cargo-deny licenses + NOTICE for ported algorithms (torin/Slint clean-room provenance per file)                                                            | deny + provenance lint                     | scripts/docs | M166 | 2   |
| M203 | `[H]` Registry rendering: jsDelivr images verified on crates.io/docs.rs; @main-vs-tag pin decision                                                                                    | rendered-page evidence                     | docs         | M196 | 1   |
| M204 | Release runbook: `docs/production/release.md` cut checklist; dry-run executed                                                                                                         | runbook + dry-run log                      | docs         | M195 | 2   |

### R4 — Platform: Linux depth & GPU truth (`0.22.0`) · ~48 AD

**Goal:** Linux is a first-class, DPI-correct, multi-window, GPU-verified target. **Exit:** scale/fractional/multi-window/lifecycle/device-loss green; Wayland/X11 matrix recorded; real-GPU lane + baselines. **Sessions:** [M205–M208] [M209–M212] [M213–M216].

| ID   | Slice & deliverables                                                                                                                | Exit gate                                         | Crates           | Dep  | AD  |
| ---- | ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | ---------------- | ---- | --- |
| M205 | DPI/scale factor: handle `ScaleFactorChanged`; logical↔physical at layout/paint/hit-test/a11y bounds; per-monitor DPI               | m205 headless scale sim + snapshots @1.0/1.25/2.0 | platform/core    | M186 | 5   |
| M206 | Fractional scaling & pixel snapping: integer wrap-rounding at fractional scales; damage snapped                                     | equivalence fuzz at fractional scales             | platform/render  | M205 | 3   |
| M207 | `[H]` Wayland depth: CSD/SSD decision, xdg activation, fractional-scale protocol, cursor shapes; compositor matrix (GNOME/KDE/sway) | m207 + recorded manual matrix + headless proxy    | platform         | M205 | 4   |
| M208 | X11 depth + clipboard: adopt `smithay-clipboard` (Wayland) + arboard X11; primary selection; Xft DPI                                | m208 + clipboard round-trip (proxy + manual)      | platform         | M205 | 3   |
| M209 | `[H]` Linux IME live: fcitx5/ibus preedit round-trip (extend M3 matrix); candidate positioning                                      | m209 + recorded live sessions                     | platform/widgets | M247 | 4   |
| M210 | Device loss & recovery: wgpu `DeviceLost` → softbuffer fallback or device recreate; surface timeout/outdated handling               | m210 injected-loss test                           | platform         | M186 | 4   |
| M211 | `[HW]` Real-GPU CI lane: Vulkan runner; equivalence fuzz + W3 on real GPU; GPU baselines (G22)                                      | lane green + baselines                            | CI/platform      | M210 | 5   |
| M212 | wgpu partial present: damage regions on GPU present path; W3 GPU measurement                                                        | w3_gpu corpus + budget                            | platform/render  | M211 | 4   |
| M213 | Multi-window: `AlacerApp` N windows, per-window pipeline + shared flux; per-window focus/a11y                                       | m213 two-window test + example                    | platform/alacer  | M186 | 6   |
| M214 | Window lifecycle: minimize/maximize/fullscreen, close-request interception, state-persistence hook, occlusion→idle                  | m214 + example                                    | platform         | M213 | 3   |
| M215 | Monitor hotplug: monitor list, cross-monitor move, mid-frame scale change                                                           | m215 simulated + manual                           | platform         | M205 | 3   |
| M216 | `[H]` Linux packaging: `.desktop`/icon/AppImage/deb/flatpak recipes; portal dialogs                                                 | packaging scripts + smoke                         | scripts/docs     | M221 | 3   |

### R5 — Platform: macOS (`0.23.0`) · ~35 AD

**Goal:** macOS parity on Apple Silicon with VoiceOver verified and a signable app bundle. **Exit:** full headless suite on macOS CI; VoiceOver matrix green; native menus/dialogs/tray; Apple Silicon baselines; notarized example. **Sessions:** [M217–M219] [M220–M223] [M224–M227].

| ID   | Slice & deliverables                                                                                         | Exit gate                                     | Crates           | Dep  | AD  |
| ---- | ------------------------------------------------------------------------------------------------------------ | --------------------------------------------- | ---------------- | ---- | --- |
| M217 | macOS CI upgrade: macos-latest full headless suite (not smoke)                                               | CI job green                                  | CI               | M178 | 3   |
| M218 | `[H]` macOS IME live: marked text via winit Ime; candidate positioning                                       | m218 + recorded session (user Mac)            | platform/widgets | M247 | 3   |
| M219 | `[H]` VoiceOver live matrix: scripted gallery/canon walkthrough; defects → fixes                             | `docs/production/at/macos-voiceover.md` green | a11y/platform    | M283 | 4   |
| M220 | macOS native menus: adopt `muda` (NSMenu app/edit/window menus); shortcuts via keymap                        | m220 + example (human verify)                 | platform/widgets | M186 | 4   |
| M221 | macOS dialogs & tray: adopt `rfd` (NSOpenPanel/NSSavePanel/alerts) + `tray-icon`                             | m221 + example                                | platform         | M186 | 3   |
| M222 | macOS clipboard formats: arboard text+image; pasteboard types                                                | m222 round-trip                               | platform         | M208 | 2   |
| M223 | macOS window chrome: titlebar styles, traffic lights, fullscreen, dark titlebar                              | m223 + snapshots/manual                       | platform         | M214 | 3   |
| M224 | `[H]` App bundle & signing: `.app` script, Info.plist a11y usage descriptions, codesign+notarization runbook | bundle script + runbook + signed example      | scripts/docs     | M220 | 4   |
| M225 | `[HW]` Apple Silicon rig: declare M-series host; W1–W5 + budgets; `baselines-macos.json`                     | contracts same-host green                     | bench            | M165 | 3   |
| M226 | macOS a11y depth: accesskit_macos quirks (AXPress/AXValue/rotor); live AT-loop fixes                         | m226 + AT evidence                            | a11y/platform    | M219 | 4   |
| M227 | macOS App Nap/suspend: idle contract under App Nap; timer coalescing                                         | m227 + behavior doc                           | platform         | M214 | 2   |

### R6 — Platform: Windows (`0.24.0`) · ~34 AD

**Goal:** Windows parity with NVDA verified, DPI-aware, installable. **Exit:** full headless suite on Windows CI; NVDA matrix green; native menus/dialogs/tray; per-monitor-v2 DPI; Windows + DX12 baselines; installer. **Sessions:** [M228–M230] [M231–M234] [M235–M238].

| ID   | Slice & deliverables                                                             | Exit gate                                  | Crates           | Dep  | AD  |
| ---- | -------------------------------------------------------------------------------- | ------------------------------------------ | ---------------- | ---- | --- |
| M228 | Windows CI upgrade: windows-latest full headless suite                           | CI job green                               | CI               | M178 | 3   |
| M229 | `[H]` Windows IME live: TSF/IMM32 via winit; CJK composition                     | m229 + recorded session                    | platform/widgets | M247 | 4   |
| M230 | `[H]` NVDA live matrix: NVDA-controller-scripted walkthrough                     | `docs/production/at/windows-nvda.md` green | a11y/platform    | M283 | 4   |
| M231 | Windows native menus: muda Win32 menus                                           | m231 + example                             | platform/widgets | M220 | 3   |
| M232 | Windows dialogs & tray: rfd IFileDialog + tray-icon                              | m232 + example                             | platform         | M221 | 3   |
| M233 | Windows clipboard formats: arboard text+image+CF_UNICODE                         | m233 round-trip                            | platform         | M222 | 2   |
| M234 | Windows DPI awareness: per-monitor-v2 via winit; WM_DPICHANGED                   | m234 + snapshots                           | platform         | M205 | 3   |
| M235 | Windows window chrome: DWM dark mode, snap layouts, min/max                      | m235                                       | platform         | M214 | 2   |
| M236 | `[H]` Windows packaging: cargo-wix/WiX installer; code-signing runbook           | installer + runbook                        | scripts/docs     | M231 | 3   |
| M237 | `[HW]` Windows perf rig: declare host; W1–W5 + budgets; `baselines-windows.json` | contracts same-host green                  | bench            | M165 | 3   |
| M238 | `[HW]` Windows GPU lane: DX12 wgpu equivalence + W3 (G22)                        | lane green + baselines                     | CI/platform      | M211 | 4   |

### R7 — Text & internationalization (`0.25.0`) · ~38 AD

**Goal:** the text seam is correct for the world's scripts and locales. **Exit:** RTL/bidi + fallback + custom fonts + complex scripts + IME positioning + l10n green; per-OS tolerances; i18n W2 corpus. **Sessions:** [M239–M242] [M243–M246] [M247–M250].

| ID   | Slice & deliverables                                                                                                | Exit gate                          | Crates           | Dep  | AD  |
| ---- | ------------------------------------------------------------------------------------------------------------------- | ---------------------------------- | ---------------- | ---- | --- |
| M239 | Bidi/RTL: adopt `unicode-bidi` (parley lacks it); RTL + mixed paragraphs; caret/selection across bidi runs (UTF-16) | m239 + snapshots + proptest        | text/widgets     | M172 | 5   |
| M240 | RTL layout mirroring: taffy `Direction::RTL`; mirror padding/margins/scroll origins                                 | m240 + snapshots                   | layout/core      | M239 | 4   |
| M241 | Font fallback chains: fontique system fallback (CJK/emoji/symbols); explicit fallback-list API                      | m241 + multi-script snapshots      | text             | M239 | 4   |
| M242 | Custom font loading: register app fonts (bytes/path) via fontique; weight/style/variable axes                       | m242 + example                     | text             | M241 | 3   |
| M243 | Color emoji & complex scripts: swash COLR/CBDT; Arabic shaping, Indic clusters                                      | m243 snapshots (per-OS tolerances) | text/render      | M241 | 4   |
| M244 | UAX #14 line breaking: parley line-break verification; CJK kinsoku; hyphenation refusal documented                  | m244                               | text             | M239 | 3   |
| M245 | Localization seam: minimal locale/message/plural seam over ICU (`icu_plurals`); decision ADR (fluent vs ICU)        | m245 + example                     | core/text        | M188 | 4   |
| M246 | Locale-aware numerics/dates: `icu_decimal`/`icu_datetime` for SpinButton/Meter                                      | m246                               | widgets/text     | M245 | 3   |
| M247 | IME candidate positioning: expose caret rect to platform on all OSes                                                | m247 + live evidence               | platform/widgets | M205 | 3   |
| M248 | i18n text perf: W2 multi-script corpus; shaping cache keyed script+font                                             | w2_i18n corpus + budget            | text/bench       | M241 | 3   |
| M249 | Per-OS snapshot tolerances: kittest-style threshold config + oxipng size caps                                       | harness config + CI                | testing          | M159 | 3   |
| M250 | a11y language tier: document-level + per-run lang/locale on nodes                                                   | m250                               | a11y/core        | M245 | 2   |

### R8 — Rendering, animation & performance at scale (`0.26.0`) · ~45 AD

**Goal:** every performance claim is measured on real rigs, at scale, with animation and pacing. **Exit:** animation + W4 + 100k stress + startup/size/build/RSS budgets green or labeled; GPU W3 truth; competitor refresh; multi-host dashboard. **Sessions:** [M251–M254] [M255–M258] [M259–M263].

| ID   | Slice & deliverables                                                                                                           | Exit gate                                           | Crates            | Dep            | AD  |
| ---- | ------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------- | ----------------- | -------------- | --- |
| M251 | Animation timeline: time seam → tween/spring/easing (adopt per A2 audit); reduced-motion honored                               | m251 + example + W3@vsync                           | core/widgets      | M188           | 5   |
| M252 | Frame pacing & W4: present-mode pacing; input-to-paint p99 measurement                                                         | w4 corpus + budget (≤2 frames@120Hz or label)       | platform/bench    | M211           | 4   |
| M253 | Glyph atlas eviction (GPU): eviction policy + proof; subpixel-positioning decision                                             | eviction test + atlas corpus                        | platform/text     | M212           | 3   |
| M254 | Damage at scale: partial-present equivalence at fractional DPI + multi-window                                                  | fuzz extended                                       | render/platform   | M206,M213      | 3   |
| M255 | 100k-node stress: W1@100k; arena/walk/layout budgets; degradation-ladder rungs observable                                      | stress corpus + ladder journal test                 | core/layout/bench | M175           | 4   |
| M256 | Startup-to-first-frame: measure + budget; lazy inspector/a11y-adapter init                                                     | startup corpus + budget                             | platform/bench    | M165           | 3   |
| M257 | Build/binary budgets: §13.5 gates blocking (stripped counter <10MB, cold build <60s, incremental <1s on rig) (G23)             | check_budgets.py blocking                           | CI/scripts        | M165           | 3   |
| M258 | Idle RSS ceiling: <40MB idle on rig; cache eviction under pressure                                                             | rss corpus (maintainer-run label) + eviction proofs | core/bench        | M175           | 3   |
| M259 | Competitor refresh: egui/masonry current + iced/slint/floem where harness exists; 5-run medians same host; honest scope labels | results.json regenerated + dashboard                | bench/scripts     | M225,M237      | 5   |
| M260 | `[HW]` GPU W3 truth: 120fps@1k on real GPU rig or honest refusal label                                                         | w3_gpu corpus + ledger                              | bench/platform    | M212           | 3   |
| M261 | Alloc ledger expansion: zero-alloc warm frame verified on animation/i18n/multi-window                                          | alloc corpus extended                               | core/testing      | M251,M213      | 3   |
| M262 | Tracing/profiler polish: per-phase spans; frame-journal export (chrome-trace) for external profiling                           | m262 + example                                      | core/inspect      | M180           | 3   |
| M263 | Dashboard v2: multi-host (Linux/macOS/Windows/GPU) published; regression alerts                                                | dashboard regenerated by CI                         | scripts/bench     | M225,M237,M211 | 3   |

### R9 — Widgets & DX completeness (`0.27.0`) · ~54 AD

**Goal:** the vocabulary and tooling cover real production apps without violating §15. **Exit:** virtualization/context-menu/combobox/SVG/SplitPane/async/animation/templates/inspector-v2 landed; gap review signed. **Sessions:** [M264–M267] [M268–M271] [M272–M275] [M276–M279].

| ID   | Slice & deliverables                                                                                                           | Exit gate                          | Crates           | Dep       | AD  |
| ---- | ------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------- | ---------------- | --------- | --- |
| M264 | Virtualized list/table: viewport-windowed rendering @100k rows; scroll-to-index; a11y set-size/pos-in-set for off-screen items | m264 + 100k-row bench + example    | widgets          | M255      | 6   |
| M265 | Context menus: right-click + Menu key; in-app popup positioning; optional native via muda                                      | m265 + example                     | widgets/platform | M220      | 4   |
| M266 | ComboBox/Select + AutoComplete popup: keyboard nav, type-ahead; a11y combobox/listbox pattern                                  | m266 + example                     | widgets          | M188      | 5   |
| M267 | SVG icons & formats: adopt `usvg`/`resvg`; raster PNG/JPEG via `image`; icon widget                                            | m267 + snapshots                   | widgets/render   | M188      | 4   |
| M268 | SplitPane: draggable splitter, min/max, keyboard resize                                                                        | m268 + example                     | widgets          | M188      | 3   |
| M269 | Toast/Notification + Spinner/busy: live-region announcements                                                                   | m269 + example                     | widgets          | M287      | 3   |
| M270 | Form primitives: validation state, field grouping, label association, submit semantics                                         | m270 + example                     | widgets          | M188      | 3   |
| M271 | Disclosure/Accordion + Tabs polish: animated disclosure honoring reduced-motion                                                | m271                               | widgets          | M251      | 2   |
| M272 | Async bridge: expose `any_spawner` (already in graph via reactive_graph); spawn futures → signals; tokio/async-std interop doc | m272 + async fetch→list example    | core/alacer      | M188      | 5   |
| M273 | Error boundaries: Result-based widget fallibility where needed; document panic-recovery refusal (Rust cannot safely catch all) | ADR + m273                         | view/core        | M168      | 3   |
| M274 | Hot-reload DX: `dx serve` workflow doc; cargo-generate template prewired; CI hot-patch on template                             | template + runbook + CI            | scripts/docs     | M189      | 4   |
| M275 | Project templates: cargo-generate alacer-app (counter/todo/dashboard); CI template smoke                                       | templates + smoke                  | scripts          | M274      | 3   |
| M276 | Inspector panel v2: mask heatmap overlay, provenance graph, frame timeline in embedded client                                  | inspector examples + protocol bump | inspect          | M262      | 5   |
| M277 | Theme tokens export + contrast checker: JSON/CSS-vars export; WCAG contrast in theme API                                       | m277 + example                     | widgets/core     | M280      | 3   |
| M278 | Shortcut discoverability: cheat-sheet widget + menu integration                                                                | m278                               | widgets          | M220      | 2   |
| M279 | `[H]` Widget gap review: maintainer sign-off vs §15; remaining gaps → post-1.0 backlog                                         | review ADR                         | docs             | M264–M278 | 1   |

### R10 — Accessibility conformance & live AT (`0.28.0`) · ~30 AD

**Goal:** accessibility is certified, not just constructed. **Exit:** WCAG 2.2 AA mapping + statement; VoiceOver/NVDA/Orca matrices green; findings regression-gated; contrast/target/keyboard audits green. **Sessions:** [M280–M283] [M284–M287] [M288–M289].

| ID   | Slice & deliverables                                                                                                               | Exit gate                                | Crates          | Dep            | AD  |
| ---- | ---------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- | --------------- | -------------- | --- |
| M280 | WCAG 2.2 AA mapping: per-widget matrix (contrast, focus-visible, target size, reflow, text spacing); contrast CI gate (G25)        | `docs/production/a11y/wcag.md` + G25     | widgets/core    | M188           | 4   |
| M281 | EN 301 549 / Section 508 statement + app-author accessibility-statement template                                                   | docs merged                              | docs            | M280           | 2   |
| M282 | `[H]` Orca live matrix (Linux): scripted walkthrough; defects → fixes                                                              | `docs/production/at/linux-orca.md` green | a11y/platform   | M283           | 4   |
| M283 | Live-AT regression suites: turn live findings into headless AT-loop tests (at_action_loop pattern) (G24)                           | G24 green                                | testing/a11y    | M156           | 4   |
| M284 | Focus-visible & hit-target audit: every interactive widget ≥24×24 CSS px (WCAG 2.5.8) or documented exception; focus-ring contrast | m284 + snapshots                         | widgets         | M280           | 3   |
| M285 | Reduced-motion/transparency/contrast conformance: all animations honor facts; high-contrast palette passes contrast                | m285                                     | widgets/core    | M251           | 2   |
| M286 | Keyboard-only audit: every example operable without pointer; focus traps correct                                                   | keyboard-only monkey suite               | testing/widgets | M176           | 3   |
| M287 | Announcement quality: live-region politeness/atomic/relevant; dedup                                                                | m287 + AT evidence                       | core/a11y       | M283           | 3   |
| M288 | AccessKit treadmill: bump accesskit/accesskit_winit; adapter quirks re-verified                                                    | suite + live smoke                       | a11y/platform   | M219,M230,M282 | 3   |
| M289 | a11y guide + app-author checklist                                                                                                  | docs + review                            | docs            | M280           | 2   |

### R11 — Docs, education & example apps (`0.29.0`) · ~43 AD

**Goal:** a stranger succeeds in minutes and ships a real app. **Exit:** book + tutorials + per-widget docs + cookbook + migration refresh + demo assets + two real apps + FAQ + hosted docs. **Sessions:** [M290–M293] [M294–M297] [M298–M301].

| ID   | Slice & deliverables                                                                                                    | Exit gate                  | Crates        | Dep            | AD  |
| ---- | ----------------------------------------------------------------------------------------------------------------------- | -------------------------- | ------------- | -------------- | --- |
| M290 | Book split: mdBook `docs/book` from §13.6 + tutorials; architecture.md stays the spec                                   | book builds; CI link-check | docs          | M191           | 5   |
| M291 | Tutorial series: counter → todo → dashboard → shipping (runnable, doc-extracted tests)                                  | tutorial tests green       | docs/examples | M290           | 5   |
| M292 | Per-widget API docs: runnable example + a11y pattern + keyboard map per widget                                          | doctest-coverage ratchet   | widgets/docs  | M191           | 4   |
| M293 | Concept guide: invalidation currency/passes/masks/journals/flux with diagrams                                           | docs + review              | docs          | M290           | 3   |
| M294 | Cookbook: 20 recipes (async, dialog, menu, tray, multi-window, theming, i18n, virtualization, hot reload, packaging, …) | recipe tests green         | docs/examples | M272,M221      | 5   |
| M295 | Migration refresh: iced/egui to frozen API; add dioxus-desktop & slint notes (honest interop limits)                    | docs merged                | docs          | M190           | 3   |
| M296 | Demo assets: VHS/terminal GIFs + gallery screenshots in `docs/demo/`; README hero upgraded; screenshot-gate extended    | assets exist + CI gate     | docs/CI       | M203           | 3   |
| M297 | Example app `notes`: multi-window, async IO, persistence, native menus, a11y                                            | app tests + packaging      | examples      | M213,M272,M220 | 6   |
| M298 | Example app `sysmon`: real-time Canvas charts, virtualized table, tray                                                  | app tests                  | examples      | M264,M221      | 5   |
| M299 | FAQ & troubleshooting: GPU drivers, IME, AT, packaging, perf                                                            | docs merged                | docs          | M210,M247      | 2   |
| M300 | Hosted docs: GitHub Pages book, versioned per release                                                                   | CI deploy green            | CI/docs       | M290           | 3   |
| M301 | Launch page: README final pass, About/topics, social preview, announcement draft                                        | assets + review            | docs          | M296           | 2   |

### R12 — 1.0 stabilization & launch (`0.30.0-rc → 1.0.0`) · ~31 AD

**Goal:** freeze, certify, release. **Exit:** kill criterion passed; API frozen; RC cycle + beta burn-down; security/perf/a11y certification; 1.0.0 published; governance live. **Sessions:** [M302–M304] [M305–M308] [M309–M313].

| ID   | Slice & deliverables                                                                                         | Exit gate                       | Crates     | Dep            | AD  |
| ---- | ------------------------------------------------------------------------------------------------------------ | ------------------------------- | ---------- | -------------- | --- |
| M302 | 1.0 kill-criteria evaluation: re-run §18 portfolio gate on real rigs; honest go/no-go                        | ledger + decision ADR           | bench/docs | M259,M260      | 2   |
| M303 | API freeze: public-API snapshot committed as 1.0 baseline; semver blocking                                   | G15 blocking + snapshot         | CI         | M192,M302      | 2   |
| M304 | RC1 (0.30.0-rc.1): full gauntlet on all rigs; publish rc to crates.io                                        | release workflow green          | CI         | M303           | 2   |
| M305 | `[H]` Beta program: 3–5 external apps on rc; feedback triaged                                                | feedback log + fixes            | docs       | M304           | 5   |
| M306 | RC2 & burn-down: fix beta blockers; corpus re-agree; zero P0/P1                                              | rc2 + defect ledger             | all        | M305           | 4   |
| M307 | Security review: inspector threat model re-check; dep audit; fuzz corpus regression green                    | review file                     | inspect/CI | M200,M198      | 2   |
| M308 | Performance certification: all budgets green or labeled on all rigs; dashboard final                         | ledger                          | bench      | M257,M258,M260 | 2   |
| M309 | Accessibility certification: live AT matrices all three OS green; WCAG mapping complete; statement published | evidence                        | a11y/docs  | M219,M230,M282 | 2   |
| M310 | 1.0.0 cut: publish + docs.rs + book + announce                                                               | release + registry install test | CI         | M306–M309      | 2   |
| M311 | Triage SLA: issue/PR templates, labels, rotation, response SLAs                                              | `.github` config                | docs       | M310           | 2   |
| M312 | Governance: GOVERNANCE.md, CODE_OF_CONDUCT.md, funding decision, trademark/name check                        | files merged                    | docs       | M310           | 2   |
| M313 | 1.0 retrospective + roadmap v2: lessons; post-1.0 backlog prioritized                                        | retro doc                       | docs       | M310           | 1   |

### R13 — Post-1.0 sustainment (`1.x`, ongoing) · recurring

**Goal:** keep the thesis true and the treadmill honest. Not a 1.0 blocker.

| ID   | Slice & deliverables                                                                                                                     | Exit gate              | Crates          | Dep  | AD   |
| ---- | ---------------------------------------------------------------------------------------------------------------------------------------- | ---------------------- | --------------- | ---- | ---- |
| M314 | Dependency treadmill: monthly accesskit/wgpu/taffy/parley/winit bumps + suite + live smoke; renovate grouped                             | suite + smoke green    | all             | M310 | 2/mo |
| M315 | LTS & branch policy: 1.x minor cadence, patch/yank policy                                                                                | policy doc             | docs            | M310 | 2    |
| M316 | Wasm/web spike (§15 I8 stretch): only after platform matrix green; a11y-on-web refusal documented unless an AccessKit web adapter exists | spike ADR              | platform        | M310 | 8    |
| M317 | Mobile spike (stretch): iOS/Android via winit; a11y first (GPUI cautionary tale)                                                         | spike ADR              | platform        | M310 | 10   |
| M318 | Parallel layout/paint revisit (§15 pre-1.0 non-goal): only if W1–W5 plateau                                                              | benchmark evidence ADR | core/layout     | M310 | 8    |
| M319 | Ecosystem adapters: bevy/wgpu texture interop; embed-in-existing-winit guide                                                             | examples               | platform/render | M310 | 5    |
| M320 | Plugin/extension API: third-party widget-crate registry + stability contract                                                             | guide + example crate  | core/docs       | M310 | 4    |
| M321 | Annual re-certification: re-run live AT + rigs on latest OS versions                                                                     | evidence refresh       | a11y/bench      | M310 | 4/yr |

---

## 6. Estimates summary

| Train                        | Version | Milestones | AD        | Cumulative |
| ---------------------------- | ------- | ---------- | --------- | ---------- |
| R0 Truth & instrumentation   | 0.18.0  | M157–M166  | 20        | 20         |
| R1 Correctness & robustness  | 0.19.0  | M167–M180  | 42        | 62         |
| R2 API freeze candidate      | 0.20.0  | M181–M192  | 35        | 97         |
| R3 Publish & supply chain    | 0.21.0  | M193–M204  | 28        | 125        |
| R4 Linux & GPU truth         | 0.22.0  | M205–M216  | 48        | 173        |
| R5 macOS                     | 0.23.0  | M217–M227  | 35        | 208        |
| R6 Windows                   | 0.24.0  | M228–M238  | 34        | 242        |
| R7 Text & i18n               | 0.25.0  | M239–M250  | 38        | 280        |
| R8 Rendering & perf at scale | 0.26.0  | M251–M263  | 45        | 325        |
| R9 Widgets & DX              | 0.27.0  | M264–M279  | 54        | 379        |
| R10 A11y conformance         | 0.28.0  | M280–M289  | 30        | 409        |
| R11 Docs & example apps      | 0.29.0  | M290–M301  | 43        | 452        |
| R12 1.0 stabilization        | 1.0.0   | M302–M313  | 31        | 483        |
| R13 Sustainment              | 1.x     | M314–M321  | recurring | —          |

Critical path: R0 → R1 → R2 → R3 (publish) → R4 (DPI/multi-window/GPU) → {R5, R6, R7 parallel} → R8 → R9 → R10 → R11 → R12. R5/R6/R7 are largely independent once R4's platform seams land; R10 depends on the live-AT legs of R5/R6.

---

## 7. Hardware & human-assisted gate protocol

For `[H]`/`[HW]` rows the agent lands the **headless-drivable proxy** (the `at_action_loop` pattern: drive the sink/platform/funnel doors as one flow) and writes a recorded-evidence file; the human/hardware leg is a separate, explicit ratchet entry.

Evidence file format (`docs/production/at/<os>-<at>.md`, `docs/production/rigs/<host>.md`):

```markdown
# <AT or rig> — <date> — <operator>

Environment: OS version, AT version, framework commit, display/server.
Script: the exact walkthrough steps (reproducible).
Result per step: pass | fail(defect-id) | not-applicable.
Defects: id, severity, linked fix milestone.
Verdict: green | green-with-exceptions(list) | red.
```

Rules: a `red` verdict blocks the release exit, not the individual milestone (the proxy may be `done` while the live leg is `blocked`). Never mark a live leg `done` without an evidence file. The user's Mac (Xcode 26.4, Apple Silicon) covers R5's `[H]`/`[HW]` legs; Windows/Orca legs need a declared host or a human operator — surface the exact ask in the ratchet `block` field.

---

## 8. Kill criteria & scope discipline (inherited + new)

- **Portfolio (inherited §18):** if on real rigs no workload beats both egui and the best audited retained stack, or the a11y CI gate cannot be maintained under velocity, the thesis is falsified → pre-registered pivots (extract the invalidation engine as a Masonry/egui backend; or reduce to an a11y+testing supercrate). Re-evaluated at M302.
- **Per-train:** each release exit (§5) is falsifiable; a train that cannot meet its exit re-opens its scope ADR rather than silently dropping rows.
- **Scope fence (§15, binding through 1.0):** no external DSL, no webview, no web/mobile before the platform matrix (R13 stretch only), no embedded/MCU, no 3D, no TUI, no runtime CSS, no vendored monorepo, no parallel layout/paint pre-1.0. Any row that would cross the fence requires an explicit scope-change ADR and is out of this roadmap by default.
- **A2/A5:** adopt proven cores (`muda`, `rfd`, `tray-icon`, `notify`, `smithay-clipboard`, `any_spawner`, `usvg`/`resvg`, `unicode-bidi`, ICU, `thiserror`, cargo-fuzz/proptest/trybuild/cargo-mutants/cargo-vet); never fork (except the ADR-6 reactive_graph path); upstream fixes first.

---

## 9. Gap → milestone index

DPI M205/M206/M234 · multi-window M213–M215 · native menus M220/M231/M265 · dialogs/tray M221/M232 · clipboard formats M208/M222/M233 · async M272 · bidi/RTL M239/M240 · font fallback/custom M241/M242 · complex scripts/emoji M243 · l10n M245/M246 · IME positioning M247/M209/M218/M229 · SVG M267 · virtualization M264 · combobox M266 · SplitPane M268 · animation M251 · fuzz M160/M170–M174/M179 · proptest M161/M169 · coverage M159/M178 · mutation M177 · semver M162/M190/M303 · MSRV M163 · trybuild M164/M189 · panic budget M167 · errors M168 · soak/leak M175 · monkey M176 · publish M193–M196 · SBOM/provenance M197 · vet M198 · audit M166 · SECURITY M199 · inspector auth M200 · repro M201 · device loss M210 · GPU lane M211/M238 · W4 M252 · budgets M165/M256–M258 · competitor refresh M259 · live AT M219/M230/M282/M283 · WCAG M280/M284 · AccessKit bump M288 · book/tutorials M290/M291 · cookbook M294 · migration M295 · demo assets M296 · example apps M297/M298 · templates M274/M275 · inspector v2 M276 · governance M311/M312 · dep automation M166/M314.
