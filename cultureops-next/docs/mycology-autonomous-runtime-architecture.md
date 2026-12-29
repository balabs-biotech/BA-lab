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
- `cultureops-product-bridge` depends on the product policy, broad core, Supabase adapter, SQLite adapter, and sync runtime. Its current source directly imports `run_one_mycology_cultivation_sync_worker` and Mycology-specific RPC/session composition.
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
- `NativeProductBridge` loads `cultureops_product_bridge` and exposes both generic product-profile/session functions and the Mycology-only `nativeRunMycologySyncOnce`.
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
- The shared shell still supplies neutral session/authentication primitives and the native JNI wrapper. The JNI library currently still exports the Mycology sync operation through `NativeProductBridge`; extracting that native symbol into a Mycology-only Rust library is a later step because it requires changing the JNI export/package and native build/package configuration together.
- No GreenTech files or behavior were changed. No Laboratory behavior was changed.

This is an incremental boundary extraction, not yet full Mycology runtime autonomy. The native Rust product bridge and the multi-domain SQLite adapter remain coupled and are explicitly still in scope for later stages.

## Validation status

- Source and Gradle dependency declarations were inspected.
- The new Mycology test location and ownership assertions were committed.
- A GitHub Actions run has **not** yet been observed for this branch. Do not treat these source changes as compiled or tested until CI executes successfully.
- Next validation must include Kotlin compilation, Mycology unit tests, all three Android app builds, Rust workspace tests, and the existing domain-boundary checks.

## Migration sequence

1. **Characterize and protect:** record current Mycology behavior and tests; identify every production caller of the product bridge and sync runtime.
2. **Extract Mycology composition:** introduce a Mycology-owned runtime/bridge boundary. Move only Mycology composition behind it; preserve existing ABI and Android behavior during transition.
3. **Remove reverse coupling:** make the generic product bridge product-neutral, or reduce it to profile/capability functions only. It must not import a Mycology worker.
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

Build a dependency/call-site inventory for `cultureops-product-bridge`, `cultureops-sync-runtime`, `cultureops-storage-sqlite`, and the Mycology Android shell. Then add characterization tests around the existing Mycology composition before moving code. The first code change should isolate Mycology composition without changing its domain behavior or public product profile ABI.
