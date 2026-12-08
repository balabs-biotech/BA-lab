# Sync worker implementation plan

Status: implementation plan for the first platform-independent worker.
Target branch: `cultureops-next/rust-first`.
This document does not claim that a production worker or network transport exists.

## Goal

Implement one deterministic, single-operation delivery loop per authenticated
user/organization scope. The worker must reuse the existing core scheduler,
SQLite lease contract, capability validation and receipt validation. It must
not duplicate business rules or put network dependencies in the core crate.

## Architecture boundary

Create a new workspace crate, `cultureops-sync-runtime`, only after the
contract tests below are agreed and the public APIs are sufficient.

The crate is the orchestration boundary. It may depend on
`cultureops-core`; it must not depend on Android SDKs, browser APIs, Supabase
SDKs, or UI crates. Platform adapters provide:

- a verified immutable `ApplicationContext`;
- a clock returning a non-negative Unix timestamp;
- a cryptographically secure owner-token provider;
- a bounded lease policy and a request deadline strictly shorter than it;
- a local unit-of-work and `OfflineSyncQueuePort` adapter;
- a transport implementation;
- a capability document captured once for the run.

The core remains free of clocks, randomness, network I/O and platform
schedulers.

## First implementation slice

### 1. Read and schedule

- Derive `LocalStorageScope` from the captured context.
- Read `pending_entries` in stable FIFO order in a local transaction.
- Commit/close the read transaction before attempting a claim.
- Call `decide_next_sync_delivery` with the same scope, timestamp, retry policy
  and server minimum delay.
- Return `Idle` or `WaitUntil` without generating a token or opening transport.
- For `Dispatch(id)`, select only that exact FIFO head from the snapshot.

### 2. Claim before network

- Ask the runtime token provider for a fresh unpredictable token.
- Construct `SyncDeliveryLease::from_duration`; reject invalid timestamps,
  non-positive duration, overflow and durations above the runtime maximum.
- Open a new local transaction and call `claim_delivery` with the exact scope,
  lease and captured timestamp.
- Commit the claim transaction before any transport method can be invoked.
- If claim returns false, send nothing and reload/reschedule; do not spin.
- If claim commit is ambiguous, send nothing. Re-read durable state and use
  `decide_ambiguous_sync_claim_recovery`; never infer rollback from a generic
  commit error.

### 3. Prepare and dispatch

- Construct the envelope only from the claimed operation's pinned canonical
  bytes, schema identity and digest. Never reserialize the logical payload.
- Validate the envelope against the capability snapshot and recompute its
  digest immediately before dispatch.
- The request deadline must be shorter than the lease duration with a safety
  margin for response validation and the local outcome commit.
- Dispatch only the claimed operation ID and the exact user/organization scope.
- The server must independently authenticate, authorize, validate capability
  and digest, enforce idempotency and commit domain writes plus immutable
  receipt in one real database transaction.

### 4. Validate and persist outcome

- Correlate every response to the exact operation ID and captured scope.
- Accept success only after the core receipt validator confirms scope, ID,
  digest, positive server revision and non-negative acknowledgement timestamp.
- Persist success with `acknowledge_claimed` in a new transaction and commit
  before reporting completion.
- Persist a typed conflict with `mark_conflict_claimed`; stop this scope for
  explicit resolution.
- Unauthorized, retryable, timeout, disconnect, malformed, truncated,
  unsupported and unknown outcomes must not be acknowledged. Preserve the
  operation identity and let the lease expire under the current contract.
- If the outcome commit is ambiguous, inspect the durable phase using a fresh
  transaction and `decide_ambiguous_sync_acknowledgement_recovery`. Reload the
  complete FIFO before any retry.

## Required test-first sequence

1. **Runtime policy unit tests:** invalid clock, token-provider failure,
   maximum lease bound, request-deadline/lease relation and overflow.
2. **Worker ordering tests:** no transport call before a confirmed claim commit;
   no call after declined claim; only one FIFO head per run.
3. **Scope tests:** context/account/organization changes stop the run; no
   pending operation can be retargeted to a new identity.
4. **Response tests:** wrong ID, scope, digest, revision, timestamp, unknown
   status and malformed envelope never acknowledge.
5. **Crash tests:** claim commit ambiguous, crash after claim/before send,
   timeout after server commit, late response after lease expiry, ambiguous
   local acknowledgement commit.
6. **SQLite integration tests:** use the real adapter and independent
   connections for claims, ownership and durable phase recovery.
7. **Server adapter conformance tests:** use the actual transactional database
   and driver for concurrent duplicate keys, payload mismatch, rollback,
   lost commit confirmation and tenant isolation.

## Deliberately deferred

- Android background scheduling and lifecycle integration.
- Browser/IndexedDB worker integration.
- Batch transport.
- Lease renewal or early release.
- New terminal rejection/pause states.
- Supabase schema, policies or data changes.
- Automatic conflict resolution.

These are separate decisions and must not be simulated inside the first worker.

## Completion gate

The first runtime slice is complete only when its focused tests and the full
workspace checks pass in CI, and when the test suite proves that no network
request occurs before the durable lease claim. A green core-only build is not
evidence of a production worker.
