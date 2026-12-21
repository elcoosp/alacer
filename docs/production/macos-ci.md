# macOS CI: the full headless suite

- **Milestone:** M217 (ADR-0231)
- **Gate:** G11, upgraded from a macOS smoke build to the full headless suite
- **Host of the recorded run:** macOS (Apple Silicon), `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- **Command:** `cargo test --workspace --all-features --no-fail-fast`
- **Result:** **267 test targets; 2313 passed; 0 failed; 3 ignored.**

This is the record of the full-workspace run on macOS. The first run, before
this milestone's own suite existed, was also green (266 targets, 2307 passed,
0 failed, 3 ignored); the table and summary below are the final re-run. The Linux gate
(`test (headless, software backend)`) already runs the whole workspace; the
macOS job was a smoke build plus four display-free crates. M217 makes the two
jobs the same command, so a macOS-only regression is a red CI job instead of a
field report.

## Triaged failures

- none

Every target in the run passed. No test was deleted, weakened, skipped or
newly ignored to get here. The three ignored doctests are pre-existing
source-level `ignore` blocks (the README's illustrative `rust,ignore` snippets
and the `#[derive(Widget)]` pseudo-code), and they are ignored on Linux too.

## Green list (per test binary)

`lib unittests` is each crate's `src/` test module; `doc-tests` is the
doctest target. Counts are `passed / failed / ignored` from the recorded run.

<details>
<summary>All 266 targets</summary>

| # | crate | target | passed | failed | ignored |
| --- | --- | --- | --- | --- | --- |
| 1 | `alacer` | `lib unittests` | 0 | 0 | 0 |
| 2 | `alacer` | `tests/canvas.rs` | 4 | 0 | 0 |
| 3 | `alacer` | `tests/derive_widget.rs` | 5 | 0 | 0 |
| 4 | `alacer` | `tests/hot_patch_ci_simulation.rs` | 2 | 0 | 0 |
| 5 | `alacer` | `tests/hot_reload_headless.rs` | 1 | 0 | 0 |
| 6 | `alacer` | `tests/hot_reload_subsecond.rs` | 5 | 0 | 0 |
| 7 | `alacer` | `tests/inspector_attach.rs` | 3 | 0 | 0 |
| 8 | `alacer` | `tests/prelude_compiles.rs` | 1 | 0 | 0 |
| 9 | `alacer` | `tests/rsx.rs` | 6 | 0 | 0 |
| 10 | `alacer` | `tests/rsx_showcase.rs` | 3 | 0 | 0 |
| 11 | `alacer-a11y` | `lib unittests` | 42 | 0 | 0 |
| 12 | `alacer-a11y` | `tests/canon_tree_shape.rs` | 2 | 0 | 0 |
| 13 | `alacer-a11y` | `tests/image_role.rs` | 2 | 0 | 0 |
| 14 | `alacer-core` | `lib unittests` | 324 | 0 | 0 |
| 15 | `alacer-inspect` | `lib unittests` | 123 | 0 | 0 |
| 16 | `alacer-inspect` | `tests/html_client.rs` | 3 | 0 | 0 |
| 17 | `alacer-inspect` | `tests/m83_exit_criteria.rs` | 3 | 0 | 0 |
| 18 | `alacer-inspect` | `tests/protocol.rs` | 53 | 0 | 0 |
| 19 | `alacer-layout` | `lib unittests` | 29 | 0 | 0 |
| 20 | `alacer-layout` | `tests/w1_gate.rs` | 1 | 0 | 0 |
| 21 | `alacer-layout` | `tests/w2_gate.rs` | 3 | 0 | 0 |
| 22 | `alacer-macro` | `lib unittests` | 27 | 0 | 0 |
| 23 | `alacer-macro` | `tests/ui.rs` | 1 | 0 | 0 |
| 24 | `alacer-platform` | `lib unittests` | 47 | 0 | 0 |
| 25 | `alacer-render` | `lib unittests` | 23 | 0 | 0 |
| 26 | `alacer-render` | `tests/compose_opacity.rs` | 4 | 0 | 0 |
| 27 | `alacer-render` | `tests/image_primitive.rs` | 8 | 0 | 0 |
| 28 | `alacer-testing` | `lib unittests` | 22 | 0 | 0 |
| 29 | `alacer-testing` | `tests/alc_record_replay.rs` | 3 | 0 | 0 |
| 30 | `alacer-testing` | `tests/at_action_loop.rs` | 4 | 0 | 0 |
| 31 | `alacer-testing` | `tests/degradation_ladder.rs` | 5 | 0 | 0 |
| 32 | `alacer-testing` | `tests/editing_contract.rs` | 6 | 0 | 0 |
| 33 | `alacer-testing` | `tests/fast_arena_equivalence.rs` | 1 | 0 | 0 |
| 34 | `alacer-testing` | `tests/headless_at_simulation.rs` | 2 | 0 | 0 |
| 35 | `alacer-testing` | `tests/hot_reload_state_preservation.rs` | 2 | 0 | 0 |
| 36 | `alacer-testing` | `tests/m0_exit_criteria.rs` | 7 | 0 | 0 |
| 37 | `alacer-testing` | `tests/m100_exit_criteria.rs` | 4 | 0 | 0 |
| 38 | `alacer-testing` | `tests/m101_exit_criteria.rs` | 5 | 0 | 0 |
| 39 | `alacer-testing` | `tests/m102_exit_criteria.rs` | 4 | 0 | 0 |
| 40 | `alacer-testing` | `tests/m103_exit_criteria.rs` | 5 | 0 | 0 |
| 41 | `alacer-testing` | `tests/m104_exit_criteria.rs` | 5 | 0 | 0 |
| 42 | `alacer-testing` | `tests/m105_exit_criteria.rs` | 5 | 0 | 0 |
| 43 | `alacer-testing` | `tests/m106_exit_criteria.rs` | 3 | 0 | 0 |
| 44 | `alacer-testing` | `tests/m107_exit_criteria.rs` | 3 | 0 | 0 |
| 45 | `alacer-testing` | `tests/m108_exit_criteria.rs` | 3 | 0 | 0 |
| 46 | `alacer-testing` | `tests/m109_exit_criteria.rs` | 3 | 0 | 0 |
| 47 | `alacer-testing` | `tests/m10_exit_criteria.rs` | 6 | 0 | 0 |
| 48 | `alacer-testing` | `tests/m110_exit_criteria.rs` | 3 | 0 | 0 |
| 49 | `alacer-testing` | `tests/m111_exit_criteria.rs` | 3 | 0 | 0 |
| 50 | `alacer-testing` | `tests/m112_exit_criteria.rs` | 3 | 0 | 0 |
| 51 | `alacer-testing` | `tests/m113_exit_criteria.rs` | 3 | 0 | 0 |
| 52 | `alacer-testing` | `tests/m114_exit_criteria.rs` | 3 | 0 | 0 |
| 53 | `alacer-testing` | `tests/m115_exit_criteria.rs` | 3 | 0 | 0 |
| 54 | `alacer-testing` | `tests/m116_exit_criteria.rs` | 3 | 0 | 0 |
| 55 | `alacer-testing` | `tests/m117_exit_criteria.rs` | 3 | 0 | 0 |
| 56 | `alacer-testing` | `tests/m118_exit_criteria.rs` | 4 | 0 | 0 |
| 57 | `alacer-testing` | `tests/m119_exit_criteria.rs` | 3 | 0 | 0 |
| 58 | `alacer-testing` | `tests/m11_exit_criteria.rs` | 9 | 0 | 0 |
| 59 | `alacer-testing` | `tests/m120_exit_criteria.rs` | 3 | 0 | 0 |
| 60 | `alacer-testing` | `tests/m121_exit_criteria.rs` | 3 | 0 | 0 |
| 61 | `alacer-testing` | `tests/m122_exit_criteria.rs` | 3 | 0 | 0 |
| 62 | `alacer-testing` | `tests/m123_exit_criteria.rs` | 3 | 0 | 0 |
| 63 | `alacer-testing` | `tests/m124_exit_criteria.rs` | 4 | 0 | 0 |
| 64 | `alacer-testing` | `tests/m125_exit_criteria.rs` | 3 | 0 | 0 |
| 65 | `alacer-testing` | `tests/m126_exit_criteria.rs` | 3 | 0 | 0 |
| 66 | `alacer-testing` | `tests/m127_exit_criteria.rs` | 3 | 0 | 0 |
| 67 | `alacer-testing` | `tests/m128_exit_criteria.rs` | 4 | 0 | 0 |
| 68 | `alacer-testing` | `tests/m129_exit_criteria.rs` | 3 | 0 | 0 |
| 69 | `alacer-testing` | `tests/m12_exit_criteria.rs` | 10 | 0 | 0 |
| 70 | `alacer-testing` | `tests/m130_exit_criteria.rs` | 4 | 0 | 0 |
| 71 | `alacer-testing` | `tests/m131_exit_criteria.rs` | 4 | 0 | 0 |
| 72 | `alacer-testing` | `tests/m132_exit_criteria.rs` | 4 | 0 | 0 |
| 73 | `alacer-testing` | `tests/m133_exit_criteria.rs` | 5 | 0 | 0 |
| 74 | `alacer-testing` | `tests/m134_exit_criteria.rs` | 5 | 0 | 0 |
| 75 | `alacer-testing` | `tests/m135_exit_criteria.rs` | 5 | 0 | 0 |
| 76 | `alacer-testing` | `tests/m136_exit_criteria.rs` | 5 | 0 | 0 |
| 77 | `alacer-testing` | `tests/m137_exit_criteria.rs` | 8 | 0 | 0 |
| 78 | `alacer-testing` | `tests/m138_exit_criteria.rs` | 6 | 0 | 0 |
| 79 | `alacer-testing` | `tests/m13_exit_criteria.rs` | 7 | 0 | 0 |
| 80 | `alacer-testing` | `tests/m143_exit_criteria.rs` | 5 | 0 | 0 |
| 81 | `alacer-testing` | `tests/m144_exit_criteria.rs` | 5 | 0 | 0 |
| 82 | `alacer-testing` | `tests/m14_exit_criteria.rs` | 7 | 0 | 0 |
| 83 | `alacer-testing` | `tests/m152_exit_criteria.rs` | 4 | 0 | 0 |
| 84 | `alacer-testing` | `tests/m153_exit_criteria.rs` | 4 | 0 | 0 |
| 85 | `alacer-testing` | `tests/m154_exit_criteria.rs` | 9 | 0 | 0 |
| 86 | `alacer-testing` | `tests/m155_exit_criteria.rs` | 10 | 0 | 0 |
| 87 | `alacer-testing` | `tests/m156_exit_criteria.rs` | 6 | 0 | 0 |
| 88 | `alacer-testing` | `tests/m159_exit_criteria.rs` | 3 | 0 | 0 |
| 89 | `alacer-testing` | `tests/m15_exit_criteria.rs` | 9 | 0 | 0 |
| 90 | `alacer-testing` | `tests/m160_exit_criteria.rs` | 4 | 0 | 0 |
| 91 | `alacer-testing` | `tests/m161_exit_criteria.rs` | 10 | 0 | 0 |
| 92 | `alacer-testing` | `tests/m162_exit_criteria.rs` | 3 | 0 | 0 |
| 93 | `alacer-testing` | `tests/m163_exit_criteria.rs` | 5 | 0 | 0 |
| 94 | `alacer-testing` | `tests/m164_exit_criteria.rs` | 4 | 0 | 0 |
| 95 | `alacer-testing` | `tests/m165_exit_criteria.rs` | 5 | 0 | 0 |
| 96 | `alacer-testing` | `tests/m166_exit_criteria.rs` | 4 | 0 | 0 |
| 97 | `alacer-testing` | `tests/m167_exit_criteria.rs` | 3 | 0 | 0 |
| 98 | `alacer-testing` | `tests/m168_exit_criteria.rs` | 5 | 0 | 0 |
| 99 | `alacer-testing` | `tests/m169_exit_criteria.rs` | 11 | 0 | 0 |
| 100 | `alacer-testing` | `tests/m170_exit_criteria.rs` | 4 | 0 | 0 |
| 101 | `alacer-testing` | `tests/m171_exit_criteria.rs` | 7 | 0 | 0 |
| 102 | `alacer-testing` | `tests/m172_exit_criteria.rs` | 4 | 0 | 0 |
| 103 | `alacer-testing` | `tests/m173_exit_criteria.rs` | 10 | 0 | 0 |
| 104 | `alacer-testing` | `tests/m174_exit_criteria.rs` | 7 | 0 | 0 |
| 105 | `alacer-testing` | `tests/m175_exit_criteria.rs` | 5 | 0 | 0 |
| 106 | `alacer-testing` | `tests/m176_exit_criteria.rs` | 2 | 0 | 0 |
| 107 | `alacer-testing` | `tests/m177_exit_criteria.rs` | 4 | 0 | 0 |
| 108 | `alacer-testing` | `tests/m178_exit_criteria.rs` | 4 | 0 | 0 |
| 109 | `alacer-testing` | `tests/m179_exit_criteria.rs` | 5 | 0 | 0 |
| 110 | `alacer-testing` | `tests/m180_exit_criteria.rs` | 5 | 0 | 0 |
| 111 | `alacer-testing` | `tests/m181_exit_criteria.rs` | 4 | 0 | 0 |
| 112 | `alacer-testing` | `tests/m182_exit_criteria.rs` | 3 | 0 | 0 |
| 113 | `alacer-testing` | `tests/m182_ui.rs` | 1 | 0 | 0 |
| 114 | `alacer-testing` | `tests/m183_exit_criteria.rs` | 6 | 0 | 0 |
| 115 | `alacer-testing` | `tests/m184_exit_criteria.rs` | 4 | 0 | 0 |
| 116 | `alacer-testing` | `tests/m185_exit_criteria.rs` | 6 | 0 | 0 |
| 117 | `alacer-testing` | `tests/m186_exit_criteria.rs` | 4 | 0 | 0 |
| 118 | `alacer-testing` | `tests/m187_exit_criteria.rs` | 4 | 0 | 0 |
| 119 | `alacer-testing` | `tests/m188_exit_criteria.rs` | 4 | 0 | 0 |
| 120 | `alacer-testing` | `tests/m189_exit_criteria.rs` | 6 | 0 | 0 |
| 121 | `alacer-testing` | `tests/m18_exit_criteria.rs` | 8 | 0 | 0 |
| 122 | `alacer-testing` | `tests/m190_exit_criteria.rs` | 5 | 0 | 0 |
| 123 | `alacer-testing` | `tests/m191_exit_criteria.rs` | 4 | 0 | 0 |
| 124 | `alacer-testing` | `tests/m19_exit_criteria.rs` | 7 | 0 | 0 |
| 125 | `alacer-testing` | `tests/m1_exit_criteria.rs` | 5 | 0 | 0 |
| 126 | `alacer-testing` | `tests/m205_exit_criteria.rs` | 5 | 0 | 0 |
| 127 | `alacer-testing` | `tests/m20_exit_criteria.rs` | 7 | 0 | 0 |
| 128 | `alacer-testing` | `tests/m217_exit_criteria.rs` | 6 | 0 | 0 |
| 129 | `alacer-testing` | `tests/m21_exit_criteria.rs` | 7 | 0 | 0 |
| 130 | `alacer-testing` | `tests/m22_exit_criteria.rs` | 9 | 0 | 0 |
| 131 | `alacer-testing` | `tests/m239_exit_criteria.rs` | 9 | 0 | 0 |
| 132 | `alacer-testing` | `tests/m23_exit_criteria.rs` | 6 | 0 | 0 |
| 133 | `alacer-testing` | `tests/m240_exit_criteria.rs` | 6 | 0 | 0 |
| 134 | `alacer-testing` | `tests/m241_exit_criteria.rs` | 5 | 0 | 0 |
| 135 | `alacer-testing` | `tests/m242_exit_criteria.rs` | 4 | 0 | 0 |
| 136 | `alacer-testing` | `tests/m244_exit_criteria.rs` | 7 | 0 | 0 |
| 137 | `alacer-testing` | `tests/m245_exit_criteria.rs` | 6 | 0 | 0 |
| 138 | `alacer-testing` | `tests/m246_exit_criteria.rs` | 7 | 0 | 0 |
| 139 | `alacer-testing` | `tests/m249_exit_criteria.rs` | 4 | 0 | 0 |
| 140 | `alacer-testing` | `tests/m24_exit_criteria.rs` | 8 | 0 | 0 |
| 141 | `alacer-testing` | `tests/m250_exit_criteria.rs` | 6 | 0 | 0 |
| 142 | `alacer-testing` | `tests/m251_exit_criteria.rs` | 6 | 0 | 0 |
| 143 | `alacer-testing` | `tests/m255_exit_criteria.rs` | 4 | 0 | 0 |
| 144 | `alacer-testing` | `tests/m256_exit_criteria.rs` | 4 | 0 | 0 |
| 145 | `alacer-testing` | `tests/m257_exit_criteria.rs` | 4 | 0 | 0 |
| 146 | `alacer-testing` | `tests/m25_exit_criteria.rs` | 7 | 0 | 0 |
| 147 | `alacer-testing` | `tests/m262_exit_criteria.rs` | 4 | 0 | 0 |
| 148 | `alacer-testing` | `tests/m266_exit_criteria.rs` | 8 | 0 | 0 |
| 149 | `alacer-testing` | `tests/m26_exit_criteria.rs` | 9 | 0 | 0 |
| 150 | `alacer-testing` | `tests/m273_exit_criteria.rs` | 4 | 0 | 0 |
| 151 | `alacer-testing` | `tests/m274_exit_criteria.rs` | 4 | 0 | 0 |
| 152 | `alacer-testing` | `tests/m276_exit_criteria.rs` | 5 | 0 | 0 |
| 153 | `alacer-testing` | `tests/m277_exit_criteria.rs` | 5 | 0 | 0 |
| 154 | `alacer-testing` | `tests/m27_exit_criteria.rs` | 7 | 0 | 0 |
| 155 | `alacer-testing` | `tests/m280_exit_criteria.rs` | 7 | 0 | 0 |
| 156 | `alacer-testing` | `tests/m281_exit_criteria.rs` | 5 | 0 | 0 |
| 157 | `alacer-testing` | `tests/m283_exit_criteria.rs` | 3 | 0 | 0 |
| 158 | `alacer-testing` | `tests/m284_exit_criteria.rs` | 6 | 0 | 0 |
| 159 | `alacer-testing` | `tests/m285_exit_criteria.rs` | 9 | 0 | 0 |
| 160 | `alacer-testing` | `tests/m286_exit_criteria.rs` | 5 | 0 | 0 |
| 161 | `alacer-testing` | `tests/m287_exit_criteria.rs` | 5 | 0 | 0 |
| 162 | `alacer-testing` | `tests/m289_exit_criteria.rs` | 3 | 0 | 0 |
| 163 | `alacer-testing` | `tests/m28_exit_criteria.rs` | 7 | 0 | 0 |
| 164 | `alacer-testing` | `tests/m290_exit_criteria.rs` | 4 | 0 | 0 |
| 165 | `alacer-testing` | `tests/m291_exit_criteria.rs` | 5 | 0 | 0 |
| 166 | `alacer-testing` | `tests/m292_exit_criteria.rs` | 3 | 0 | 0 |
| 167 | `alacer-testing` | `tests/m293_exit_criteria.rs` | 5 | 0 | 0 |
| 168 | `alacer-testing` | `tests/m295_exit_criteria.rs` | 8 | 0 | 0 |
| 169 | `alacer-testing` | `tests/m29_exit_criteria.rs` | 5 | 0 | 0 |
| 170 | `alacer-testing` | `tests/m30_exit_criteria.rs` | 6 | 0 | 0 |
| 171 | `alacer-testing` | `tests/m31_exit_criteria.rs` | 4 | 0 | 0 |
| 172 | `alacer-testing` | `tests/m32_exit_criteria.rs` | 4 | 0 | 0 |
| 173 | `alacer-testing` | `tests/m33_exit_criteria.rs` | 5 | 0 | 0 |
| 174 | `alacer-testing` | `tests/m34_exit_criteria.rs` | 3 | 0 | 0 |
| 175 | `alacer-testing` | `tests/m35_exit_criteria.rs` | 6 | 0 | 0 |
| 176 | `alacer-testing` | `tests/m36_exit_criteria.rs` | 8 | 0 | 0 |
| 177 | `alacer-testing` | `tests/m37_exit_criteria.rs` | 8 | 0 | 0 |
| 178 | `alacer-testing` | `tests/m38_exit_criteria.rs` | 4 | 0 | 0 |
| 179 | `alacer-testing` | `tests/m39_exit_criteria.rs` | 6 | 0 | 0 |
| 180 | `alacer-testing` | `tests/m3_exit_criteria.rs` | 15 | 0 | 0 |
| 181 | `alacer-testing` | `tests/m40_exit_criteria.rs` | 7 | 0 | 0 |
| 182 | `alacer-testing` | `tests/m41_exit_criteria.rs` | 5 | 0 | 0 |
| 183 | `alacer-testing` | `tests/m42_exit_criteria.rs` | 8 | 0 | 0 |
| 184 | `alacer-testing` | `tests/m43_exit_criteria.rs` | 5 | 0 | 0 |
| 185 | `alacer-testing` | `tests/m44_exit_criteria.rs` | 5 | 0 | 0 |
| 186 | `alacer-testing` | `tests/m45_exit_criteria.rs` | 6 | 0 | 0 |
| 187 | `alacer-testing` | `tests/m46_exit_criteria.rs` | 7 | 0 | 0 |
| 188 | `alacer-testing` | `tests/m47_exit_criteria.rs` | 6 | 0 | 0 |
| 189 | `alacer-testing` | `tests/m48_exit_criteria.rs` | 7 | 0 | 0 |
| 190 | `alacer-testing` | `tests/m49_exit_criteria.rs` | 6 | 0 | 0 |
| 191 | `alacer-testing` | `tests/m4_exit_criteria.rs` | 9 | 0 | 0 |
| 192 | `alacer-testing` | `tests/m50_exit_criteria.rs` | 10 | 0 | 0 |
| 193 | `alacer-testing` | `tests/m51_exit_criteria.rs` | 6 | 0 | 0 |
| 194 | `alacer-testing` | `tests/m52_exit_criteria.rs` | 4 | 0 | 0 |
| 195 | `alacer-testing` | `tests/m53_exit_criteria.rs` | 6 | 0 | 0 |
| 196 | `alacer-testing` | `tests/m54_exit_criteria.rs` | 4 | 0 | 0 |
| 197 | `alacer-testing` | `tests/m55_exit_criteria.rs` | 6 | 0 | 0 |
| 198 | `alacer-testing` | `tests/m56_exit_criteria.rs` | 5 | 0 | 0 |
| 199 | `alacer-testing` | `tests/m57_exit_criteria.rs` | 4 | 0 | 0 |
| 200 | `alacer-testing` | `tests/m58_exit_criteria.rs` | 9 | 0 | 0 |
| 201 | `alacer-testing` | `tests/m59_exit_criteria.rs` | 3 | 0 | 0 |
| 202 | `alacer-testing` | `tests/m5_exit_criteria.rs` | 7 | 0 | 0 |
| 203 | `alacer-testing` | `tests/m60_exit_criteria.rs` | 7 | 0 | 0 |
| 204 | `alacer-testing` | `tests/m61_exit_criteria.rs` | 6 | 0 | 0 |
| 205 | `alacer-testing` | `tests/m62_exit_criteria.rs` | 9 | 0 | 0 |
| 206 | `alacer-testing` | `tests/m63_exit_criteria.rs` | 5 | 0 | 0 |
| 207 | `alacer-testing` | `tests/m64_exit_criteria.rs` | 4 | 0 | 0 |
| 208 | `alacer-testing` | `tests/m65_exit_criteria.rs` | 5 | 0 | 0 |
| 209 | `alacer-testing` | `tests/m66_exit_criteria.rs` | 5 | 0 | 0 |
| 210 | `alacer-testing` | `tests/m67_exit_criteria.rs` | 5 | 0 | 0 |
| 211 | `alacer-testing` | `tests/m68_exit_criteria.rs` | 6 | 0 | 0 |
| 212 | `alacer-testing` | `tests/m69_exit_criteria.rs` | 6 | 0 | 0 |
| 213 | `alacer-testing` | `tests/m6_exit_criteria.rs` | 13 | 0 | 0 |
| 214 | `alacer-testing` | `tests/m70_exit_criteria.rs` | 5 | 0 | 0 |
| 215 | `alacer-testing` | `tests/m71_exit_criteria.rs` | 4 | 0 | 0 |
| 216 | `alacer-testing` | `tests/m72_exit_criteria.rs` | 5 | 0 | 0 |
| 217 | `alacer-testing` | `tests/m73_exit_criteria.rs` | 7 | 0 | 0 |
| 218 | `alacer-testing` | `tests/m74_exit_criteria.rs` | 10 | 0 | 0 |
| 219 | `alacer-testing` | `tests/m75_exit_criteria.rs` | 10 | 0 | 0 |
| 220 | `alacer-testing` | `tests/m76_exit_criteria.rs` | 8 | 0 | 0 |
| 221 | `alacer-testing` | `tests/m77_exit_criteria.rs` | 6 | 0 | 0 |
| 222 | `alacer-testing` | `tests/m78_exit_criteria.rs` | 6 | 0 | 0 |
| 223 | `alacer-testing` | `tests/m79_exit_criteria.rs` | 6 | 0 | 0 |
| 224 | `alacer-testing` | `tests/m7_exit_criteria.rs` | 8 | 0 | 0 |
| 225 | `alacer-testing` | `tests/m80_exit_criteria.rs` | 4 | 0 | 0 |
| 226 | `alacer-testing` | `tests/m81_exit_criteria.rs` | 9 | 0 | 0 |
| 227 | `alacer-testing` | `tests/m82_exit_criteria.rs` | 4 | 0 | 0 |
| 228 | `alacer-testing` | `tests/m84_exit_criteria.rs` | 1 | 0 | 0 |
| 229 | `alacer-testing` | `tests/m85_exit_criteria.rs` | 3 | 0 | 0 |
| 230 | `alacer-testing` | `tests/m86_exit_criteria.rs` | 3 | 0 | 0 |
| 231 | `alacer-testing` | `tests/m87_exit_criteria.rs` | 3 | 0 | 0 |
| 232 | `alacer-testing` | `tests/m88_exit_criteria.rs` | 7 | 0 | 0 |
| 233 | `alacer-testing` | `tests/m89_exit_criteria.rs` | 8 | 0 | 0 |
| 234 | `alacer-testing` | `tests/m8_exit_criteria.rs` | 7 | 0 | 0 |
| 235 | `alacer-testing` | `tests/m90_exit_criteria.rs` | 7 | 0 | 0 |
| 236 | `alacer-testing` | `tests/m91_exit_criteria.rs` | 6 | 0 | 0 |
| 237 | `alacer-testing` | `tests/m92_exit_criteria.rs` | 6 | 0 | 0 |
| 238 | `alacer-testing` | `tests/m93_exit_criteria.rs` | 4 | 0 | 0 |
| 239 | `alacer-testing` | `tests/m94_exit_criteria.rs` | 6 | 0 | 0 |
| 240 | `alacer-testing` | `tests/m95_exit_criteria.rs` | 3 | 0 | 0 |
| 241 | `alacer-testing` | `tests/m96_exit_criteria.rs` | 4 | 0 | 0 |
| 242 | `alacer-testing` | `tests/m97_exit_criteria.rs` | 4 | 0 | 0 |
| 243 | `alacer-testing` | `tests/m98_exit_criteria.rs` | 4 | 0 | 0 |
| 244 | `alacer-testing` | `tests/m99_exit_criteria.rs` | 4 | 0 | 0 |
| 245 | `alacer-testing` | `tests/m9_exit_criteria.rs` | 6 | 0 | 0 |
| 246 | `alacer-testing` | `tests/partial_repaint_equivalence.rs` | 2 | 0 | 0 |
| 247 | `alacer-testing` | `tests/partial_repaint_fuzz.rs` | 4 | 0 | 0 |
| 248 | `alacer-testing` | `tests/text_scale_effect.rs` | 4 | 0 | 0 |
| 249 | `alacer-testing` | `tests/wgpu_equivalence_fuzz.rs` | 1 | 0 | 0 |
| 250 | `alacer-testing` | `tests/zero_alloc_interaction.rs` | 1 | 0 | 0 |
| 251 | `alacer-testing` | `tests/zero_alloc_warm_frame.rs` | 1 | 0 | 0 |
| 252 | `alacer-text` | `lib unittests` | 57 | 0 | 0 |
| 253 | `alacer-view` | `lib unittests` | 32 | 0 | 0 |
| 254 | `alacer-widgets` | `lib unittests` | 245 | 0 | 0 |
| 255 | `alacer-widgets` | `tests/image_pixels.rs` | 7 | 0 | 0 |
| 256 | `alacer` | `doc-tests (alacer)` | 1 | 0 | 2 |
| 257 | `alacer_a11y` | `doc-tests (alacer_a11y)` | 0 | 0 | 0 |
| 258 | `alacer_core` | `doc-tests (alacer_core)` | 8 | 0 | 0 |
| 259 | `alacer_inspect` | `doc-tests (alacer_inspect)` | 0 | 0 | 0 |
| 260 | `alacer_layout` | `doc-tests (alacer_layout)` | 0 | 0 | 0 |
| 261 | `alacer_macro` | `doc-tests (alacer_macro)` | 0 | 0 | 1 |
| 262 | `alacer_platform` | `doc-tests (alacer_platform)` | 2 | 0 | 0 |
| 263 | `alacer_render` | `doc-tests (alacer_render)` | 0 | 0 | 0 |
| 264 | `alacer_testing` | `doc-tests (alacer_testing)` | 0 | 0 | 0 |
| 265 | `alacer_text` | `doc-tests (alacer_text)` | 0 | 0 | 0 |
| 266 | `alacer_view` | `doc-tests (alacer_view)` | 0 | 0 | 0 |
| 267 | `alacer_widgets` | `doc-tests (alacer_widgets)` | 40 | 0 | 0 |

</details>

## Platform correctness

- **No hidden skips.** The workspace has no `#[ignore]` in a test file. The
  only OS-gated test blocks are in `crates/alacer-testing/tests/m38_exit_criteria.rs`:
  on macOS they take the Command-based branch (`cmd()` as the primary
  modifier, and the "Command never aliases the primary chord" check is the
  non-Apple-only assertion). On macOS the Apple branch runs; nothing is
  dropped.
- **Snapshots.** The blessed corpus is Linux-blessed. macOS compares under
  the 20% foreign-font-stack tolerance from M249 (ADR-0175), not the 2%
  Linux gate. The measured text-heavy residuals are recorded there.
- **Window/backend tests.** The platform, render and facade integration
  binaries run for real on this host; `--all-features` selects every backend
  the workspace declares.

## Remaining gaps

- `[H]` **VoiceOver live matrix** (M219): this suite is headless. No screen
  reader was driven, so live AT behaviour is unverified here.
- `[H]` **macOS IME live** (M218): marked text and candidate positioning need
  a human session on a Mac; the headless suite cannot exercise the IME
  server.
- `[HW]` **Apple Silicon perf rig** (M225): this run proves correctness, not
  W1–W5 or the §13.5 budgets. There is no `baselines-macos.json` yet.
- `[HW]` **Per-OS snapshot baselines** (M249/M225): macOS still compares
  against Linux-blessed pixels with 20% headroom, so a paint regression under
  that fraction can pass. A macOS-blessed corpus is the real fix.
- `[H]` **Applying the workflow change**: this milestone's working rules keep
  `.github/workflows/ci.yml` owner-edited, so the job below is the proposed
  replacement until it is applied; the full-suite run on this host is the
  evidence that it will be green.

## The CI job

Replaces the `macos-smoke` job in `.github/workflows/ci.yml`. macOS runners
ship Xcode's command-line tools; the workspace needs no extra system
packages, so there is no `linux-deps` equivalent to install.

```yaml
  macos:
    name: macos (full headless suite)
    runs-on: macos-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - uses: Swatinem/rust-cache@v2
      - name: Headless tests (full workspace, software backend)
        run: cargo test --workspace --all-features --no-fail-fast
      - name: doctests
        run: cargo test --workspace --doc
```
