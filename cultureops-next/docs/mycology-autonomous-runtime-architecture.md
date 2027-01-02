# Architecture decision: autonomous Mycology runtime

**Status:** Accepted direction for implementation planning; no runtime behavior changed by this document.  
**Branch:** `refactor/mycology-autonomous-runtime`  
**Baseline:** Mycology PR #517 head `e8da9c2899be1b6f002d377b3c1db215084cb007`

## Decision

Mycology, Laboratory, and GreenTech are independent applications. Each owns its domain model, application use cases, local persistence composition, synchronization policy, user interface, and release lifecycle.

Shared infrastructure is permitted only where it has a concrete cross-product purpose. It must not make one product's business runtime a dependency of another product.

GreenTech is treated as a working product and is out of scope for this refactor. No GreenTech behavior, UI, storage, or deployment configuration is to be changed.

Environmental and satellite observations are a separate cross-product data service. Applications may consume its qualified observations through a narrow read contract and may choose not to display them. This service does not make the applications share a business engine.

## Verified baseline

Inspection of the current Mycology PR and Rust workspace found:

- `cultureops-mycology` is already a clean domain crate. Its manifest depends only on `cultureops-kernel`; its source explicitly excludes Laboratory, storage, application, network, and GreenTech dependencies.
- `cultureops-core` is a broad compatibility/facade crate. It re-exports Mycology, GreenTech, and Laboratory types and owns generic application ports and synchronization contracts.
- `cultureops-sync-runtime` depends on `cultureops-core` and provides a generic synchronous outbox worker policy.
- `cultureops-storage-sqlite` depends on `cultureops-core`, `cultureops-laboratory`, `cultureops-application`, and `cultureops-green-tech`; it is therefore not a Mycology-only adapter.
- `cultureops-product-bridge` retains the product-profile/capability ABI, shared session authentication, and SQLite initialization. The Mycology-specific sync worker has been moved to a dedicated crate; the shared bridge no longer imports `run_one_mycology_cultivation_sync_worker`. Its remaining SQLite dependency is still broad and is not yet a Mycology/Laboratory/GreenTech-independent storage boundary.
- `cultureops-product-runtime` already enforces product capability boundaries, but this policy does not by itself make the native runtime composition independent.
- Environmental and satellite functionality already exists in `cultureops-application-runtime`, `cultureops-green-tech`, `cultureops-storage-sqlite`, and `cultureops-supabase-adapter`. It must be inventoried and extracted/re-exposed carefully; do not rebuild NASA POWER or Sentinel-2 integrations.

## Target boundaries

### Mycology application

Mycology should own a dedicated composition/runtime boundary that wires:
- Mycology domain and cultivation-cycle use cases;
- Mycology local persistence and its durable outbox transaction;
- Mycology authentication/session integration;
- Mycology-specific Supabase transport/RPC and sync worker;
- Mycology platform bridge and UI.

It may depend on neutral kernel primitives and explicitly selected shared infrastructure. It must not depend on Laboratory or GreenTech domain crates, nor require their storage schemas or application services.

### Laboratory application

Laboratory will receive its own runtime/composition boundary when its application work begins. It will own laboratory protocols, measurements, batches, quality records, local persistence, and sync policy. It may consume environmental observations for risk warnings, but it will not inherit Mycology's worker or business model.

### GreenTech application

No refactor is authorized in this workstream. Preserve its current behavior and deployment. Any future environmental-service extraction must be backward-compatible and must not require a GreenTech migration merely to make Mycology or Laboratory independent.

### Environmental data service

Treat NASA POWER, Sentinel-2, and future environmental providers as a distinct data capability:
- provider adapters and ingestion/refresh scheduling;
- provenance, timestamps, spatial resolution, quality flags, and cache freshness;
- normalized, read-only observation contract for consuming applications;
- application-owned interpretation and alert thresholds.

A satellite-derived or regional weather estimate must never be presented as a direct indoor laboratory measurement. Labo alerts must distinguish forecast/remote estimate from local sensor readings and manual measurements.

## Additional call-site findings (Android and product bridge)

The Android shell confirms that the coupling is not only inside Rust:

- Mycology, Laboratory, and GreenTech all depend on the Android `:shared-shell` module.
- `:shared-shell` contains generic product-shell/session UI as well as Mycology-specific `AndroidMycologySyncFactory`, `MycologySyncRunner`, and `NativeProductBridge`.
- `NativeProductBridge` loads `cultureops_product_bridge` and exposes shared product-profile/capability/session/storage functions only. Mycology now has a separate `MycologyNativeBridge` Kotlin object and loads `cultureops_mycology_bridge` from its own app module.
- The Rust JNI exports are named for the exact Kotlin class `com.balabs.cultureops.shared.NativeProductBridge`; moving the Kotlin declaration without changing the Rust JNI symbol (or introducing a registered JNI binding) would break native calls. The product-profile/session JNI entry points should remain stable during the first extraction.
- Mycology's `MainActivity` composes the Mycology worker from `:shared-shell`.
- Laboratory's current `MainActivity` only renders the generic product shell; its Gradle module nevertheless includes the entire `:shared-shell` module.
- GreenTech also depends on `:shared-shell`; it has its own Kotlin environmental readers and is explicitly excluded from this workstream.

This means the efficient Android split is not to duplicate all shared code. Keep genuinely neutral product-shell and session primitives shared, but move the Mycology worker/factory and Mycology-specific JNI entry point into a Mycology-owned Android/Rust boundary. Laboratory should not load or package a native library merely because it contains Mycology synchronization symbols.

The product-profile and capability ABI can remain stable while this split is made. First verify actual JNI exports, Gradle native packaging, and all call sites; then extract behind characterization tests.

## Implementation progress on this branch

The first low-risk extraction has now been applied to the Android/Kotlin layer:

- `MycologySyncRunner`, `MycologySyncResult`, and `AndroidMycologySyncFactory` now live under `apps/android/app/mycology`, not `:shared-shell`.
- Mycology owns a narrow `MycologySessionPort`; an Android adapter translates the shared authentication/session capability into that product-owned contract.
- Mycology sync contract tests moved from `:shared-shell` to the Mycology app module and use a fake Mycology session port. They no longer need to construct internal shared-shell session implementation types.
- The Android product-shell boundary check now asserts that Mycology sync orchestration, its factory, and its tests remain inside the Mycology module.
- The shared shell still supplies session/authentication primitives and the generic native JNI wrapper. The Mycology worker now has a dedicated Rust crate, `cultureops-mycology-android-bridge`, with a JNI export matching `com.balabs.cultureops.mycology.MycologyNativeBridge`. The Android native build script builds both libraries and stages the Mycology library only under the Mycology app module's `src/main/jniLibs`.
- No GreenTech files or behavior were changed. No Laboratory behavior was changed.

This is an incremental boundary extraction. The Mycology sync orchestration and JNI composition now live in the Mycology Android module and a dedicated Rust crate. The generic product bridge no longer composes the Mycology worker. The shared session/authentication and SQLite adapters remain shared, and `cultureops-storage-sqlite` still has multi-domain dependencies; those are separate later boundaries.

## Validation status

- Source and Gradle dependency declarations were inspected.
- The new Mycology test location and ownership assertions were committed.
- The earlier Android extraction and JVM JSON dependency correction passed the CI workflows on commit `85be1e87dd373573a678af6a8dde164abb56ffa3`. The dedicated native bridge changes are newer and have not yet been validated by a completed CI run; do not treat them as compiled or tested until the current branch head passes.
- Next validation must include Kotlin compilation, Mycology unit tests, all three Android app builds, Rust workspace tests, and the existing domain-boundary checks.

## Migration sequence

1. **Characterize and protect:** record current Mycology behavior and tests; identify every production caller of the product bridge and sync runtime.
2. **Extract Mycology composition:** completed for the Android sync runner/factory and native JNI worker. The dedicated Mycology Rust bridge and app-scoped native library are in place pending CI validation.
3. **Remove reverse coupling:** the generic product bridge no longer imports the Mycology worker. Its shared session authentication and SQLite dependencies remain; further reduction requires a separate contract review.
4. **Storage boundary:** split Mycology persistence from the multi-domain SQLite adapter only when tests prove transaction/outbox atomicity, tenant scoping, migration compatibility, and recovery behavior. Do not replace durable synchronous semantics with a memory cache or delayed IndexedDB flush.
5. **Browser separately:** choose and validate browser persistence/worker architecture for Mycology without forcing Android to adopt a browser-specific abstraction.
6. **Laboratory independently:** implement its own runtime and storage after Mycology's boundary is stable.
7. **Environmental service:** expose existing environmental/satellite observations through a narrow shared read service without coupling its provider implementation to the three product engines.

## Non-goals and guardrails

- Do not modify GreenTech functionality or UI.
- Do not merge Mycology and Laboratory domain models.
- Do not create a universal business engine.
- Do not rewrite the whole Rust workspace in one migration.
- Do not change database schemas or production Supabase data without a separately reviewed migration.
- Do not claim browser offline sync, real-device validation, or deployment until those checks actually pass.
- Preserve append-only event history, atomic register + outbox commits, claim-before-send, durable acknowledgement, retry/recovery semantics, tenant isolation, and server-side authorization.
- Keep privacy-by-design requirements: data minimization, explicit retention/deletion rules, no analytics or non-essential tracking by default, and transparent handling of provider/data-transfer locations.

## Acceptance criteria for the Mycology extraction

- Mycology runtime builds and tests without depending on Laboratory or GreenTech domain crates.
- Mycology can be built and tested as an application boundary without invoking a universal product bridge.
- Android Mycology login, local cultivation-cycle workflows, manual sync, and scheduled sync retain existing behavior.
- Outbox claim is durably committed before network dispatch; acknowledgement/retry/conflict state is durably committed afterward.
- User/organization scoping and server-side authorization remain enforced.
- Existing Mycology SQL contract tests and migration replay remain green.
- No GreenTech files or behavior are changed by the extraction.
- Browser capabilities are reported separately from native capabilities; no browser persistence/sync claim without real browser tests.

## Immediate next engineering task

Validate the dedicated native bridge crate and Android packaging in CI, then address the remaining multi-domain SQLite adapter coupling with storage/outbox characterization tests before changing any persistence boundary.


## Storage boundary inspection — 2026-12-30

The dedicated Mycology Android bridge and all three Android application builds have now passed the CI run on commit `c92ad8a2b316f23082b544698b76fea8073b023b` (workflow run 52778248374, conclusion: success). The run also completed the Android session/data-boundary tests and published the three debug APK artifacts. This is CI artifact generation, not a production deployment or a real-device acceptance claim.

A source inspection of `cultureops-storage-sqlite` confirms that the Mycology adapter is currently coupled to the shared transaction implementation in two ways:

- `mycology_cultivation_store.rs` implements `MycologyCultivationRegisterPort<SqliteTransaction>` directly for `SqliteLocalStore`.
- Saving the cultivation register enqueues newly appended domain events through `OfflineSyncQueuePort` using the same `SqliteTransaction`. The register write and outbox enqueue therefore share one transaction boundary.

The transaction object owns a rusqlite connection plus the authenticated user and organization scope. Its fields are private to the storage crate. A separate Mycology storage crate cannot safely recreate this behavior by opening another connection or by writing directly to the generic record table: doing so would split the atomic register/outbox commit or bypass the transaction's scope enforcement.

### Safe extraction sequence

1. Keep the existing adapter as the behavioral reference; do not move the Mycology module or change its schema in isolation.
2. Introduce a deliberately small public transaction/storage contract for product-owned adapters. It must expose scoped record operations and a transaction-scoped outbox enqueue operation without exposing raw SQL connections or allowing callers to select arbitrary tenant IDs.
3. Add characterization tests for: scope mismatch rejection; append-only event history; register + outbox atomic rollback; stable idempotency keys; reopen/recovery of pending operations; and claim/ack/retry/conflict durability.
4. Implement the Mycology-owned SQLite adapter against that contract and move the Mycology domain dependency out of the generic multi-domain SQLite crate.
5. Switch only the Mycology bridge to the new adapter, then remove the Mycology dependency/module from the generic adapter once all callers and tests are gone.
6. Keep the shared transaction/outbox implementation as narrow infrastructure only if Laboratory or other product adapters still need it. Do not create a second SQLite schema-version authority or duplicate the outbox state machine.

### Current verified state

- CI run `52778248374` on `c92ad8a2b316f23082b544698b76fea8073b023b`: success.
- Mycology JNI compilation and Mycology Android build: passed.
- Laboratory and GreenTech Android builds: passed; GreenTech source and behavior remain untouched.
- Android session/data-boundary tests: passed.
- The storage extraction itself has **not** been implemented yet. The next code change must first add tests/contracts for the transaction boundary above; no claim of independent Mycology SQLite persistence should be made until those tests pass.


### Rust ownership constraint and extraction choice

A follow-up API review identified an important Rust constraint: `MycologyCultivationRegisterPort` is defined in `cultureops-core`, while `SqliteLocalStore` and `SqliteTransaction` are both currently defined in `cultureops-storage-sqlite`. A new crate cannot implement that foreign trait directly for those two foreign types (orphan rule). Simply moving the existing `impl` into a new crate will not compile.

The extraction must therefore choose one of two explicit ownership designs:

- **Preferred first seam — product-owned adapter wrapper:** define a local `MycologySqliteStore` newtype in the Mycology storage crate around the shared SQLite transaction provider. Implement the Mycology persistence port for that local type and delegate only the transaction-scoped primitives it needs. The wrapper must not open a second connection or accept caller-supplied tenant identifiers. This removes Mycology serialization/domain persistence from the generic crate while retaining one transaction and schema owner.
- **Later seam — shared SQLite infrastructure crate:** move the transaction provider and schema/outbox machinery into a neutral infrastructure crate, then let product adapters depend on it. This is a larger extraction and should follow, not precede, the wrapper characterization tests.

A wrapper that merely delegates `MycologyCultivationRegisterPort` to the existing implementation in `cultureops-storage-sqlite` is **not an extraction**: it leaves the serializer, domain dependency, and Mycology SQL behavior in the generic crate. Do not count that as progress toward product autonomy.

The actual first seam should be a product-owned crate (for example, `cultureops-mycology-storage-sqlite`) that owns the cultivation-register codec and the `MycologyCultivationRegisterPort` implementation for a local newtype. It may depend on the shared SQLite infrastructure crate for `SqliteLocalStore` / `SqliteTransaction`, but must use only public transaction-scoped operations such as scoped record reads/writes and the existing outbox enqueue port. The sync worker can continue receiving the shared store for its local-unit-of-work and queue ports, while receiving the Mycology adapter separately for its cultivation-register port; all three must operate on the same `SqliteTransaction` instance. This avoids both the orphan-rule violation and a second connection.

The move is safe only after the new crate has characterization tests proving: (a) transaction scope mismatch is rejected; (b) event history is append-only; (c) a failed outbox enqueue rolls back the register write; (d) operation IDs remain stable and collision-safe; and (e) close/reopen preserves the register and pending outbox state. Then remove `mycology_cultivation_store.rs` and the `cultureops-mycology` dependency from the generic SQLite crate. Keep claim/ack/retry/conflict lifecycle tests in the shared outbox adapter; do not duplicate that state machine in the Mycology crate.

The current bridge still imports `cultureops_storage_sqlite::SqliteLocalStore`, and the existing Mycology adapter remains in the generic storage crate. No wrapper, new storage crate, or persistence extraction has been implemented. This is the corrected implementation plan, not a completed extraction.


## Implementation status update — 2026-12-30 (branch head `dda859c0a32dcb78aa38ec312fe93160052f3900`)

The implementation has progressed beyond the earlier pending-validation notes above. The following changes are now present on the branch:

- `cultureops-mycology-storage-sqlite` owns the Mycology cultivation-register codec and implements `MycologyCultivationRegisterPort` through a product-owned wrapper.
- The wrapper uses the caller's existing `SqliteTransaction`; it does not open another connection or choose tenant scope.
- The Mycology Android bridge passes the wrapper as the persistence port while the shared SQLite store remains the unit-of-work and durable outbox provider.
- The Mycology adapter and its `cultureops-mycology` dependency have been removed from `cultureops-storage-sqlite`.
- The Rust sync-worker generic seam now accepts a separate persistence port, so the worker no longer requires the generic store itself to implement the Mycology register port.
- Append-only validation now rejects cycle deletion, event-history truncation, and changes to a cycle's culture/material identity. The decoder rejects non-chronological event history.

### Latest CI evidence

At branch head `dda859c0a32dcb78aa38ec312fe93160052f3900`, the following workflows completed successfully:

- CI run `52850994042`: all 17 jobs passed, including Mycology Android, Rust stable, Rust 1.88, authenticated E2E, browser smoke/regression, Supabase migrations/replay, firmware, and repository checks.
- Rust core run `52850990837`: passed.
- GreenTech Android run `52850887254`: passed.

This is CI validation, not a production deployment or a physical-device acceptance test. PR #519 remains open and unmerged. No deployment was performed.

### Remaining acceptance work

The extraction is compiling and its current tests pass, but the following storage-level characterization tests are still required before treating the persistence boundary as fully proven:

1. A real transaction-scope mismatch test against `MycologySqliteStore`.
2. A forced outbox-enqueue failure proving the register write and queued events roll back together.
3. A close/reopen test proving the cultivation register and pending outbox survive process restart.
4. Stable, collision-safe operation-ID tests for event identifiers with overlapping textual forms.
5. Verify the same transaction is used by register persistence and outbox enqueue in an integration-level test.

The shared outbox's claim/ack/retry/conflict durability remains the responsibility of `cultureops-storage-sqlite`; do not duplicate its state machine in the Mycology crate. GreenTech remains outside the refactor scope.


## Current implementation and validation status — 2026-12-31 (commit `a717919bcd1378c9279dd366e7dd6dee4a9510c4`)

This section supersedes earlier pending-validation statements in the historical notes above.

### Completed Mycology storage and Android boundaries

- Mycology owns its SQLite cultivation-register adapter in `cultureops-mycology-storage-sqlite`; the generic SQLite crate no longer imports the Mycology domain or contains the Mycology cultivation adapter.
- The product-owned adapter uses the caller's existing `SqliteTransaction` and the shared durable outbox. Register writes and event enqueue remain atomic; it does not open a second connection.
- Integration tests cover scope rejection, append-only event history, stable/collision-safe event operation IDs, close/reopen durability, and a forced mid-batch outbox enqueue failure that proves rollback of earlier register/outbox writes.
- Mycology owns its Android sync runner, session port adapter, factory, JNI declaration, and dedicated Rust Android bridge. The Mycology JNI library is built and packaged by the Mycology Android module; the shared shell retains only neutral authentication/session and product-shell capabilities.
- The native bridge uses 32 bytes from the operating-system secure random source for delivery-owner tokens and fails closed if secure entropy cannot be obtained. It does not fall back to predictable process/time identifiers.
- Periodic sync classifies transient native/auth/storage/session-validation failures for WorkManager retry, while permanent configuration/domain rejections complete without an endless retry loop.
- Shared sync lifecycle remains a single infrastructure implementation; Mycology does not duplicate the outbox state machine.

### Sync recovery guarantees reviewed

The shared runtime and core queue contract were inspected for process interruption and ambiguous storage commits:

- A delivery claim is persisted in its own transaction before transport is called.
- A live persisted lease blocks dispatch. An expired lease returns the operation through the normal FIFO scheduler, which still honors retry backoff and server retry deadlines.
- Recovery after an ambiguous claim commit reloads the exact scoped pending entry in a fresh transaction. It waits for a live lease, reevaluates only after expiry, and pauses when the row or attempt metadata is inconsistent.
- Recovery after an ambiguous acknowledgement commit reloads the durable phase. Only an acknowledged row is treated as complete locally; pending rows re-enter normal scheduling; missing, rejected, or conflicted rows pause for reconciliation.
- Ambiguous retry persistence is checked against the exact operation and durable retry deadline before the scheduler proceeds.
- Server idempotency remains essential: a client cannot guarantee that an HTTP request was physically delivered exactly once after a process crash or lost response. The guarantee is that the same operation ID and payload digest are retried safely and the server prevents duplicate application; a local lease prevents concurrent normal dispatch while it remains live.

### Latest CI evidence

For commit `a717919bcd1378c9279dd366e7dd6dee4a9510c4`, all four workflows completed successfully:

- CI run `52868178080`: all 17 jobs passed, including Rust stable, Rust 1.88, Mycology Android native build and JVM tests, GreenTech Android regression, authenticated E2E, browser smoke/regression, Supabase migration/replay, firmware, and repository checks.
- Modern Web Guidance Scan run `52868178087`: passed.
- CultureOps Rust Autoformat run `52868178153`: passed.
- GreenTech Android run `52868178092`: passed.

This is automated CI evidence only. It does not establish physical-device acceptance, production Supabase deployment, Play Store release, or production deployment. PR #519 remains a draft, open, and unmerged. PR #517 remains a separate dependency. No merge or deployment was performed.

### Remaining work

1. Complete real-device Android verification for Myco: sign-in/session restoration, offline data entry, process death during a pending lease, scheduled retry, and conflict visibility/resolution.
2. Review the UX and user workflows for Myco on the now-separated runtime, then implement its remaining screens and operational paths.
3. Build Labo as an independent application boundary after Myco's workflow is stable; do not introduce Myco or GreenTech business dependencies.
4. Keep GreenTech untouched. Any shared environmental-data service work must remain a separate, backward-compatible track.


## Offline local-workflow blocker discovered — 2026-12-31

The next UI audit exposed a prerequisite that must be solved before Mycology can be described as fully offline-capable:

- `SupabaseSessionCoordinator.restore()` clears the in-memory access token before attempting refresh.
- If refresh fails because the device is offline, it returns the singleton `SessionState.Offline`; it does not retain or expose the last server-validated user/organization identity.
- `SupabaseSessionOperationRunner.executeAuthenticated()` consequently returns `SessionUnavailable` because no access token is available.
- The Android refresh-token vault currently persists only the encrypted refresh token, not the last validated local scope.
- Mycology's cultivation persistence requires an `ApplicationContext` (user + organization + request ID) for every scoped transaction. The Android UI currently has no safe way to reconstruct that context after a process restart while offline.

Therefore the current implementation proves durable local storage and sync recovery, but it does **not yet prove offline-first data entry after an offline restart**. The UI's statement that local operations remain accessible while offline is ahead of the implemented session/context contract.

### Required next implementation

1. Add a separately typed, encrypted cache of the last server-validated user and organization identity to the Android session vault. Do not persist access tokens.
2. Preserve that cached identity on a transient refresh network failure, but clear it on explicit logout, rejected/revoked refresh, corrupt vault state, or a newly validated identity that replaces it.
3. Expose a product-owned local-operation context to Mycology without exposing the refresh token or granting network authorization. A cached identity is only a local partition key; every sync RPC must still authenticate and revalidate organization membership server-side.
4. Keep network-protected operations unavailable while offline. Do not let the cached identity authorize remote reads/writes or bypass server-side membership/role checks.
5. Add tests for offline restore with a cached identity, no cached identity, logout clearing it, revoked refresh clearing it, identity replacement, and tampered/corrupt encrypted context.
6. Only then connect the Mycology cycle UI to local commands and verify process-restart/offline-entry behavior.

This work should be implemented and tested before adding more forms to the Mycology UI. It is a shared session-infrastructure prerequisite, not a reason to merge the Mycology and Laboratory business runtimes.


## Offline identity cache implemented — 2026-12-31

The shared Android session layer now stores the last server-validated user/organization pair as a separate encrypted local identity record:

- The identity record is encrypted with AES-256-GCM using a dedicated Android Keystore alias, separate from the refresh-token key. Only ciphertext and IV are stored in app-private preferences.
- No access token is persisted. The refresh token remains in its existing encrypted vault.
- The identity is written only after server-side access-token validation succeeds.
- A transient refresh network failure retains the last validated local identity while leaving the in-memory access token empty.
- Explicit logout, a rejected/revoked refresh, invalid credentials, or a missing refresh token clears the cached identity.
- A newly validated identity replaces the previous local partition.
- Malformed, tampered, or undecryptable identity records are deleted and return no local scope.
- The session runner exposes the cached identity through a local-only callback. It does not expose a token or make authenticated network operations available.
- Mycology's home screen no longer claims that all local data is accessible merely because the device is offline; it reports whether a cached partition is recognized.

The coordinator tests cover offline restore with and without a cached identity, absence of a protected access token while offline, logout and revocation clearing, replacement after a newly validated sign-in, and scope-value validation.

### Remaining offline acceptance

This closes the identity-cache gap, but it does **not** by itself complete offline-first cultivation workflows. Mycology still needs a product-owned local command boundary that turns this validated local identity into a scoped Rust `ApplicationContext`, generates a fresh request ID, and invokes the Mycology SQLite adapter without requiring a network token. The cache must remain a local partition key only; all remote RPCs continue to require current server-validated authentication and organization membership.

The encrypted Android Keystore vault also still needs device/emulator acceptance testing, including key invalidation, corrupt preference records, and process restart. Automated JVM tests do not substitute for those platform tests.


### Additional local-scope guard

The coordinator does not expose a persisted identity merely because the encrypted record exists. It first requires a restore attempt with a stored refresh token that fails transiently at the network boundary, or a fresh successful server validation. This prevents local scope from being consumed before session restoration has established whether credentials are present or rejected. The offline coordinator test now checks that the identity is unavailable before restore and becomes available only after the transient offline result.


### Vault testability and corruption coverage

The encrypted local identity vault now has a platform-neutral implementation behind the Android Keystore/SharedPreferences adapter. Its JVM tests cover successful round-trip, decryption failure, malformed length-prefixed payloads, invalid empty user scope, and deletion of invalid records. The Android wrapper uses a dedicated AES-GCM key alias; the existing refresh-token vault continues using its original key alias and record keys.


### Transient validation outage after refresh rotation

A further session edge case is now handled explicitly. Supabase can successfully rotate a refresh token while the subsequent Auth/membership validation request is temporarily unavailable. Treating every validation error as a revoked session would erase a still-valid rotated refresh token and discard the last known local partition.

- Rust-auth transport failures and transient HTTP statuses (408, 425, 429, and 5xx) now map to a distinct unavailable validation result.
- After a successful refresh but transient validation outage, the newly rotated refresh token is persisted, network access remains locked, and a previously validated local identity is retained only on the restore path.
- During a new password sign-in, a transient validation outage persists the returned refresh token for later revalidation but clears any previous user's local identity. This avoids exposing the wrong account's local partition.
- Permanent invalid-session, forbidden, or membership rejections still clear both refresh credentials and cached identity.
- Tests cover both refresh-restore and new-sign-in behavior, including the no-access-token invariant.


## Android operator UX audit — 2026-12-31 (PR #519 head `a486feff9a826dbd584455f462bd2666ba4cbdcd`)

This section records the current app screen as inspected at the PR head. It supersedes any earlier wording that could be read as saying the operator-facing Mycology workflow is complete.

### What is implemented in the current home screen

The Mycology `MainActivity` renders a single vertically scrolling native screen containing:
- sign-in and session-restore actions;
- create-cycle fields (cycle ID, culture ID, substrate reference);
- start-fruiting action;
- harvest fields (cycle ID, flush number, fresh weight);
- contamination report and quarantine action;
- close-cycle and abort-cycle actions;
- a local cycle list with event history;
- manual synchronization and logout;
- four section navigation entries.

The operation handlers validate required fields before calling the Mycology native bridge. Harvest input rejects non-positive, non-finite, or unparsable values. Successful local mutations refresh the local cycle list. These are functional paths, not yet a finished operator experience.

### Confirmed UX gaps

1. **The four section destinations are placeholders.** Mycology does not override `renderProductSection`; selecting Souches, Cultures, Substrats, or Récoltes therefore reaches the generic shared-shell “Parcours en préparation” screen. The section names must not be presented as completed modules.
2. **The command surface is one long form.** All operational commands are stacked on the home screen. There is no compact dashboard, section-specific workspace, or contextual action layout.
3. **Cycle IDs are repeatedly typed.** The operator must manually enter the same cycle identifier in separate fields for fruiting, harvest, contamination, closure, and abort. This creates avoidable transcription risk.
4. **Cycle history is plain text.** The list shows identifiers, status, culture, substrate, event count, last flush, and event history, but it is not a selectable cycle card/detail view.
5. **Sync feedback is transient.** Manual sync writes its outcome into the shared status text; there is no durable per-operation queue/conflict panel or explicit reconciliation workflow in this screen.
6. **Localization is incomplete.** The inspected screen strings are hard-coded in French. English, Arabic/RTL, and Amazigh language selection are not implemented in this screen.

### Recommended implementation order

1. Introduce a selectable cycle list and a cycle-detail state. Keep the existing Rust command boundary and local transaction semantics unchanged.
2. Replace repeated free-text cycle IDs with a selected-cycle context for actions that operate on an existing cycle. Keep explicit confirmation for destructive/terminal actions such as abort and close.
3. Split the home screen into concise overview and domain workspaces; do not merely move the same long form into another scroll container.
4. Add a durable sync/outbox status view that distinguishes pending, retrying, acknowledged, rejected, and conflict/reconciliation-required states using the existing shared outbox contract. Do not invent a second Mycology queue.
5. Extract user-facing strings into Android resources and add language/RTL coverage before claiming multilingual readiness.
6. Verify keyboard, focus order, content descriptions, dynamic type/scaling, and representative narrow/wide Android layouts.

### Scope and verification

- This audit is based on source inspection of the Mycology app and the shared generic shell; it is not a screenshot-based or physical-device usability test.
- No behavior or UI code was changed by this audit.
- The existing CI run on `a486feff` remains the evidence for compilation and automated tests. It does not prove device-level UX, Android Keystore behavior, or real offline process-restart acceptance.
- GreenTech and Laboratory implementation remain untouched. Mycology stays the sole active product workstream until its operator workflows are accepted.
