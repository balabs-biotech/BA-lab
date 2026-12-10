# PostgreSQL server adapter design

Status: implementation design only. This document does not create, apply, or authorize any Supabase schema change.

## Scope and boundary

The current Rust workspace contains the pure `cultureops-core` crate and the device-local `cultureops-storage-sqlite` crate. Neither is a shared server adapter. The shared backend decision remains Supabase/PostgreSQL, but this design is deliberately isolated from the existing Supabase project until an explicit schema-change approval is given.

The future server adapter must implement the core `ApplicationUnitOfWork`, `ApplicationTransaction`, `AuthorizationPort`, and `IdempotentSyncApplyPort` contracts using one PostgreSQL transaction for authorization, idempotency reservation, domain writes, and receipt creation.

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
