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
M249 done pending-sha corpus=208 adr=ADR-0175 note="per-OS snapshot tolerance (Linux 2%, foreign 10%, env override) + 512KiB blessed-PNG cap; m1_31_input_storm (13.82%) recorded as an M217 residual"
