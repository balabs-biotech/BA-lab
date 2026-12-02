# CultureOps Next

CultureOps Next is being rebuilt around a Rust domain core. This workspace is
intentionally separate from the legacy `batch-tracker/` application.

## Non-negotiable boundaries

- `crates/cultureops-core` owns deterministic business rules and domain invariants.
- The core has no UI, HTTP, database, Supabase or platform dependency.
- Persistence and identity remain external adapters; the existing Supabase
  project remains the shared backend unless an explicit architecture decision
  changes that.
- No production schema or data is changed by this workspace.
- UI work starts only after stable domain contracts exist.

## Build and test

From this directory:

```sh
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Architecture decisions

See [architecture decisions](docs/architecture-decisions.md) for the Rust-first boundary, execution-runtime decision, Supabase/local storage responsibilities, and planned domain modules.

## Initial domain slice

The first slice formalizes biological culture lineage: stable identifiers,
unique nodes, existing parents, no self-parenting, no cycles, and deterministic
ancestor/descendant traversal.
