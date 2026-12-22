# FAQ & troubleshooting

The full list lives in the repository: [docs/production/faq.md](https://github.com/elcoosp/alacer/blob/main/docs/production/faq.md).

The short answers:

- **No GPU?** `ALACER_SOFTWARE=1`.
- **No display?** The headless harness needs none: `cargo test --workspace`.
- **A snapshot fails?** The corpus is Linux-blessed; foreign OSes get a
  documented tolerance, and `ALACER_BLESS=1` re-blesses after review.
- **The inspector refuses to connect?** Browser origins need an allowlist
  (and the token, if set); the server's own page is allowed.
- **MSRV?** Rust 1.99, edition 2024.
