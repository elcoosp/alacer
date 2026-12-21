# ADR-0240: M300 scope — hosted docs: the book on GitHub Pages, versioned per release

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M300
- **Inputs:** ADR-0214 (M290, the book split), `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `scripts/check_book_links.py`
- **Companion suite:** `crates/alacer-testing/tests/m300_exit_criteria.rs`
- **Companion gate:** `.github/workflows/book.yml`, `scripts/build_book.py`

## Context

M290 made `docs/book` a real mdBook and M291–M293 filled it in, but the
book was only ever built on a developer's machine: nothing published it, and
nothing kept an old release's book readable after the next one shipped. A
user who installed `alacer 0.29.0` should be able to read the 0.29.0 book,
not the 0.31.0 one. The roadmap's exit gate for the row is simply **CI
deploy green**.

The deploy also has a hard constraint from the repository owner: Pages is
served through the modern **GitHub Actions** source (`actions/deploy-pages`),
not a `gh-pages` branch. That flow uploads one artifact and replaces the
whole site on every deploy, so "versioned" cannot mean "leave the previous
deploy in place" unless the new artifact contains every version.

## Decision

### A separate workflow file

`.github/workflows/book.yml` is its own pipeline, beside `ci.yml`, for the
reason the panic-budget job is: the row is a **new pipeline**, not a new
check inside the existing one. `ci.yml` is untouched, so a book failure can
never take the test matrix down with it, and the Pages permissions live only
where they are needed.

### The deploy flow

```text
push to main / tag v* / workflow_dispatch
  build job
    checkout (fetch-depth: 0 -- every release tag is rebuilt)
    install mdBook 0.5.4 (pinned: the version M290 verified the book with)
    python3 scripts/check_book_links.py --links-only
    python3 scripts/build_book.py --out _site --tags
    actions/upload-pages-artifact  (path: _site)
  deploy job (needs: build)
    permissions: pages: write, id-token: write
    environment: github-pages
    actions/deploy-pages
```

The top-level permission is `contents: read`; the write permissions are
scoped to the deploy job alone. `concurrency: pages` with
`cancel-in-progress: false` keeps one deployment in flight at a time.

### The versioning scheme

The site is never served at the root. The layout is:

```text
_site/
├── index.html                 redirect -> book/latest/
└── book/
    ├── index.html             versions index, newest first
    ├── latest/index.html      redirect -> ../<newest>/
    ├── 0.29.0/                one mdBook build per release
    └── 0.30.0/
```

So a version is always addressable as
`https://elcoosp.github.io/alacer/book/<version>/`, and
`/book/latest/` is a meta-refresh redirect (with a canonical link and a
readable fallback) to the newest one.

The version is **derived**, never written in the workflow:

- `GITHUB_REF_TYPE=tag` (`v0.29.0`) → `0.29.0` (`GITHUB_REF_NAME`, `v`
  stripped);
- otherwise → `[workspace.package] version` from `Cargo.toml`.

`scripts/build_book.py --tags` also rebuilds every release tag whose tree
contains `docs/book/book.toml`, so each artifact is a complete site and
does not depend on what the previous deployment left behind. A tag that
fails to build (an old mdBook layout, a moved asset) is reported and
skipped; a failure of the version being released is fatal. Tags from before
the book existed are filtered out by the `book.toml` probe.

### The one-time owner ask `[H]`

The repository owner must enable Pages once:

> **Settings → Pages → Source: GitHub Actions.**

Nothing else is required: the workflow's `github-pages` environment is
created by the first deployment. Until that setting is on, the deploy job
fails at `actions/deploy-pages` even though the site artifact is correct.

## Consequences

- Every release keeps a permanent, linkable book at its own version path;
  the newest is always at `/book/latest/`.
- The workflow is self-contained: it reads git tags, not a mutable branch or
  a previous deployment, so a deploy can be reproduced from any checkout
  with full history.
- The versioned site is verified locally (`mdbook build` + the layout
  checks in the m300 suite and in `scripts/build_book.py`), but **the live
  deploy is UNVERIFIED**: it cannot run off GitHub, and it needs the owner
  ask above. It must not be recorded as green until the first real
  deployment succeeds.
- **Not done here.** No PR preview deployments, no per-version search
  isolation beyond what mdBook emits, no custom domain, and no change to
  `ci.yml`, the roadmap ratchet, or the status/claims ledgers.
