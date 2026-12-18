# Sync worker lifecycle contract (version 2)

This document defines the runtime boundary for delivering one FIFO outbox operation.
It is a release contract, not evidence that an Android, Web, or Supabase worker exists.
The Rust core remains independent of network clients, clocks, randomness providers,
and platform background schedulers.

## Required inputs captured for one run

Before touching the queue, a worker captures one immutable authenticated
`ApplicationContext` and its complete `LocalStorageScope` (user and organization).
The run must not replace either identity during credential refresh, app resume,
or account/organization switching. A changed or invalid session stops the run;
it never retargets pending work.

The runtime supplies:
- a non-negative wall-clock Unix timestamp, with regression detection;
- a cryptographically strong, fresh owner token for each claim attempt;
- a positive lease duration subject to a runtime-enforced upper bound;
- a request deadline strictly shorter than the lease duration;
- a transport implementation and the server capability snapshot for this run.

The core does not generate randomness, choose lease duration, refresh credentials,
or perform network I/O.

## Single-operation state machine

The v1 worker processes one operation at a time per scope. It must not send a
later operation while the FIFO head is unresolved.

1. **Read.** Load pending entries from the exact authenticated local partition
   in stable enqueue order. Reject a scope mismatch. The snapshot must include
   retry metadata and any persisted lease expiry, but never expose owner tokens.
2. **Decide.** Call `decide_next_sync_delivery`. `Idle` ends the run.
   `WaitUntil(t)` schedules a wake-up no earlier than `t` and ends the run.
   `Dispatch(id)` identifies only the current FIFO head.
3. **Prepare claim.** Generate a fresh unpredictable owner token and build a
   `SyncDeliveryLease` from the current timestamp and bounded duration.
   The lease operation ID must equal the selected head ID.
4. **Claim.** In one local transaction, call `claim_delivery` with the exact
   scope, lease, and claim timestamp. The adapter atomically verifies that the
   row is pending, is still the FIFO head, and has no unexpired owner; it stores
   the claim and increments durable attempt metadata. Commit this transaction
   before any network activity.
5. **Handle a declined claim.** If the adapter returns `false`, send nothing.
   Reload the queue and make a new scheduling decision. Do not spin; if the
   snapshot still reports a live lease, wait until its expiry.
6. **Prepare and send.** Before network dispatch, construct the transport
   envelope from the claimed operation and validate it against the capability
   snapshot captured for this run. Call the core
   `SyncTransportEnvelope::validate_for_dispatch` gate: the exact protocol
   version, payload kind and schema version, digest algorithm/canonicalization
   pair, and payload byte limit must all be advertised, then the digest is
   recomputed over the exact canonical bytes. Unsupported capability or
   integrity mismatch pauses the scope without sending. The server must repeat
   capability and digest validation against the bytes actually received. Only after a confirmed successful claim commit
   may the worker send the exact operation ID, scope, schema identity, canonical
   payload bytes and digest captured from the claimed row. It must not serialize
   a different payload, regenerate the operation ID, or mix another scope into
   the request. The server repeats capability/schema/digest checks; client-side
   negotiation is not a trust boundary.
7. **Validate.** Correlate the response to the exact operation. A success is
   valid only after the core receipt validator confirms scope, operation ID,
   digest, positive server revision and valid acknowledgement timestamp.
   A conflict must correlate to the same operation ID. Unknown response codes,
   malformed envelopes, mismatched IDs/digests/scopes, truncated responses and
   missing item results are not success.
8. **Persist outcome.** In a new local transaction, use only the owner-checked
   outcome method for this lease. A validated success uses
   `acknowledge_claimed`; a validated conflict uses `mark_conflict_claimed`;
   a permanent rejection uses `mark_rejected_claimed` with its typed rejection
   code. The adapter must atomically verify the same owner token and that the
   lease is still live at the outcome timestamp, then persist the terminal state
   and clear the claim. Commit before reporting completion to the runtime.
9. **Stop or continue.** Continue to the next FIFO head only after the previous
   outcome commit is confirmed. Any ambiguous local commit result stops the
   run; reload state rather than assuming either success or failure.

## Outcome handling

| Observation | Required local behavior | Worker behavior |
|---|---|---|
| Valid applied/already-applied receipt | Owner-checked acknowledgement | Continue only after commit |
| Valid conflict for this operation | Owner-checked conflict transition | Stop this scope for explicit resolution |
| Unauthorized/session invalid | Preserve pending operation and claim until expiry | Pause this scope; do not refresh into another identity |
| Retryable server response | Preserve pending operation and retry metadata; do not acknowledge | Stop; retry after retry deadline and lease expiry |
| Timeout, disconnect, truncated or otherwise unknown response | Preserve exact operation identity and payload; do not acknowledge or mark conflict | Stop; replay later with same ID and digest |
| Permanent rejection or unsupported payload | Persist a distinct terminal `Rejected { code }` phase and retain the original operation plus diagnostic code; never acknowledge it | Pause this scope; require an explicit corrected replacement/new operation before resuming |
| Claim returns false | No network request and no attempt-side action by the worker | Reload and reschedule |
| Owner-checked outcome rejected because lease expired/replaced | Do not fall back to legacy acknowledge/conflict methods | Stop; a later owner replays the same operation |

A transport-level HTTP success is not an application acknowledgement. Only a
validated typed success receipt followed by a committed owner-checked local
transition completes delivery.

The core lifecycle has terminal acknowledgement, conflict, and permanent
rejection states. A permanent rejection is recorded separately from conflict
state, with its typed code and timestamp; it is terminal and excluded from
automatic retry while retaining the original outbox payload for diagnosis.
Unauthorized, retryable, and unknown outcomes remain pending and their lease
is allowed to expire. There is still no lease-release operation. A runtime
must not emulate release by calling legacy methods against a claimed row.

## Crash and ambiguity rules

| Crash/failure boundary | Recovery rule |
|---|---|
| Before claim transaction begins | No attempt was claimed; normal scheduling resumes |
| During claim transaction before commit | No request may be sent; transaction rollback is expected |
| Claim commit result is ambiguous | Do not send; reload conservatively and wait for any persisted lease to expire |
| After claim commit, before network send | Attempt remains durably consumed; lease expires and the same operation is retried |
| During request / response lost | Outcome is unknown; keep the same ID, bytes and digest and replay after lease expiry |
| Server commits, client crashes before local acknowledgement | Replay the same idempotency key; server returns the original durable receipt |
| Response arrives after lease expiry or replacement | Owner-checked local outcome must fail; do not use an unclaimed legacy outcome |
| Local outcome commit is ambiguous | Stop and reload; server idempotency makes replay safe |
| After acknowledgement commit | Operation is terminal locally and must not be sent again |
| After permanent rejection commit | Rejection code and terminal phase survive restart; operation is excluded from automatic retry |

The runtime must never clear retry metadata, change payload identity, generate a
replacement ID for an ambiguous outcome, or acknowledge based on an uncommitted
local transition.

### Resolving an ambiguous claim commit

A claim transaction contains both the ownership fields and the attempt metadata.
They must be treated as one atomic state transition. If `commit()` returns an
error, the worker must not send the request, even if the adapter cannot tell
whether SQLite made the commit durable. The transaction object is consumed by
the commit API; cleanup/rollback after an error is not proof that the claim was
not committed.

Recovery must use a fresh transaction/connection and the same scope:

- If the row has a persisted lease expiry, do not send. Wait until that expiry
  and then reload and claim again. The pending snapshot intentionally does not
  reveal the owner token.
- If there is no persisted lease and the attempt count is unchanged from the
  pre-claim snapshot, the claim did not become durable; after reloading and
  re-running the scheduler, a fresh claim may be attempted.
- If attempt metadata changed but no lease is visible, or the row cannot be
  read consistently, stop the scope and emit a diagnostic. Do not guess, reset
  counters, or bypass the queue through a direct transport call.
- If the fresh read itself fails, remain paused and retry the read later. A
  storage error is not evidence that the claim was rolled back.

The same conservative rule applies to an ambiguous outcome commit: reload the
row before deciding whether it is still pending or already acknowledged. Server
idempotency remains necessary because a committed server operation may be
replayed when local acknowledgement was not durably observed.

The core helper `decide_ambiguous_sync_claim_recovery` encodes the local
snapshot decision without exposing owner tokens: a live lease yields
`WaitUntil`; an expired lease or unchanged attempt count with no lease yields
`ReevaluateQueue`; missing/replaced rows or changed attempt metadata without a
lease yield `Pause`. `ReevaluateQueue` is not permission to send directly: the
runtime must reload the complete FIFO snapshot and run the normal scheduler.

### Resolving an ambiguous acknowledgement commit

A successful server receipt does not prove that the local acknowledgement
transaction committed. If the local commit result is ambiguous, stop the worker
and inspect the durable lifecycle phase using a fresh transaction/connection.
The read must distinguish an acknowledged row, a still-pending row, a conflict,
and a missing/unreadable row; an empty pending-list result alone is insufficient
because it cannot distinguish acknowledgement from conflict or deletion.

The core helper `decide_ambiguous_sync_acknowledgement_recovery` maps that
phase read to conservative decisions:

- `Acknowledged` means `CompleteLocally`: do not send this operation again.
- `Pending` means `ReevaluateQueue`: reload the complete FIFO and use normal
  retry/lease scheduling. If it is dispatched again, preserve the exact
  operation ID, canonical payload bytes, schema identity and digest. Server
  idempotency must return the original receipt rather than apply the change twice.
- `Conflicted` or `Rejected`, missing, or unreadable state means `Pause`:
  do not infer acknowledgement and do not silently replace or discard the operation.

The SQLite adapter now exposes `sync_operation_phase` for a scope-bound read
inside a caller-owned fresh transaction. It distinguishes `Pending`, `Acknowledged`, `Conflicted` (including its
conflict kind), `Rejected` (including its typed rejection code), and a missing
row. The method intentionally returns a phase *kind*, not a terminal timestamp:
schema v9 persists the rejection timestamp in its dedicated table, while
acknowledgement/conflict timestamps are not stored in the outbox phase read. The SQLite tests cover a committed acknowledgement after restart, a rolled-back
acknowledgement remaining pending after restart, conflict versus missing,
foreign-scope rejection, and a permanent rejection surviving a store close/reopen
while disappearing from both pending queue views. Runtime recovery after an
ambiguous commit still needs broader worker-level integration; it must use this
read and reload the complete FIFO before any retry.

## Lease timing and clock rules

- The configured request deadline must be strictly shorter than the lease
  duration, with a safety margin for response validation and local commit.
- If the request may outlive the lease, the runtime must treat a late response
  as unknown; it cannot extend ownership retroactively.
- No lease renewal exists in the current adapter contract. Do not simulate one
  by writing the claim columns outside the shared port.
- A wall-clock regression, negative timestamp, duration overflow, or invalid
  lease configuration pauses delivery and emits a diagnostic. Never wrap,
  reset the attempt count, or shorten an existing lease.
- The scheduler's next wake-up is the maximum of the local/server retry
  deadline and persisted lease expiry. FIFO order remains strict.

## Batch transport

Batching is not enabled by this single-operation lifecycle definition. If a
future runtime batches operations, it must preserve a contiguous FIFO prefix,
process and commit item outcomes in order, stop at the first non-success, and
keep per-operation claims and receipts independently correlated. A batch-level
HTTP success cannot acknowledge every item. The batch transport must first
satisfy the separate batch contract and claim semantics; do not infer that a
single head lease authorizes later rows.

## Acceptance tests required before a production worker

1. No transport call occurs before the claim transaction commit succeeds. The SQLite regression test `dropping_an_uncommitted_delivery_claim_leaves_the_operation_claimable` proves that dropping an uncommitted claim transaction rolls back both ownership and attempt metadata; a recovery worker can then claim the same operation. The test `committed_delivery_claim_survives_restart_until_its_exact_expiration` covers the complementary crash boundary: a committed claim and attempt count survive restart, a second worker is denied at t=159, and reclaim succeeds at the exact expiry t=160.
2. A declined claim never sends and causes a reload/reschedule.
3. Two workers racing for one scope produce at most one live owner and one
   network dispatch for the operation. The SQLite integration test
   `simultaneous_workers_on_independent_connections_cannot_both_claim_the_fifo_head`
   starts two independent store connections behind a barrier and asserts exactly
   one successful claim and one durable attempt. The test
   `waiting_worker_claims_fifo_head_after_uncommitted_owner_rolls_back`
   additionally holds an uncommitted claim while a second connection waits for
   SQLite's writer lock; after the first transaction is dropped, the waiting
   worker acquires the lock and claims the same FIFO head. The final row must
   contain only the second worker's attempt metadata.
4. A worker cannot send an operation other than the FIFO head.
5. A scope change during credential refresh stops the run without retargeting.
6. A mismatched success receipt (scope, operation ID, digest, revision or
   timestamp) never acknowledges the row.
7. A stale/expired owner cannot acknowledge or mark conflict, including after
   another worker reclaims the row.
8. Retryable, unauthorized and unknown outcomes never become successful
   acknowledgements; permanent rejection is committed as a distinct terminal
   state and never re-enters automatic delivery. The SQLite integration test
   `sqlite_dispatch_keeps_permanently_rejected_operation_unacknowledged`
   verifies the typed rejection after reopening the database and confirms both
   pending queue views are empty.
9. A lost response after server commit replays the same operation ID and
   digest and accepts only the original validated receipt. The runtime integration test
   `sqlite_worker_transport_error_preserves_claim_until_expiry_then_reclaims_same_operation`
   additionally closes and reopens the SQLite store after a transport error,
   verifies the original pending operation and digest remain durable, waits
   until the persisted lease expiry, and reclaims that same operation under a
   new owner. This proves local restart recovery after a transport error; it
   does not prove server-side idempotency or a concrete network adapter.
10. Crash injection at every boundary in the crash table preserves operation
    identity and does not skip the FIFO head.
11. An ambiguous claim/outcome commit never triggers network dispatch or a
    legacy outcome fallback. Runtime recovery reads durable state through a fresh
    transaction; a live persisted lease blocks dispatch, an unchanged attempt
    count with no lease permits a new claim, and inconsistent/unreadable state
    pauses the scope.
12. A request deadline that is not shorter than the configured lease is
    rejected before claim.
13. A SQLite writer-lock timeout is classified as retryable contention, does
    not consume a sync attempt or mutate the FIFO head, and permits a later
    claim after the competing transaction releases the lock. The storage test
    `writer_lock_timeout_is_retryable_and_does_not_consume_a_sync_attempt`
    exercises the configured busy timeout and verifies the recovered row's
    attempt count, timestamp and lease.

These tests must be implemented at the correct boundary. Core unit tests can
verify pure state decisions and receipt validation. Claim exclusivity and
commit/crash guarantees require SQLite integration tests with independent
connections. Server replay guarantees require integration tests against the
actual server database adapter. Runtime ordering and request-deadline checks
require adapter tests. None of these layers can substitute for another.


### SQLite claim commit with lost confirmation

The integration test `one_shot_worker_recovers_ambiguous_sqlite_claim_commit_without_preparing_or_sending` injects loss of the second worker transaction's commit confirmation (the durable claim). It verifies that the worker waits until the persisted lease expires, performs zero envelope preparations and zero transport calls, then closes and reopens the SQLite database and observes the same pending operation ID, digest, attempt count, attempt timestamp and lease expiry. The test is validated by GitHub Actions **CultureOps Rust Core**, run `48884234445`, on commit `ca68a282e5971e357dcd30ec9ddf9e0a7ef10e9c`; formatting, workspace tests and Clippy all passed with the project's minimum Rust toolchain. This is local SQLite recovery evidence only; it does not approve or implement the proposed network wire contract.


### Recovery after an ambiguous acknowledgement commit

When the acknowledgement transaction reports a commit error, the worker must
re-read the durable operation phase through a fresh transaction and propagate
the recovery decision to the scheduler without dispatching the operation again:

- A durable `Acknowledged` phase returns
  `SyncRuntimeWorkerOutcome::RecoveredAcknowledgement`.
- A still-`Pending` phase returns
  `SyncRuntimeWorkerOutcome::ReevaluateQueue`; the scheduler may reconsider
  the queue using the durable state and normal claim rules.
- A `Conflicted`, `Rejected`, or missing operation returns
  `SyncRuntimeWorkerOutcome::Paused`.

The runtime test `worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending`
asserts these outcomes. This is local durable-state recovery; it does not
establish server idempotency or authorize a wire protocol. GitHub Actions
**CultureOps Rust Core**, run `48898109432`, validated workspace tests,
formatting and Clippy on commit `a8c6f61980269f0a90c03f1d9d57737d9bcf1125`.


### CI validation — rejected phase in ambiguous acknowledgement recovery

The runtime test `worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending` now includes a durable `Rejected { code: InvalidEnvelope }` phase alongside Acknowledged, Pending, Conflicted and missing-row cases. Rejected state must recover as `SyncRuntimeWorkerOutcome::Paused`; it must not trigger another transport call.

The test change is commit `15647b117b129692ed11a40c61beb5938ed4d2c0`. GitHub Actions general CI run `48899883604` completed successfully across all 13 jobs. Its `cultureops-rust` job passed workspace tests, formatting and Clippy with warnings denied. This validates local worker recovery behavior only; it does not implement or approve the server wire contract.


### Transaction de lecture fraîche non commitée — récupération d'accusé ambigu

Le test `acknowledgement_recovery_does_not_accept_a_phase_when_fresh_read_commit_fails` injecte un échec du commit de la transaction de récupération, alors que la lecture en mémoire rapporte `Acknowledged`. Le runtime doit retourner `SyncRuntimeAcknowledgementRecoveryError::Storage` au stade `CommitAcknowledgementRecoveryRead` et ne doit pas transformer le snapshot non confirmé en décision `CompleteLocally`.

Commit `81038e59cb06cbcd7276628afef4cdefab003284`. GitHub Actions **CultureOps Rust Core**, run `48901182570`, et CI générale de PR, run `48901182745` (**13/13 jobs**), ont terminé avec succès. Cette preuve concerne la lecture durable locale uniquement ; elle ne valide ni le serveur ni le contrat wire proposé.
