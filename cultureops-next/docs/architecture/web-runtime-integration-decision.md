# CultureOps Next — Web runtime integration decision

**Status:** Proposed, not implemented  
**Date:** 2026-12-25  
**Base:** `cultureops-next/rust-first`  
**Scope:** Mycology and Laboratory web clients on GitHub Pages

## Decision summary

Keep one Rust business/domain model for the three CultureOps products, but introduce a browser-specific runtime boundary. Do not make the static HTML pages pretend to persist records, and do not try to link the Android C/JNI bridge into a browser.

The browser client should call a dedicated WebAssembly facade for deterministic domain/application operations and use browser-native persistence through an IndexedDB adapter. Native Android continues to use the existing JNI/C ABI and private SQLite database. The shared domain contracts must not depend on either storage technology.

This is an architecture proposal. No WebAssembly runtime, IndexedDB adapter, Mycology persistence, or Laboratory workflow is claimed to exist yet.

## Evidence from the current repository

1. `cultureops-next/apps/web/mycology/index.html` and `laboratory/index.html` are static HTML documents. They contain navigation anchors and presentation content, but no application JavaScript entry point or Rust/WASM loader.
2. `cultureops-next/crates/cultureops-product-bridge` exposes a C ABI and Android JNI functions. Its public API is not a browser/WASM interface.
3. `cultureops-next/crates/cultureops-storage-sqlite/Cargo.toml` has runtime dependencies on `cultureops-laboratory`, `cultureops-green-tech`, `cultureops-application`, and `cultureops-core`. `cultureops-mycology` is currently only a dev-dependency.
4. `cultureops-mycology` already owns validated biological catalogue and lineage primitives (species, strains, cultures, parent/descendant relationships), but the inspected tree does not show a production persistence adapter for those records.
5. `cultureops-laboratory` owns contracts for measurements, experiments, protocols, equipment, materials, and production records. The existence of domain contracts is not proof that a web workflow is connected to storage.
6. `cultureops-product-config` and `cultureops-product-runtime` define independent Mycology, Laboratory, and GreenTech identities/capability policies. Preserve this separation at the browser boundary.

## Target architecture

```text
Mycology Web UI                 Laboratory Web UI
      |                                |
      +------ shared browser host -----+
                     |
           Supabase JS session
           (host owns token lifecycle)
                     |
             CultureOps WASM API
        (typed commands/results; JSON boundary)
                     |
          domain/application use cases
             /                 \
     Mycology domain       Laboratory domain
             \                 /
             shared kernel + neutral contracts
                     |
             storage port boundary
                /           \
          IndexedDB        HTTP sync client
          (browser)        (future server API)

Android apps:
  Kotlin shell -> JNI/C ABI -> Rust runtime -> private SQLite
```

The browser and Android clients share domain rules and versioned payload contracts, not the same physical storage adapter.

## Boundary and security rules

- Do not compile `cultureops-storage-sqlite` into the browser/WASM target. It uses `rusqlite` and is the native local-storage adapter.
- Do not expose the JNI/C ABI as the browser interface. Add a separate, narrow WASM facade with explicit, versioned commands and results.
- Keep the WASM facade free of UI rendering, Supabase secrets, service-role keys, and direct authorization decisions.
- The browser may hold a user session through the existing public Supabase client configuration. It must never send a caller-chosen `organization_id` as proof of access.
- Derive organization scope only from a server-verified session/membership. The current kernel documentation explicitly says that an `ApplicationContext` is not itself an authorization grant.
- Keep authentication/session handling in a host adapter. Do not persist access tokens in IndexedDB as application records.
- IndexedDB records must be scoped by a verified tenant/user context and use schema versions. Never use browser storage isolation as a replacement for server-side RLS.
- The sync queue must reuse the existing canonical payload, digest, idempotency, lease, and acknowledgement contracts. Do not invent a second sync format for Web clients.
- Until the server sync endpoint exists and passes tenant-isolation tests, label browser data as local-only and do not show a false “synchronized” state.

## First vertical slice: Mycology

Build one complete workflow before filling every dashboard card.

**User outcome:** a signed-in operator can create and consult a species, a strain linked to that species, and a culture lineage; reload the page and find the same records in that user's local browser database.

Implementation order:

1. Define a Mycology application/repository contract without importing SQLite, IndexedDB, DOM, or Supabase SDKs into the domain crate.
2. Add domain/application tests for valid creation, duplicate identifiers, unknown species references, invalid parent references, self-parenting, cycles, and stable lineage traversal. Reuse the validation already present in `cultureops-mycology`; do not duplicate it in JavaScript.
3. Add a SQLite implementation for native clients and an IndexedDB implementation for Web clients behind the same persistence contract. The IndexedDB adapter must have explicit upgrade/version handling and transaction-level atomicity.
4. Add a WASM facade that accepts typed/versioned commands and returns typed/versioned results. Validate input at the boundary and map domain errors to stable machine-readable error codes.
5. Add a minimal Mycology page workflow: list species/strains/cultures, create species, create strain, create a culture with an optional parent, and display lineage. Include loading, empty, validation, persistence, and failure states.
6. Add Playwright browser tests for create → reload → read, invalid relationship rejection, and tenant/user isolation at the adapter/API boundary.
7. Keep the UI in the existing BA Labs visual identity and preserve the independent Mycology product profile.

## Second vertical slice: Laboratory

Only after the Mycology slice has passed:

1. Start with sample registration and provenance, then attach a measurement with variable code, value, unit, timestamp, method, and optional instrument.
2. Add protocol version selection and an execution record as a separate follow-up; do not conflate protocol definition with a completed execution.
3. Keep measurement subject references opaque and versioned. Cross-domain biological resolution belongs in the application layer, not in Laboratory domain types.
4. Test measurement validation, chronological stable ordering, sample lineage, and persisted read-after-reload.

## Delivery gates

| Gate | Required evidence | Do not claim before it passes |
|---|---|---|
| WASM build | CI compiles the dedicated WASM facade for the pinned target/toolchain | “Rust runs in the browser” |
| Persistence | IndexedDB create/read/update tests and upgrade tests pass | “Web offline storage works” |
| Mycology slice | Browser create → reload → read and invalid-lineage tests pass | “Mycology MVP is functional” |
| Laboratory slice | Sample/measurement browser workflow and persistence tests pass | “Laboratory MVP is functional” |
| Sync | Server endpoint, idempotency, replay, retry, tenant RLS, and conflict tests pass | “Cross-device synchronization works” |
| Release | GitHub Pages artifact contains all three app routes and smoke tests pass | “Published and usable” |

## Explicit non-goals for this first slice

- No new AI prompt system or embedded LLM.
- No new Supabase service-role key in the browser.
- No claim of cross-device synchronization.
- No media uploads or large binary blobs in IndexedDB.
- No rewrite of the GreenTech application while the Mycology persistence boundary is being established.
- No broad redesign of the domain model merely to fit a form.

## Acceptance checklist

- [ ] A browser-specific WASM API exists and is versioned.
- [ ] Native SQLite remains outside the WASM dependency graph.
- [ ] Mycology persistence has native and browser adapters behind one contract.
- [ ] The browser UI calls the real application workflow, not a mock or local component-only array.
- [ ] Reload proves persistence.
- [ ] Server authorization and RLS remain authoritative.
- [ ] CI runs focused Rust tests, WASM build, IndexedDB tests, and browser E2E.
- [ ] No UI reports server synchronization until a real server acknowledgement is received.
