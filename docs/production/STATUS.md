# Production status

Append-only handoff log for the ratchet (`docs/roadmap-production.toml`).
One line per landed row, in the format of `docs/roadmap-production.md` §4:

    M157 done <sha> corpus=208 adr=ADR-0162 note="..."

New lines go at the bottom; never rewrite an old line.

M157 done 384c22f corpus=208 adr=ADR-0162 note="claims register: 71 README claims mapped to evidence or a labelled reason, every README section covered, check_claims.py + unit suite in CI"
M158 done 384c22f corpus=208 adr=ADR-0163 note="ratchet: all 165 roadmap rows seeded, check_ratchet.py (G12) + tamper suite + CI job, STATUS.md seeded"
