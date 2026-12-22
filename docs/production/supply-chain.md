# Supply chain (M198, ADR-0263)

Three gates look at the dependency graph from three angles:

| Gate | Tool | Question |
| --- | --- | --- |
| Vulnerabilities & bans | `cargo-audit`, `cargo-deny` (G19, ADR-0171) | is a known-bad version in the tree? |
| Licenses & sources | `cargo-deny` (M202, ADR-0264) | may we ship it, and under which license? |
| **Audits** | `cargo-vet` (G21, this ADR) | has anyone we trust actually *reviewed* the code? |

`cargo-deny` answers policy; `cargo-vet` answers trust.

## The store

`supply-chain/` holds the state:

- `config.toml` - the trusted imports and the **exemptions** (the temporary
  debt: a crate nobody has audited yet).
- `audits.toml` - our own audits (`cargo vet certify` writes here).
- `imports.lock` - the fetched audits from the trusted organisations.

## Trust roots

The imports are Mozilla, Google and the Bytecode Alliance
(`bytecodealliance`): three organisations that publish audits for the
crates the Rust ecosystem leans on. An import is not blanket trust - an
audit counts only when its criteria meet what we require for that crate.

## Criteria

- `safe-to-deploy` - the default requirement: memory-safe and sound for a
  shipped dependency.
- `safe-to-run` - the weaker criterion for build/test-only dependencies.

## Certifying a new dependency

1. `cargo vet` fails and names the crate.
2. Read it: `cargo vet inspect <crate> <version>` (the diff against a known
   version: `cargo vet diff <crate> <old> <new>`).
3. Write the audit: `cargo vet certify <crate> <version>` (the question set
   is the criteria), or add an exemption with `cargo vet regenerate exemptions`
   if the crate is only in the build graph for now.
4. Commit `supply-chain/` with the change that added the dependency.

## The exemption policy

An exemption is reviewed debt, not a pass: it is scoped to one exact
version, must be pruned when an import or an audit covers the crate
(`cargo vet prune`), and is revisited every dependency bump. The count is
recorded in the exit suite and may only shrink.

## CI

```yaml
  vet:
    name: supply chain audits (G21, M198)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - name: Install cargo-vet
        run: cargo install cargo-vet --locked
      - name: Vet the dependency graph
        run: cargo vet --locked
```
