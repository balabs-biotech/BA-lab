# Sync server apply contract

This document defines the application-layer ordering for one authenticated synchronization request. It does not define a database adapter or replace server-side row-level security.

## Core orchestration

The shared Rust core exposes `apply_sync_once_authorized`. Given a verified `SyncApplyRequest`, the helper:

1. Derives the transaction and authorization scope from the request's embedded `ApplicationContext`.
2. Opens one application transaction for that context.
3. Requests `ApplicationPermission::Synchronize` for the exact `SyncOperation` identifier.
4. Calls `IdempotentSyncApplyPort::apply_once` only after explicit authorization.
5. Validates any `Applied` or `AlreadyApplied` receipt against the exact request scope, operation ID and payload digest, including a nonzero server revision and nonnegative acknowledgement timestamp.
6. Commits only after the apply port succeeds and its receipt passes validation.

Authorization and idempotent apply receive the same transaction. Authorization denial, authorization-service failure, apply-port failure, malformed receipt, or commit failure is returned as a typed error. A malformed success receipt aborts the transaction rather than allowing the client to acknowledge an unrelated operation. `PayloadMismatch` remains an explicit non-success outcome and must not produce a receipt.

## Outcome classification and recovery

These outcomes are not interchangeable:

- **Applied / AlreadyApplied with a valid receipt:** the transaction committed successfully; the client may acknowledge only after validating the receipt against its original scope, operation ID and digest.
- **PayloadMismatch:** a permanent idempotency-key collision or payload-integrity rejection, not a transient transport failure. Do not retry the unchanged request automatically and do not replace the stored receipt. Surface the rejection for reconciliation. If the user explicitly chooses to replace the local operation, create a new operation ID and preserve a link to the original conflict.
- **Authorization denial or permanent rejection:** do not retry automatically until authorization or the underlying request has been corrected.
- **Apply-port failure before commit:** the transaction must roll back. The caller may retry only under the adapter's classified retry policy, preserving the same operation ID and digest.
- **Commit error / lost commit confirmation:** treat the outcome as **unknown**, not as proof of rollback or success. The transaction adapter may have committed before the connection failed. Do not acknowledge locally, generate a new operation ID, or alter the payload. Reconcile by submitting the exact same operation ID and digest again; the server's durable idempotency record must return the original receipt if the first transaction committed, or safely apply it once if it did not. If the adapter cannot safely determine the outcome, pause and return a retryable/unknown result rather than claiming success.

The generic transaction error type does not itself prove whether a failed commit rolled back or committed. The shared `ApplicationTransaction::commit` contract returns only `Result<(), Error>`; `ProtectedExecutionError::Commit` preserves the adapter error but does not classify its durability outcome. Core callers must therefore treat every commit error as unknown unless the concrete adapter supplies stronger, driver-backed evidence.

A production adapter must keep this distinction at its infrastructure boundary:

- **Confirmed committed:** the driver/database confirms the transaction committed. The application may return the validated success outcome.
- **Confirmed aborted:** the driver/database provides reliable evidence that the transaction did not commit. The adapter may classify this as a definite failure; retry still uses the same operation ID and digest.
- **Unknown:** connection loss, timeout, protocol interruption, or any driver error for which commit durability cannot be established. The adapter must not relabel this as rollback. The caller reconciles using the same idempotency key and digest.

Do not infer these categories from generic error names or broad classes such as “network error” without checking the database driver's documented semantics. Some commit failures are definitive; others leave the outcome indeterminate. The adapter's classification must be database- and driver-specific, documented, and covered by integration tests that simulate lost commit confirmation and then query/replay the idempotency record.

The core currently has no typed commit-outcome classifier and no production database adapter. Adding a generic classifier to the core before a concrete adapter can provide trustworthy evidence would create false certainty. Until such an adapter exists, `ProtectedExecutionError::Commit` is an opaque failure and the safe recovery policy is unknown-outcome reconciliation.

## Adapter obligations

The server adapter implementing `IdempotentSyncApplyPort` must perform all of the following within that transaction:

- Independently authenticate the request and derive the trusted user identity. A client-provided `ApplicationContext` is not proof of identity.
- Enforce organization membership, permission and tenant isolation. Supabase RLS, if used, remains mandatory defense in depth.
- Validate the received transport envelope's advertised protocol/schema/digest capabilities and recompute the digest over the exact received canonical bytes before decoding.
- Claim the complete unique key `(user_id, organization_id, operation_id)` using a database-enforced uniqueness or equivalent serializable primitive.
- For a new key, apply every domain mutation and persist the immutable receipt atomically.
- For an existing key with the same digest, return the original receipt as `AlreadyApplied` and do not repeat domain mutations.
- For an existing key with a different digest, return `PayloadMismatch` without overwriting the original receipt or applying domain mutations.
- On any failure before commit, roll back both domain writes and receipt insertion.

A read-then-write deduplication check outside the transaction is insufficient. Concurrent duplicate requests must serialize through the unique key; a losing transaction must read the committed receipt for that exact key. If no receipt exists because the competing transaction rolled back or its result is ambiguous, the adapter must retry safely or return a retryable error, never report a fabricated success.

## Required adapter conformance tests

The first production adapter is not complete until these tests run against its real transactional database engine. In-memory fakes can verify core orchestration, but they cannot prove unique-index behavior, transaction isolation, rollback, or driver commit semantics.

### Concurrent duplicate delivery

Run two independent database connections and transactions against the same complete idempotency key:

1. **Same key, same digest, overlapping requests:** exactly one domain mutation and one immutable receipt may commit. Both callers must eventually observe the same receipt; the losing caller must not manufacture a second revision or timestamp.
2. **Same key, different digest, overlapping requests:** at most one digest may own the key. The other request must receive `PayloadMismatch`; its domain mutation must not commit.
3. **Winner rolls back while duplicate waits:** the waiting request must be able to become the sole successful applier, or return a classified retryable/unknown result. It must never return a success receipt for the rolled-back transaction.
4. **Three or more simultaneous same-key requests:** the invariant remains one committed mutation and one receipt, independent of request scheduling.
5. **Different organizations with the same operation ID:** they must remain independent because organization and user are part of the unique key; no cross-tenant receipt or data may leak.

Tests must assert durable database state after all transactions finish, not only the values returned by mocked port methods. Where possible, coordinate the overlap with explicit barriers rather than sleeps so the race is reproducible.

### Lost commit confirmation

Use a fault-injection boundary around the database driver's commit call:

1. Allow the database to commit domain writes and the idempotency receipt.
2. Simulate loss of the connection/confirmation before the application receives the successful commit result.
3. Assert the application reports an unknown outcome, not confirmed rollback and not confirmed success.
4. Re-submit the exact same user, organization, operation ID and digest.
5. Assert the original immutable receipt is returned and the domain mutation count remains exactly one.

Add the complementary case where the first transaction is confirmed rolled back before replay: the replay may apply once and must create exactly one receipt. Also test an interruption where the adapter cannot establish whether the first transaction committed; it must remain unknown until replay/reconciliation resolves it.

The fault injector must be placed at a boundary that accurately represents the selected driver's behavior. A test that merely makes a fake `commit()` return an error without first committing the database does not simulate lost commit confirmation.

### Required assertions for every case

- Complete unique key is `(user_id, organization_id, operation_id)`.
- Receipt digest equals the digest of the committed canonical payload.
- A replay returns the original receipt byte-for-byte / field-for-field, including original revision and timestamp.
- Domain mutation count and receipt count agree with the expected single-apply outcome.
- No failed or mismatched transaction leaves partial domain writes.
- No query or returned value crosses the authenticated organization scope.
- The tests run repeatedly under the database's supported isolation level and with the actual production driver version.

Record database engine/version, driver/version, isolation level, unique constraint definition, and the observed commit-error classification with the test results. These are adapter evidence, not assumptions the shared core can make.

## Receipt invariants

A committed receipt is immutable and binds the complete user/organization scope, operation ID and payload digest. Its server revision and acknowledgement timestamp are assigned by the transaction that first commits the operation. Replays return that same receipt, not a newly generated revision or timestamp.

The client must still validate the receipt against its original local scope, operation ID and digest before acknowledging its outbox entry.

## Current implementation boundary

The core orchestration and port contracts are implemented. This repository does not yet contain a production server adapter proving database uniqueness, transaction rollback, concurrent delivery behavior, trusted identity derivation or Supabase RLS. These guarantees remain release blockers until an adapter has real database integration tests. No Supabase schema, policy or data changes are authorized by this contract.
