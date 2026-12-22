# Publishing (M193–M196)

The twelve crates publish as one family, in dependency order, at one
version (`[workspace.package] version`). The metadata gate for that is
`scripts/check_metadata.py` (every crate inherits license/authors/
repository/keywords/categories/readme, carries a description and documents
every feature on docs.rs).

## The crate names

| Crate | Layer |
| --- | --- |
| `alacer` | facade |
| `alacer-core` | foundation |
| `alacer-macro` | foundation |
| `alacer-view` | foundation |
| `alacer-layout` | surface |
| `alacer-text` | surface |
| `alacer-render` | surface |
| `alacer-a11y` | surface |
| `alacer-widgets` | widgets |
| `alacer-platform` | platform |
| `alacer-inspect` | devtools |
| `alacer-testing` | harness |

## Name reservation is a human step `[H]`

Nothing in this repository can claim a name on crates.io. Check
availability with `cargo search <name>` (the registry answers), and the
owner claims each name by publishing the first version (M194/M195).

## The publish order

`scripts/check_publish.py` computes the DAG order from the manifests and
packages each crate in turn (its own topological sort, the staging plan and
the verification build). The release pipeline (M194) runs it; the first
real cut (M195) is a human-authorized step with the registry token.
