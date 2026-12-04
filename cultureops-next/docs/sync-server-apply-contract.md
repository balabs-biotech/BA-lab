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

## Receipt invariants

A committed receipt is immutable and binds the complete user/organization scope, operation ID and payload digest. Its server revision and acknowledgement timestamp are assigned by the transaction that first commits the operation. Replays return that same receipt, not a newly generated revision or timestamp.

The client must still validate the receipt against its original local scope, operation ID and digest before acknowledging its outbox entry.

## Current implementation boundary

The core orchestration and port contracts are implemented. This repository does not yet contain a production server adapter proving database uniqueness, transaction rollback, concurrent delivery behavior, trusted identity derivation or Supabase RLS. These guarantees remain release blockers until an adapter has real database integration tests. No Supabase schema, policy or data changes are authorized by this contract.
