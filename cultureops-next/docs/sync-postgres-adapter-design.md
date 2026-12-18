# PostgreSQL server adapter design

Status: implementation design only. This document does not create, apply, or authorize any Supabase schema change.

## Scope and boundary

The current Rust workspace contains the pure `cultureops-core` crate and the device-local `cultureops-storage-sqlite` crate. Neither is a shared server adapter. The shared backend decision remains Supabase/PostgreSQL, but this design is deliberately isolated from the existing Supabase project until an explicit schema-change approval is given.

The future server adapter must implement the core `ApplicationUnitOfWork`, `ApplicationTransaction`, `AuthorizationPort`, and `IdempotentSyncApplyPort` contracts using one PostgreSQL transaction for authorization, idempotency reservation, domain writes, and receipt creation.

## Mapping to the existing Rust ports and Supabase identity boundary

The core contracts already define the adapter seam; do not add database concerns to `cultureops-core`.

| Rust contract | Required PostgreSQL/Supabase adapter responsibility |
|---|---|
| `SessionAuthenticationPort` | Validate the bearer credential with Supabase Auth and derive the authenticated user from the verified session. Resolve the active organization from trusted membership/session state, never from a request-body claim. |
| `ApplicationContext` | Construct only after authentication, with verified `UserId`, verified `OrganizationId`, and a server/request-generated `RequestId`. It is an application context, not an authentication token. |
| `ApplicationUnitOfWork::begin` | Open one database transaction with the verified user and organization scope. |
| `AuthorizationPort::authorize` | Check current organization membership and the `Synchronize` permission against transaction-consistent data; fail closed. Keep RLS enabled as defense in depth. |
| `IdempotentSyncApplyPort::apply_once` | Within that same transaction, claim the complete idempotency key, validate digest identity, apply domain writes once, and return the original or newly created `SyncApplyReceipt`. |
| `ApplicationTransaction::commit` | Commit the authorization/idempotency/domain/receipt unit atomically. Any ambiguous commit error remains an unknown outcome and is reconciled by exact replay. |

The core already provides `apply_sync_operation_with_session`. It accepts a `SessionCredential`, authenticates it before opening the application transaction, binds the operation's local scope to the returned context, and rejects a user/organization scope mismatch before the unit of work begins. It then calls the authorized apply service. The infrastructure work is therefore to implement these existing ports, not to create another orchestration path.

### Identity and authorization are separate gates

1. **Authentication:** Supabase Auth validates the bearer credential. The adapter must use the verified user returned by the auth service, not decode an unverified JWT or trust a client-supplied `user_id`.
2. **Organization selection:** resolve the active organization through verified membership/session state. A client may request an organization, but that value is only a selector; membership must be checked server-side before constructing trusted context.
3. **Authorization:** inside the same PostgreSQL transaction as the sync write, check membership and the specific `Synchronize` permission. A valid Supabase user session alone does not grant synchronization rights.
4. **Tenant enforcement:** every receipt and domain query must be constrained by the verified user and organization. RLS remains enabled; service-role access must not bypass the authorization design.
5. **Revocation ordering:** the adapter must choose and test a lock/isolation strategy so a concurrent membership or permission revocation cannot silently race a previously allowed sync transaction. The Rust port documentation requires this guarantee to be explicit.

The existing `bal-json-ingest` Edge Function demonstrates use of `supabase.auth.getUser()` with the caller's bearer token and then performs organization/domain checks before its atomic RPC. It is a useful authentication pattern only. Its domain-specific RPC and receipt are not the sync adapter, and its service client configuration must not be copied blindly into a generic endpoint. The existing IoT endpoint authenticates device tokens and is not a user-session pattern.

### Scope of the current proof

- Rust core defines the session, authorization, transaction, apply, outcome and receipt contracts, including the authenticated entry point.
- Existing BAL-JSON code demonstrates verified Supabase user lookup and an organization-scoped atomic ingestion path.
- No Supabase implementation of `SessionAuthenticationPort`, `ApplicationUnitOfWork`, `AuthorizationPort` or `IdempotentSyncApplyPort` for Culture Ops sync was found in the inspected workspace/functions.
- No Rust PostgreSQL adapter crate or sync-specific SQL migration is present in the inspected paths.
- Consequently, the end-to-end authenticated sync path is still design-only. The existing Edge Functions are precedents, not proof that the sync flow is implemented.

## Transactional idempotency record

The logical unique key is exactly:

```text
(user_id, organization_id, operation_id)
```

The idempotency record must retain at least:

- authenticated user ID and organization ID, derived from trusted server identity and verified membership;
- operation ID;
- payload digest algorithm and canonicalization identifier;
- payload digest;
- outcome kind;
- immutable server revision and acknowledgement timestamp for successful application;
- creation metadata needed for diagnostics and retention.

The database must enforce uniqueness on the complete key. Application-level “check then insert” without a database uniqueness constraint is insufficient.

## Required apply algorithm

All steps below occur in the same database transaction:

1. Establish trusted identity from the authenticated server request. Do not treat client-supplied user or organization IDs as proof.
2. Verify current organization membership and the `Synchronize` permission using transaction-consistent data. Enforce tenant isolation independently, including the deployed RLS policy where applicable.
3. Validate the negotiated protocol, payload schema, digest algorithm/canonicalization pair, payload size, and digest over the exact received canonical bytes.
4. Attempt to reserve the complete idempotency key by inserting a record protected by the unique constraint. The implementation must use a database-native conflict strategy whose behavior is verified under the chosen isolation level.
5. If this transaction owns the new key, decode the canonical bytes according to the pinned schema, validate domain invariants, perform the domain mutation, assign the immutable revision and acknowledgement timestamp, and finalize the idempotency record as successful.
6. If the key already exists, read the committed record under the same trusted scope:
   - same digest and successful receipt: return the original receipt unchanged, without repeating domain writes;
   - different digest: return `PayloadMismatch`, without modifying the existing record or domain state;
   - an existing non-success/terminal state: follow an explicit documented state policy; never fabricate a success receipt.
7. Commit once. No success response may be emitted before commit confirmation.
8. If commit confirmation is lost, report an unknown outcome. A replay with the exact same key and digest must resolve to the original receipt if the first transaction committed, or safely apply once if it did not.

The precise SQL statements, locking behavior, and retry handling are implementation-specific. In particular, do not assume that a conflict insert followed by a read behaves identically under every isolation level or driver configuration. The adapter must prove its chosen strategy with the conformance tests in `sync-server-apply-contract.md`.

## Receipt immutability

Once a successful receipt is committed, its operation key, digest, revision, and acknowledgement timestamp are immutable. A replay must return those original values. Updating a receipt to match a later request would destroy the evidence needed to distinguish duplicate delivery from key reuse.

The receipt and domain mutation must commit or roll back together. A separately committed receipt, or a separately committed domain mutation, is not acceptable.

## Transaction and isolation requirements

- Authorization, idempotency reservation/read, domain writes, and receipt finalization share one transaction.
- The chosen isolation level and any explicit row/key locking strategy must be documented.
- Unique-key races must serialize safely. A concurrent loser must wait, retry, or return a classified transient/unknown result; it must never report success before the winning transaction is durable.
- A rollback must leave neither a domain mutation nor a success receipt.
- A transaction must not read another tenant's receipt or domain data, even when an operation ID is guessed.
- Deadlock and serialization failures must be classified separately from permanent constraint violations and payload mismatch.
- Retry after a confirmed rollback preserves the same operation ID and digest.

## Audit of existing Supabase idempotency patterns

The repository already contains two useful PostgreSQL precedents. They are evidence that the project uses atomic RPCs and digest-bound duplicate detection elsewhere; neither is the CultureOps sync server adapter, and neither may be reused as if its identity or receipt contract were equivalent.

### BAL-JSON ingestion

Sources: `supabase/migrations/20261111160000_add_bal_json_atomic_ingestion.sql`, `supabase/functions/bal-json-ingest/index.ts`, and `supabase/tests/bal-json-ingestion-rpc-security.test.sql`.

- The receipt key is `(organization_id, record_id)`, with a database primary key.
- The receipt stores `payload_sha256`, `record_type`, `event_id`, and `created_at`.
- The RPC checks organization membership, inserts the receipt, invokes the domain write RPC, and fills `event_id` within the same PostgreSQL function transaction.
- An identical replay returns the original `event_id`; a different digest or record type for the same key is rejected.
- The Edge Function computes SHA-256 over its received raw JSON text and passes that digest to the RPC.

This is the closest existing precedent for a receipt plus atomic domain write. It is still not a sync adapter: its key omits authenticated `user_id` and uses `record_id` rather than the Rust `operation_id`; the receipt does not retain the Rust digest-algorithm/canonicalization pair, an immutable server revision, or an acknowledgement timestamp. Its response is an ingestion event identifier, not a `SyncApplyReceipt`. The Edge Function and RPC also implement BAL-JSON domain validation and must not be repurposed as an unreviewed generic sync endpoint.

### IoT ingestion

Sources: `supabase/migrations/20261025130100_reject_iot_message_id_payload_mismatch.sql`, `supabase/migrations/20261022080000_add_atomic_iot_ingestion_rpc.sql`, and `supabase/tests/iot_ingestion_idempotency_contract.test.sql`.

- The receipt identity is `(device_id, message_id)`, not a user/organization/operation identity.
- The service-role-only RPC serializes on the device row, reserves a receipt, writes measurements, and marks the receipt processed in one transaction.
- The later migration compares the stored and incoming payload SHA-256 values; reusing a message ID with a different digest is rejected.
- The duplicate response is a status plus message ID; it does not return an immutable sync revision/timestamp receipt.

This is a useful precedent for device-authenticated ingestion, not a substitute for authenticated user sync. Its service-role boundary, device identity, and measurement-specific payload contract differ from the Rust authorization and tenant scope.

### Evidence limit

The current SQL tests for these two paths primarily inspect function definitions, privileges, and required clauses. They do not establish the concurrent race, rollback, cross-tenant, or lost-commit-confirmation guarantees required by the sync adapter. Those guarantees still require integration tests against an isolated PostgreSQL instance using the actual adapter and driver.

**Conclusion:** reuse the engineering lessons—database-enforced uniqueness, digest mismatch rejection, transactionally coupled receipt/domain writes, and restricted execution privileges—but define and test a separate sync-specific adapter. No existing receipt table, RPC, or Edge Function currently satisfies the complete key and receipt contract above.

## Supabase-specific deployment gate

No SQL migration, table, index, RLS policy, function, trigger, or production data is changed by this design. Before implementing against the existing Supabase project, obtain explicit approval for the proposed schema and security changes, then review the current schema and policies. The adapter must be tested against an isolated PostgreSQL test database first.

## Implementation acceptance gate

The adapter is not complete until:

- it implements the shared Rust ports without moving database-specific logic into `cultureops-core`;
- real PostgreSQL integration tests cover concurrent same-key/same-digest requests, same-key/different-digest races, rollback of the first claimant, different-tenant isolation, and lost commit confirmation;
- tests assert durable domain-row and receipt counts, and exact replay of the original receipt;
- tests record PostgreSQL version, driver version, isolation level, unique constraint, and commit-error classification;
- the existing SQLite local-storage tests remain independent and unchanged;
- no Supabase deployment or migration occurs without separate approval.

## First domain aggregate candidate — append-only measurement history

Status: **candidate for the first adapter vertical slice; not an approved wire payload or deployed schema**.

The current Core ports expose a narrow aggregate that can be implemented and tested without synchronizing the whole application graph:

- `MeasurementHistorySnapshot` represents one `ObservationTarget`, its ordered measurement records, and an adapter-managed revision.
- Its constructor rejects duplicate measurement IDs and records whose target differs from the snapshot target.
- `MeasurementHistoryPort::load_for_target` reads one target history in the verified application scope.
- `MeasurementHistoryPort::append` is specified as an atomic compare-and-append against `expected_revision`; stale revisions and duplicate IDs must not mutate stored data.
- `MeasurementSubject` distinguishes Culture from Sample while retaining a versioned opaque reference. Laboratory does not own or resolve Mycology identities.

This makes **one append of one measurement record to one target history** a suitable first server-adapter vertical slice. It exercises the important cross-cutting properties—verified tenant scope, authorization, revision conflict, duplicate detection, and transaction commit—without requiring a multi-aggregate import of species, strains, cultures, material catalogues, stock, and production histories.

### Proposed first-slice transaction boundary

Within one PostgreSQL transaction:

1. Authenticate the session and construct the trusted application context.
2. Authorize `Synchronize` for the operation and verified organization scope.
3. Reserve/check the sync idempotency key and digest.
4. Load the measurement history for the exact typed target under that scope.
5. Validate the incoming measurement against the target and expected history revision; reject duplicate measurement identity or stale revision without mutation.
6. Append exactly one measurement record and increment the history revision.
7. Persist the immutable sync receipt in the same transaction.
8. Commit before reporting `Applied`; exact replay returns the original receipt and does not append again.

### Deliberate exclusions from this first slice

- No bulk import of the Mycology biological catalogue or culture lineage.
- No stock reservation/allocation/consumption transaction.
- No production-operation lifecycle batch.
- No decision yet on SQL table names, column types, indexes, RLS policy text, RPC/function shape, HTTP route, request JSON, or digest canonicalization.
- No migration against the connected Supabase project.

The Core already contains the concrete typed payload mapping and canonical encoder for this slice in `cultureops-core/src/measurement_payload.rs`: `measurement_sync_operation_v1` constructs a `SyncOperation<MeasurementRecord>`, and `canonical_measurement_v1` pins the exact byte representation and SHA-256 metadata. The generic `SyncOperation<Payload>` remains intentionally serializer-agnostic; this dedicated module supplies the measurement-specific encoding. Therefore, **do not create a second encoder or redefine the bytes in the adapter**. The remaining decisions are how the future wire DTO carries these bytes and digest, how the server decodes and validates the v1 payload, and whether this first slice matches the intended product workflow.

### Acceptance tests for this vertical slice

Run against an isolated PostgreSQL instance and the real adapter/driver:

- first append commits exactly one measurement, increments revision once, and writes one receipt;
- exact same-key/same-digest replay returns the byte-for-byte same receipt and leaves measurement count/revision unchanged;
- same key with a different digest returns payload mismatch and leaves both records unchanged;
- stale expected revision and duplicate measurement ID write nothing;
- wrong target, user, or organization cannot read or mutate the history;
- denied or revoked membership/permission cannot append;
- concurrent same-key requests produce one append and one immutable receipt;
- a forced rollback leaves neither measurement nor receipt;
- lost commit confirmation is resolved by exact replay.

These are proposed acceptance criteria for the first slice, not evidence that an adapter or schema already exists.


## Existing canonical measurement payload v1

The Core already implements the payload encoding for the proposed first slice. This is an existing Rust contract, not a server adapter or an approved HTTP/JSON representation.

Source: `cultureops-next/crates/cultureops-core/src/measurement_payload.rs`.

- Payload kind: `measurement`.
- Schema version: `1` (stored in sync metadata as `u16`).
- Canonicalization identifier: `bal-measurement-bin-v1`.
- Digest: SHA-256 over the exact bytes emitted by `canonical_measurement_v1`.
- Text fields: exact UTF-8 bytes, prefixed by a big-endian `u32` byte length. No Unicode normalization, trimming, case folding, or line-ending conversion.
- Target: one-byte discriminant (`0` = culture, `1` = sample), then length-prefixed target identifier.
- Numeric value: exact IEEE-754 binary64 bit pattern in big-endian order; negative zero is distinct from positive zero. The domain constructor rejects non-finite values.
- Measurement timestamp: signed big-endian `i64`.
- Optional method and instrument fields: one-byte presence tag (`0` absent, `1` present), followed by a length-prefixed UTF-8 string when present.
- The byte stream begins with the six-byte magic/version prefix `BALM 00 01`.
- User and organization scope are intentionally excluded from the canonical payload bytes; they remain part of the outer operation scope/idempotency identity.

Existing unit tests pin a golden byte vector and cover culture/sample target distinction, optional-field presence, negative-zero preservation, Unicode determinism, and digest/metadata binding. These tests establish the local Core encoder only. They do not yet prove that an independent server decoder reproduces the same record or rejects malformed/truncated/unsupported byte streams.

### Remaining adapter work for this payload

1. Define the wire representation of canonical bytes and digest without changing the canonical byte stream (for example, decide a byte-safe transport encoding).
2. Implement a strict v1 decoder outside `cultureops-core`, with malformed length, invalid tag, invalid UTF-8, trailing bytes, unsupported magic/version, and oversized field tests.
3. Verify that the server recalculates SHA-256 over the exact decoded canonical bytes before applying domain rules.
4. Map the decoded `MeasurementRecord` into `MeasurementHistoryPort` under the verified context and expected revision.
5. Keep all wire choices non-normative until the protocol decision is approved; no HTTP endpoint, DTO, SQL schema, or migration is defined here.

## Integration gap: typed measurement payload versus String-based worker

The canonical measurement v1 encoder exists, and SQLite already knows how to persist and reconstruct `MeasurementRecord` operations. However, the current end-to-end sync worker API is still specialized to `String` payloads:

- `cultureops-storage-sqlite` implements `SqliteSyncPayload` for both `String` and `MeasurementRecord`.
- Its `MeasurementRecord` implementation verifies the v1 kind/version/canonicalization and checks that stored canonical bytes match the re-encoded record.
- The Core now owns the public, dependency-light `decode_measurement_v1` implementation. It validates the magic/version, target tag, UTF-8 strings, optional-field tags, complete consumption (no trailing bytes), and domain constructor invariants. SQLite delegates to this shared decoder instead of maintaining a second implementation.
- `cultureops-sync-runtime` claim, inspection, recovery, dispatch, worker, conflict, rejection and acknowledgement entry points are now generic over `Payload` rather than hard-coded to `String`.
- A runtime integration test enqueues a real `measurement_sync_operation_v1` through `SqliteMeasurementSyncQueue` and requires `claim_next_delivery` to return the original typed `MeasurementRecord`, with its `bal-measurement-bin-v1` canonicalization and verified canonical bytes intact.
- A second integration test now takes that typed operation through durable claim, `SyncApplyRequest`, immutable `SyncTransportEnvelope`, a transport response, receipt validation and committed SQLite acknowledgement. It asserts that the exact canonical binary bytes observed by the transport equal the bytes pinned at enqueue time, and that the operation phase is `Acknowledged` afterward. Both new tests are awaiting CI execution.

### Required bridge before claiming measurement sync is integrated

1. **Completed in code:** the strict v1 decoder is in the shared pure Core payload module, and SQLite now calls it instead of keeping a duplicate implementation.
2. **Added, pending CI execution:** round-trip and malformed-input tests cover truncated bytes, unknown target tags, invalid UTF-8, trailing bytes, and unsupported magic/version.
3. **Implemented, pending CI execution:** runtime lifecycle APIs now carry generic payload types, and the typed SQLite measurement queue reaches the committed claim boundary without converting the domain record to String.
4. **Added, pending CI execution:** the typed measurement lifecycle test now covers enqueue through envelope construction, transport, receipt validation, and acknowledgement persistence using the same `bal-measurement-bin-v1` metadata.
5. Keep SQLite local-storage behavior and any future PostgreSQL server adapter separately tested; sharing the codec must not couple the domain Core to SQLite, PostgreSQL, or HTTP.

This is a real integration prerequisite, not merely a naming cleanup. The runtime APIs now carry generic payload types, and the end-to-end typed measurement test is in place; the vertical slice remains unverified until CI passes and the worker orchestration path is exercised with the typed queue.
