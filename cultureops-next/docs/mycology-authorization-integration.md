# Mycology — authorization integration boundary

Status: implementation and security boundary for the cultivation-cycle application service. The local domain, SQLite outbox, server RPC, authenticated transport, shared worker wrapper, native bridge, Android sign-in/session/sync UI, WorkManager scheduler, browser Fetch RPC transport, and asynchronous browser Auth/membership adapter are implemented in this branch. Production readiness is not claimed: browser durable storage/worker integration and browser sign-in UI, transaction-bound local role authorization, device-level scheduling validation, and final end-to-end validation remain open.

## Browser product-shell audit — 29 December 2026

The Mycology web entry point at `apps/web/mycology/index.html` is currently a static product overview. It contains navigation anchors and descriptive workspace cards, but no application module, Supabase client, sign-in form, session lifecycle, local persistence, or worker registration. The browser Fetch transport and asynchronous Auth/membership adapter in the Rust adapter crate are therefore infrastructure components, not an integrated Mycology browser application.

The GreenTech web app has a separate JavaScript shell and Supabase auth/data modules, but those modules are product-specific and must not be copied as if they were a shared Mycology runtime. The next browser implementation must create a Mycology-owned shell and tests, then connect the Rust/WASM authorization and sync boundary. IndexedDB must be designed around the actual Mycology outbox contract; it must not be added as a generic key/value cache and then described as durable offline sync.

This audit changes sequencing: first establish the Mycology browser application boundary and executable tests; then implement a transactional IndexedDB adapter and worker host; finally validate session refresh, process/page restart, offline capture, and server-authoritative sync in a browser. No IndexedDB implementation or browser runtime validation is claimed at this checkpoint.

## Browser sign-in shell and privacy boundary — 29 December 2026

The Mycology browser entry now has a product-owned sign-in shell, a restrictive same-origin Content Security Policy, and an explicit privacy notice. It loads only first-party JavaScript/CSS and calls the configured Supabase Auth and REST endpoints. No analytics, advertising, session replay, third-party script CDN, or optional cookie is introduced by this shell.

The browser session adapter keeps only the access token in a private JavaScript closure for the lifetime of the page. It deliberately discards the refresh token until a complete rotation, revalidation, and revocation lifecycle is implemented. Fetch requests use `credentials: "omit"`, `cache: "no-store"`, `redirect: "error"`, and `referrerPolicy: "no-referrer"`. Tokens are not exposed in the public session state and are not written to cookies, localStorage, sessionStorage, IndexedDB, or URL parameters. A page reload or close clears the in-memory session and requires a new sign-in. This is a deliberate initial privacy boundary, not a durable "remember me" implementation.

The sign-in flow validates the credentials with Supabase Auth, then resolves exactly one organization through the RLS-protected `organization_members` query. Missing, malformed, or ambiguous membership fails closed. This client-side check is for establishing the visible session scope only; it does not grant write permission. Every shared mutation must still be authorized by the server RPC.

Automated Node contract tests cover HTTPS-only configuration, in-memory-only token handling, credential-free Fetch requests, membership rejection, logout cleanup, and disposal. The CI command is `node --test cultureops-next/scripts/test-mycology-browser-session.mjs`. These tests are pending execution on the current PR head at the time of this update.

Still not implemented: refresh-token rotation/revalidation, IndexedDB-backed cultivation/outbox storage, a browser worker host, WASM sync-runtime composition, and end-to-end browser verification. Because the current session is memory-only, do not claim session restoration after reload or offline browser sync.

The privacy notice intentionally does not claim a hosting country or international-transfer compliance. The Supabase project region, backups, subprocessors, retention, and legal transfer basis must be verified and disclosed before public production use. No non-essential cookie banner is shown because this shell does not deploy non-essential cookies or trackers; any future analytics, advertising, embedded media, or other non-essential storage must remain disabled until an appropriate consent mechanism is implemented for the relevant jurisdictions.

## Verified existing behavior

- Supabase session authentication validates the bearer token with Auth.
- The session adapter derives one organization from RLS-protected `organization_members` rows. It currently selects only `organization_id`; it does not load or preserve the membership role.
- The existing role-aware tenant-write migration classifies `viewer` as read-only and `member`, `admin`, and `owner` as writers through `private.is_org_writer(uuid)`.
- Supabase RLS and mutation RPCs remain authoritative server-side enforcement. A valid session or organization context is not, by itself, a grant to mutate data.
- Mycology cultivation commands currently pass through the core `AuthorizationPort` contract and the SQLite transaction boundary.

## Required permission matrix

| Organization role | Read cultivation cycles | Create / update cycles |
|---|---:|---:|
| viewer | Allow | Deny |
| member | Allow | Allow |
| admin | Allow | Allow |
| owner | Allow | Allow |
| no membership / unknown role / disabled account | Deny | Deny |

This is the baseline role matrix. More granular per-resource permissions can narrow access later, but must not widen the organization role ceiling.

## Transaction and offline constraints

The core `AuthorizationPort<T>` receives the same transaction type as the application's unit of work. Its contract requires authorization to remain valid through commit, including a defined concurrency ordering against membership revocation.

The current cultivation persistence adapter uses SQLite. A separate Supabase REST role lookup followed by a SQLite write is **not** one atomic transaction. It cannot be represented as an authoritative implementation of that contract: a role may be revoked between the remote check and the local commit.

Therefore:
- Do not implement a REST preflight and label it transactionally secure.
- Do not infer permissions from client-supplied role flags or from successful authentication.
- Do not silently grant local write access when Supabase is unavailable.
- Do not treat RLS as a substitute for local application authorization; RLS only protects operations that actually reach Supabase.
- Keep the service fail-closed until a concrete authorization strategy is selected and tested.

## Recommended product decision: provisional offline work, authoritative server sync

For the current offline-first product, use a two-state write model rather than pretending a cached role is continuously authoritative:

- **Local / pending:** a cultivation operation may be recorded in the device-local SQLite store as an explicitly pending, device-local change. It is not yet an organization-authoritative record and must be visibly distinguishable in the application.
- **Server accepted:** the pending operation becomes shared/authoritative only after a Supabase-side mutation endpoint validates the current session, current organization membership and role, tenant ownership, domain transition, and idempotency key in one database transaction protected by RLS.
- **Rejected:** if the user is now a viewer, no longer a member, the target belongs to another organization, the transition is invalid, or the server cannot validate the request, the operation remains rejected/pending-conflict locally. It must not be silently marked synchronized or discarded.
- **Offline visibility:** the device may show its own pending work, but must not present it as server-confirmed organization data. Shared records already synchronized may remain readable according to the local data-retention policy; sensitive revocation and account-disable behavior must be defined separately.

This is the recommended path for Mycology because it preserves offline data capture without weakening server-side authorization. The core authorization port protects operations that are treated as committed within a given backend. The local SQLite adapter must not claim that a local role snapshot authorizes a shared write. The sync boundary must re-authorize each mutation on the server.

### Implementation sequence and remaining authorization work

The implementation sequence for durable offline capture and server acceptance is present in this branch: append-only local events are enqueued atomically, the v1 payload is canonicalized once, the Supabase RPC rechecks current membership and role in its database transaction, and the shared sync runtime validates and persists the receipt before acknowledging the outbox. On commit `874e706`, the Rust stable/1.88 matrices, PostgreSQL migration replay and Mycology SQL security/behavior checks completed successfully.

The remaining authorization gap is specifically the local application service: its `AuthorizationPort` still needs a transaction-bound role lookup implementation for the chosen local backend. The remote Supabase RPC is authoritative for shared writes, but it does not make a separate REST role preflight atomic with a SQLite transaction. Do not describe the local role adapter as production-wired until that boundary is implemented and tested.

## Mycology cultivation sync payload contract (v1)

Use the existing shared `OfflineSyncQueuePort<SqliteTransaction, String>` and `sync_outbox`; do not create a second queue or invent a parallel retry/lease lifecycle for Mycology. The string payload is a serialized, versioned JSON document. The existing core sync envelope already pins canonical bytes, SHA-256 digest, operation ID, requested organization scope, protocol version, and optional expected revision. The SQLite outbox already rejects reuse of an operation ID with different payload or metadata.

### Current implementation checkpoint

The core now defines the v1 payload builder for all six cultivation event variants. It emits compact JSON with the fixed RFC 8785 member order, uses the JCS binary64 decimal/exponent thresholds for harvest weights, and creates a versioned `SyncOperation<String>` with the canonical bytes and SHA-256 pinned in the existing sync metadata.

The builder's unit tests cover the harvest payload shape, Unicode/control-character escaping, numeric formatting boundaries, and the operation digest contract. These tests passed in the Rust stable and Rust 1.88 CI matrices on commit `874e706`.

**Implemented locally:** `SqliteLocalStore` now compares the previously persisted cultivation register with the proposed register, rejects rewrites/removals of existing event history, and enqueues every newly appended event through the existing `OfflineSyncQueuePort` before saving the register. Both operations use the same `SqliteTransaction`; an enqueue error therefore prevents the register save and causes the enclosing application transaction to roll back. The operation ID is derived deterministically from the cycle/event identity, and the existing outbox detects a reused ID with a different payload. Tests now cover first-event enqueue, appended-event enqueue, persistence of pending operations after closing and reopening the SQLite store, and rollback on an operation-ID payload mismatch. These tests passed in the Rust stable and Rust 1.88 CI matrices on commit `874e706`.

**Server-side acceptance, transport, and shared worker wrapper implemented:** migration `20261229110000_add_mycology_cultivation_sync_rpc.sql` creates tenant-scoped cycle/event tables and `accept_mycology_cultivation_event`. It locks the current membership row through commit, permits only `member`/`admin`/`owner` writes, serializes operation IDs within `(authenticated user, organization)` and per-cycle revisions, validates the strict v1 payload shape, checks that inoculum and substrate references resolve to the Mycology biological domain, preserves the exact canonical payload string for retry identity, applies the domain transition, and returns a durable receipt containing operation ID, event ID, cycle revision, epoch timestamp, and verified SHA-256. The RPC recomputes SHA-256 over exact UTF-8 bytes in PostgreSQL before parsing. Authenticated clients have read-only table access; all writes go through the RPC. SQL tests cover role denial, initial inoculation, exact replay, operation-ID payload mismatch, incorrect digest, fruiting, harvest, stale revision, and receipt digest binding; catalog tests inspect grants and transaction guards. The shared `cultureops-sync-runtime` provides FIFO inspection, durable claim/lease, envelope validation, receipt validation, retries, conflicts, ambiguous-commit recovery, and acknowledgement in a separate local transaction. The new authenticated `MycologyCultivationRpcTransport` implements its `SyncTransportPort`: it sends the exact canonical payload and digest to PostgREST, checks the returned operation/event IDs, digest, revision and timestamp, and returns a typed `SyncServerResponse`. Unit tests cover exact request bytes, digest binding, permanent digest rejection and revision conflicts. The core envelope factory `mycology_cultivation_sync_envelope_v1` derives `expected_revision` from the zero-based position of the exact event in the persisted append-only cycle history; it reconstructs and compares canonical bytes against that event and rejects missing or divergent history. `prepare_mycology_cultivation_envelope` loads the register through the same scoped local unit-of-work after the worker's committed claim. `run_one_mycology_cultivation_sync_worker` now composes that preparation with the existing `run_one_sync_worker_invocation`, so the shared runtime owns FIFO claim, lease, dispatch validation, retries, receipt persistence and acknowledgement. The RPC transport requires a `SupabaseAuthenticatedSession` created by `SupabaseSessionAuthenticationAdapter::authenticate_session`, binding its bearer token and `ApplicationContext` to the same verified Auth/membership exchange. Its `SupabaseRpcTransport` boundary is asynchronous for native/browser implementations. The worker wrapper also checks that the supplied application context has the same verified user and organization as the RPC session before it claims any outbox item; a mismatch exits without taking a lease. The native `UreqSupabaseRpcTransport` now implements the RPC boundary with the existing bounded-timeout HTTP client. `cultureops-product-bridge` exposes `nativeRunMycologySyncOnce`, which revalidates the same bearer token, opens the scoped SQLite store, and invokes exactly one item through the shared worker. Android's `MycologySyncRunner` routes this blocking JNI call through `SupabaseSessionOperationRunner`'s background executor and returns token-free outcomes. `AndroidMycologySyncFactory` now composes the Android session lifecycle, private SQLite path and Mycology runner, while leaving executor lifecycle and public Supabase configuration with the host app. When the native bridge reports an expired access token, the runner restores the encrypted refresh token, validates the rotated access token, and retries exactly once; repeated expiry is surfaced as reauthentication-required. The native bridge distinguishes session expiry from network failure, missing/ambiguous membership and authorization outcomes using stable result codes. The Mycology app manifest now declares Android's normal INTERNET permission. The Mycology Android sign-in/configuration UI is now connected to this factory, and the CI workflow successfully built and uploaded the Mycology debug APK on commit `874e706`. Remaining Android validation is installation and repeated WorkManager execution on a physical/emulated device; no device-level execution is claimed yet. Only the shared worker may acknowledge the outbox after receipt validation and durable local persistence. Rust and PostgreSQL CI validation remains outstanding.

### Android sign-in and manual synchronization entry point

The Mycology Android home screen now exposes the Supabase password sign-in flow, session restoration, logout, and a manual one-item synchronization action. The screen delegates session validation and token storage to `AndroidMycologySyncFactory`; the refresh token remains in the Android Keystore vault and access tokens are not rendered or logged. Password exchange, session validation, JNI and blocking native HTTP are dispatched through the background executor. The UI receives only token-free session and worker outcomes.

The app module reads the Supabase project URL and publishable key from Gradle properties or environment variables:

- Gradle property: `SUPABASE_URL`
- Gradle property: `SUPABASE_PUBLISHABLE_KEY`
- Equivalent environment variables are accepted for CI/build hosts.

These are public client configuration values, not service-role credentials. Never put a Supabase service-role key in the Android build. If either value is absent, the app displays a configuration message and does not attempt authentication or synchronization.

This is a manual foreground sync trigger plus a registered periodic WorkManager path. Device-level WorkManager execution, process-death behavior, app-level integration tests for the complete sign-in screen, and final CI verification remain outstanding.

### Canonical payload

Payload kind: `mycology.cultivation-event`

Schema version: `1`

Canonicalization identifier: `rfc8785-jcs` (RFC 8785 JSON Canonicalization Scheme). Canonical bytes are produced once at enqueue time; retries must reuse those exact bytes and digest. Do not reserialize a payload differently on retry.

Required top-level fields:

```json
{
  "cycle_id": "CYC-2026-0001",
  "event": {
    "event_id": "EVT-2026-0008",
    "kind": { "flush_number": 2, "fresh_weight_g": 1250, "type": "harvest_recorded" },
    "occurred_at": 1798542000
  },
  "inoculum_culture_id": "00000000-0000-0000-0000-000000000001",
  "schema_version": 1,
  "substrate_material_id": "00000000-0000-0000-0000-000000000002"
}
```

Supported event `kind` variants must mirror the existing Rust domain and remain explicit: `inoculated`, `fruiting_initiated`, `harvest_recorded` (`flush_number`, `fresh_weight_g`), `contamination_reported` (`observation`), `closed`, and `aborted` (`reason`, nullable only if the domain permits it). Reject unknown fields or variants unless a future schema version explicitly introduces them. Numeric values must be finite; timestamps are Unix seconds; event IDs are stable across retries.

### Identity, idempotency and revision rules

- The outbox `operation_id` is the idempotency key. The same key plus the same canonical digest returns the original accepted receipt; the same key with a different digest is a permanent integrity rejection.
- `cycle_id`, event ID, expected revision, and event payload are client intent, not proof of ownership. The server derives the authenticated user from the verified Supabase session and derives organization membership from current database state.
- The organization in the sync envelope is only a requested tenant scope. The RPC must verify current membership in that organization and must never accept a client-supplied user ID or role.
- The RPC validates the envelope `expected_revision` and the domain transition before appending exactly one event and incrementing the cycle revision. A stale revision returns a typed conflict; it must not overwrite newer events.
- Duplicate event IDs under a different operation ID are rejected or returned as a domain conflict; they are never appended twice.
- A successful RPC response returns operation ID, accepted event ID, resulting cycle revision, and server timestamp. The local outbox is acknowledged only after that receipt is validated and durably applied.
- Authorization denial, removed membership, `viewer` write attempt, cross-tenant scope, malformed payload, or invalid transition is terminal rejection. Transient transport/server availability errors remain pending and use the existing retry policy.

### Minimum server-side acceptance tests

1. Deliver the same operation ID and digest twice: exactly one event exists and both calls return the same receipt.
2. Reuse an operation ID with a changed digest: reject without changing the cycle.
3. Revoke a member or change the role to `viewer` after local capture but before sync: reject the write.
4. Submit an envelope requesting another organization: reject even if the cycle ID is guessed correctly.
5. Submit a stale expected revision: return conflict and preserve the current cycle history.
6. Deliver two distinct operations concurrently against the same revision: at most one can append; the other receives a conflict.
7. Retry after a simulated lost response: idempotency returns the original receipt without duplicating the harvest.
8. Invalid transition or invalid harvest values: reject without incrementing the revision.

## Acceptable implementation paths

1. **Supabase-native transaction path:** authorization and the protected read/write execute within one server-side database transaction/RPC. Lock or serialize the membership/permission state so a concurrent revocation has a deterministic order. Keep RLS enabled as defense in depth.
2. **Verified offline capability path:** introduce a server-issued, cryptographically verifiable capability with explicit organization, user, permissions, resource scope, issue/expiry times, and revocation/freshness semantics. Define what happens when offline and how stale capabilities are bounded. The local adapter must verify it; an untrusted client role field is not a capability.

A local cached role string without a signature, expiry, and revocation policy is not an acceptable authorization source.

## Acceptance tests before production wiring

- `viewer` can read a cycle and cannot register, change fruiting state, record a harvest, report contamination, close, or abort.
- `member`, `admin`, and `owner` can perform the supported cycle commands within their organization.
- No membership, unknown role, disabled account, malformed role response, or authorization transport failure denies access.
- A user from organization A cannot read or mutate organization B data, even with a known cycle identifier.
- A role revocation racing a command follows the documented transaction/serialization ordering.
- An offline authorization capability, if adopted, is rejected when expired, malformed, out of scope, or unverifiable.
- Denied and failed authorization paths do not persist changes or commit a transaction.
- Tests exercise the real adapter boundary and disposable database/RLS policies, not only an in-memory fake.

## Current implementation gap

The generic application service, fail-closed authorization port, canonical `OrganizationRole` policy, and `MycologyCultivationRoleAuthorization` adapter are present. The role adapter accepts only a transaction-bound `OrganizationRoleLookup`; it denies missing membership, unknown roles, and resource kinds without an explicit policy, and propagates lookup errors. Unit tests cover the role matrix and these denial paths. The current Supabase session adapter still does not expose membership roles, and no production lookup yet joins verified role resolution to the cultivation-cycle transaction. The SQLite adapter's context scoping is useful tenant isolation, but it does not independently prove that the current user is still a writer.

This gap must be closed before presenting cultivation-cycle writes as production-authorized.

## Android periodic synchronization

The Mycology Android app registers one unique WorkManager periodic job after Supabase public
configuration is present. Android enforces the 15-minute minimum interval; the worker also
requires a connected network and uses exponential backoff for transient failures.

Each run restores the encrypted refresh-token session before invoking the same
`MycologySyncRunner` and Rust sync runtime used by the foreground action. The worker does
not inspect or mutate the SQLite outbox itself and does not introduce a second queue.
Signed-out or reauthentication-required states wait for a user action instead of creating
a retry loop. Offline and transient failures are retried by WorkManager. The publishable
key and project URL are worker input configuration only; no service-role credential is used.

Automated coverage now includes the periodic result/retry policy, and the Android CI job
successfully built all three product APKs and ran the Android session/data-boundary tests.
Device-level WorkManager execution, process-death behavior, and end-to-end sync still require
instrumentation on an emulator or physical device.


## Browser transport boundary

A WebAssembly-only `FetchSupabaseRpcTransport` implements the asynchronous
`SupabaseRpcTransport` contract with the browser Fetch API. It sends the Supabase
publishable key, the authenticated user's bearer token, and the exact JSON RPC body;
it returns the HTTP status and response text to the existing RPC adapter, which
continues to validate the receipt and payload digest. The same Fetch transport now
implements `SupabaseAsyncRestTransport` for non-blocking GET requests.

`SupabaseAsyncSessionAuthenticationAdapter` uses that GET boundary to validate the
bearer token with `/auth/v1/user`, then resolves exactly one organization through
the caller's RLS-protected `organization_members` query. It rejects expired tokens,
missing or ambiguous membership, malformed responses, and unexpected HTTP statuses;
it never accepts a caller-supplied organization. Tests cover successful scope
derivation and rejection before membership lookup when Auth rejects the token.

This provides browser-compatible authentication and RPC transport primitives,
not a complete browser sign-in/sync client. The browser still needs a durable local
store (for example, IndexedDB), a worker host that invokes the shared sync runtime,
refresh-token lifecycle and UI integration, and runtime browser tests before
end-to-end browser sync can be enabled. The WASM target compile is included in the
Rust validation workflow; no full browser sync claim is made yet.
