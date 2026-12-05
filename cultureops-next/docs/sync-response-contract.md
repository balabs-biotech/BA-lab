# CultureOps synchronization response contract

Status: normative application contract, version 1 proposal.

This document defines the response semantics shared by Android, Web and future desktop clients. It does not define an HTTP framework, Supabase RPC, or database schema.
Capability discovery, exact version selection, payload-schema compatibility and published size limits are defined separately in [the synchronization capability contract](sync-capability-contract.md). Clients must complete that negotiation before online delivery.
Payload schema pinning, immutable canonical content/digests and explicit replacement rules are defined in [the payload evolution contract](sync-payload-evolution-contract.md). The current Rust/SQLite implementation does not yet persist all of that metadata; do not treat the design requirement as an implemented guarantee.

## Envelope

Every response is associated with the request's `protocol_version` and `operation_id`. The server derives the authenticated user from the verified session. The client-supplied organization identifier is a requested scope and must be authorized independently.

A response must never be interpreted as success solely because the transport returned HTTP 2xx. The typed application outcome is authoritative.

## Outcomes

| Outcome | Meaning | Client action |
|---|---|---|
| `applied` | First delivery committed, with a durable receipt | Acknowledge the matching local outbox operation |
| `already_applied` | Same user, organization, operation ID and payload digest were previously committed | Acknowledge using the original receipt; do not reapply |
| `conflict` | Operation cannot be applied against current domain state | Persist conflict locally; stop automatic retries; require explicit resolution |
| `unauthorized` | Session is absent, expired, revoked, or lacks permission for the requested scope/action | Do not retry unchanged; refresh/re-authenticate or surface access denial |
| `retryable_failure` | Server could not determine/commit the outcome due to a transient condition | Keep operation pending and retry under local backoff policy |
| `rejected` | Request is invalid or incompatible and retrying unchanged cannot succeed | Keep diagnostic evidence; do not automatically retry |

## Required response data

### applied / already_applied

Both carry the same durable receipt shape:

- `operation_id`: exact idempotency key from the request.
- `payload_digest`: digest accepted by the server.
- `server_revision`: resulting authoritative revision.
- `acknowledged_at`: server-assigned Unix timestamp.

For `already_applied`, the server returns the original receipt, not a newly generated timestamp or revision.

### conflict

- `operation_id`: operation that conflicted.
- `kind`: stable conflict code, initially `concurrent_modification`, `deleted_remotely`, or `permission_revoked`.
- `current_revision`: optional authoritative revision when meaningful.
- `conflict_reference`: optional opaque identifier for fetching additional conflict context.

A permission failure that is an authorization decision must be returned as `unauthorized`, not as a data conflict. `permission_revoked` is reserved for an already-queued operation whose authorization was revoked after it was accepted locally, where the product needs an explicit resolution record.

### retryable_failure

- `code`: stable machine-readable transient failure code.
- `retry_after_seconds`: optional server hint, non-negative.
- `request_id`: optional diagnostic correlation identifier.

The server hint is a lower bound, not a replacement for client backoff. The client computes the effective delay as the maximum of its local exponential-backoff delay and `retry_after_seconds`; a server hint must never shorten local backoff. The duration is measured from the timestamp of the recorded attempt, not from receipt parsing time. Runtime adapters may add bounded non-negative jitter after this minimum, but must not subtract from it. A value that cannot be represented safely as a retry deadline is treated as a scheduling error and must not wrap or become an immediate retry. No retry hint may cause an immediate retry loop.

### unauthorized

- `code`: stable reason such as `session_expired`, `scope_forbidden`, or `action_forbidden`.
- `reauthentication_required`: boolean.
- Never include credentials, token fragments, or sensitive authorization internals.

### rejected

- `code`: stable reason such as `unsupported_protocol_version`, `unsupported_payload_schema`, `invalid_envelope`, `payload_digest_mismatch`, or `operation_id_payload_mismatch`.
- `field`: optional safe field path for validation errors.
- No automatic retry of an unchanged request.

## State transition rules

1. Only `applied` and `already_applied` may acknowledge an outbox operation.
2. A timeout or lost connection is an unknown outcome, not a rejection. The client retries the same operation ID and identical payload; server idempotency resolves ambiguity.
3. `conflict` moves the local operation out of automatic retry. A retry after user/application resolution uses a new operation ID linked to the original.
4. `unauthorized` never deletes the local operation. It pauses delivery until authentication/authorization is resolved.
   The operation remains bound to its original authenticated user and organization; a later session for another user or organization must never be used to deliver it.
5. `retryable_failure` leaves the operation pending and increments durable attempt metadata.
6. `rejected` leaves the payload available for diagnosis/export, but marks it as requiring correction or a protocol upgrade; it must not be silently discarded.
7. A response whose operation ID or digest does not match the request is a protocol-integrity failure. It must not acknowledge the operation.
8. Client clocks do not define server acknowledgement time or authoritative revisions.
9. Before dispatching an operation over the network, the SQLite client must acquire a scope-bound delivery lease and durably update its attempt counter and timestamp in the same local transaction. The transaction must be committed before network dispatch. A process crash after this commit but before dispatch may conservatively consume an attempt; it must never reset the counter or timestamp on restart.
10. `pending_entries` returns the persisted lease expiry (never the owner token) alongside attempt metadata. The scheduler waits until the later of the retry deadline and lease expiry; after expiry it may attempt to claim the same FIFO head. On startup, the worker reconstructs this decision from durable state, and must not infer a fresh operation from a timeout, process restart, or missing response.
11. Every retry or replay of an uncertain outcome preserves the original operation ID, scope, payload schema version, canonical payload bytes and digest. A new ID is permitted only for an explicit conflict resolution that creates a replacement operation.
12. If attempt metadata cannot be advanced safely (including counter overflow or timestamp regression), the worker pauses that operation and surfaces a diagnostic; it must not wrap, reset metadata, acknowledge, or silently discard the operation.

## Batch delivery protocol (version 1)

A batch is a transport envelope for several independently identified operations. It is **not** a shared database transaction: each operation has its own authorization decision, idempotency key, domain transaction and durable receipt. A batch can therefore be partially applied.

### Ordering and scheduling

- The client selects a contiguous prefix of the pending outbox for exactly one authenticated (user_id, organization_id) scope, preserving the durable queue order.
- The server processes a submitted batch sequentially: it commits one operation's independent transaction before beginning the next operation in that batch. It never runs two operations from the same scope concurrently in version 1.
- The client may submit a contiguous queue prefix as one batch, but it acknowledges each successful item locally in queue order as it validates the item results. It does not submit a later batch for that scope until the current batch response has been handled.
- On any non-success outcome (conflict, unauthorized, retryable_failure, rejected) or protocol-integrity failure, the server stops processing that batch at the first failing item. The client does not skip the failed head operation or send later operations in a subsequent batch.
- Independent scopes may be scheduled separately, but each run captures one immutable scope and credential context. A worker must never mix users or organizations in one batch.
- There is no implicit dependency inference from timestamps, record IDs, payload contents, or arrival order. The FIFO rule is the conservative v1 ordering guarantee. If later requirements need parallelism or dependency graphs, add explicit dependency metadata and a new protocol decision first.

This deliberately accepts head-of-line blocking in v1 to preserve causality without inventing a dependency model.

### Batch envelope and limits

A batch request contains protocol_version; the requested organization_id (the user identity is derived from the verified session); and a non-empty ordered list of operation envelopes, each with its own operation_id, payload schema version, payload and canonical digest.

The server must:
- reject an empty batch and reject duplicate operation IDs within the same batch before applying any operation;
- enforce configured maximum operation count and maximum encoded request size before domain writes;
- validate each operation envelope and digest independently;
- authorize every operation independently; authorization for one item does not authorize another;
- process operations in the supplied order and return an item result for every item it has processed;
- never treat the batch as all-or-nothing unless a future, separately versioned contract explicitly defines that behavior.

The initial numeric limits are deployment configuration, not hard-coded protocol constants. They must be published by the server capability/configuration endpoint before clients rely on them. A server must return a stable rejected outcome for an oversized/unsupported batch without partially applying it. If the transport cannot safely return a complete item-level result, the client treats every unconfirmed item as unknown and replays it using its original operation ID and identical payload.

### Per-operation results and partial completion

- Every item result is correlated by exact operation_id; result order alone is not sufficient for acknowledgement.
- Only a validated applied or already_applied receipt acknowledges that exact local operation.
- The client commits each acknowledgement locally as it validates it. It must not wait for the entire batch to finish before persisting earlier confirmed successes.
- If the response is truncated, missing an item, contains duplicate/unknown IDs, or has a mismatched digest/scope, do not acknowledge the affected or unaccounted operations. Treat their outcome as unknown and replay the same operation identity.
- After the first non-success item, the server must not apply later items in that batch. It returns the stopping item's outcome and marks later items as not_processed (or omits them only if the protocol version explicitly defines omission as not processed). The client leaves them pending and retries only after the blocking item is resolved.
- A not_processed marker is not an operation outcome and never acknowledges, rejects, or increments the attempt count for that later operation.
- not_processed is a batch-envelope scheduling marker, not a seventh SyncServerResponse outcome. The eventual batch transport DTO must represent it separately from the per-operation core response enum; do not add it to the domain outcome enum or treat it as a terminal operation state.
- If the server commits an item but the response is lost, replay of that item returns its original receipt. The client can then continue with the next item in queue order.

### Failure and retry behavior

| Condition | Batch behavior | Local outbox behavior |
|---|---|---|
| All items succeed | Complete the batch | Acknowledge each item with its own validated receipt |
| Item conflict | Stop at that item | Persist conflict; keep later items pending |
| Session expired / authorization denied | Stop at that item | Pause the scope; do not try later items with another identity |
| Transient server or transport failure | Stop; unconfirmed items have unknown outcome | Keep unconfirmed items pending; retry same IDs/payloads with bounded backoff |
| Invalid payload / unsupported schema | Stop at that item | Preserve diagnostic payload; require correction/upgrade; later items remain pending |
| Oversized batch rejected before processing | No item is applied | Split the same ordered queue prefix into smaller batches without changing operation IDs or payloads |
| Client crashes after some acknowledgements | Resume from first still-pending item | Already acknowledged items stay acknowledged; replay ambiguity is resolved by idempotency |

Batch splitting is a transport operation only. It must preserve item order, scope, operation IDs and payload bytes/canonical content. It must not manufacture replacement IDs.

### Batch protocol acceptance tests

Before enabling batch delivery, the client/server contract suite must prove:
1. Empty batches and duplicate operation IDs are rejected before any write.
2. Maximum count and encoded-size checks happen before the first domain write.
3. Two or more successful items produce distinct durable receipts and independently committed outcomes.
4. A failure at item N prevents application of items N+1 onward.
5. A lost response after item N commits is safely replayed with the same ID and returns the original receipt.
6. Client acknowledgement of item 1 remains durable if item 2 fails or the process crashes.
7. Truncated, duplicated, unknown, missing and out-of-order response item IDs cannot cause incorrect acknowledgements.
8. A scope or identity change stops the run and cannot route remaining items under a different session.
9. Splitting an oversized batch preserves exact queue order and operation identity.
10. No item after a conflict, authorization failure, transient failure or rejection is sent until the blocking item is resolved.
## Security and privacy

- The server derives user identity from the authenticated session.
- The server authorizes the user against the requested organization and operation.
- The server validates protocol and payload schema versions before domain writes.
- The server recomputes the canonical payload digest; a client-provided digest is not trusted.
- Authorization, idempotency lookup, domain writes and receipt persistence must share one atomic server-side boundary.
- Error details must not disclose whether unrelated users, organizations, or records exist.

## Identity changes and local outbox isolation

The local outbox is partitioned by the authenticated user and the active organization. This partition is an ownership boundary, not a mutable routing hint.

- Logout pauses delivery and invalidates the in-memory identity context. Pending operations are retained in their original partition unless a separately approved retention action deletes or exports them.
- Account switch and organization switch create a new authenticated context and select a different partition. They do not rewrite, re-sign, or reassign pending operations from the previous partition.
- A sync worker captures one immutable `(user_id, organization_id)` scope for its run. It must not continue a run with a newly refreshed credential belonging to a different user or organization.
- On reconnect, the client may resume only the partition whose user and organization exactly match the verified session context. The server independently revalidates membership and permission on every operation.
- If membership is revoked, the partition remains paused. Do not silently delete pending work or move it to another organization. Export, deletion, and retention are explicit product/data-lifecycle decisions.
- A new action intentionally performed in another organization is a new operation with a new operation ID and a newly authorized payload; it is never a retry or retargeting of the old operation.

These rules apply equally to SQLite on Android and IndexedDB on Web. Local partitioning prevents accidental cross-context delivery but does not replace server authorization.

## HTTP mapping (adapter guidance only)

HTTP status is a transport mapping, not the application contract:

- `applied` / `already_applied`: typically 200 or 201.
- `conflict`: typically 409.
- `unauthorized`: typically 401 or 403.
- `retryable_failure`: typically 429 or 5xx; include `Retry-After` only when a reliable hint exists.
- `rejected`: typically 400, 404 only where disclosure is safe, or 422.
- Unsupported protocol version may use 400 or 426.

The same typed outcomes must be preserved if a future transport does not use HTTP.

## Concurrent duplicate-delivery requirements

The idempotency key is the complete tuple `(authenticated_user_id,
authorized_organization_id, operation_id)`. The database must enforce its
uniqueness; an application-level read followed by an insert is not sufficient.

The adapter's transaction strategy must satisfy all of these cases:

1. **Two identical requests race:** exactly one transaction applies domain
   writes. The other returns `already_applied` with the first transaction's
   exact receipt after that receipt is committed and visible.
2. **Two requests race with different digests:** at most one payload is applied.
   The loser returns `rejected` / `operation_id_payload_mismatch` (or the
   equivalent typed core outcome) and cannot overwrite the winner's receipt.
3. **The first claimant rolls back:** neither domain writes nor a receipt remain.
   A waiting/retrying claimant may then acquire the key and apply its own
   request once.
4. **The winner commits but the response is lost:** a retry with the same key
   and digest returns the original receipt; it does not repeat domain writes,
   increment the authoritative revision, or replace the acknowledgement time.
5. **Different users or organizations use the same operation ID:** their keys
   remain isolated, and no receipt lookup may cross the authenticated scope.

A database adapter must verify its actual unique-constraint and transaction
semantics, including how it handles a uniqueness violation while another
transaction is still uncommitted. A failed insert alone is not proof that a
committed receipt can already be read. If the competing transaction rolls back
or the receipt is not yet visible, the adapter must retry safely or return a
retryable outcome; it must never report success without a validated durable
receipt.

These are server-adapter integration tests, not core-only unit tests. They must
run against the actual database engine and isolation strategy selected for the
server adapter. The current SQLite local outbox tests do not prove this
server-side race behavior.

## Minimum server-adapter concurrency test harness

The adapter test suite must use the production database engine (or the same
engine, version family, transaction isolation, and constraint definitions used
in production). An in-memory fake, SQLite local-store test, or mocked repository
is not an acceptable substitute.

For each race test, use two independent database connections and independent
transactions. Coordinate the workers with barriers/latches so the test can
force overlap at the idempotency-claim boundary; do not depend on sleeps or
scheduler timing. Observe committed domain state and receipt rows from a third
connection after both workers have completed.

Required assertions:

- **Same key, same digest:** one domain application, one durable receipt, two
  successful responses, and byte-for-byte/equality-identical receipt fields.
- **Same key, different digests:** one domain application and one receipt;
  the other request is a payload mismatch, never a second write.
- **Claimant rollback:** inject a failure after claiming the key and before
  commit; assert no domain write and no receipt survive, then prove a later
  request can claim and apply the key.
- **Lost response replay:** commit the first request but suppress its response;
  replay it and assert the original receipt and unchanged domain revision.
- **Scope isolation:** reuse the same operation ID under another authenticated
  user and under another organization; assert independent keys and no
  cross-scope receipt visibility.
- **Concurrent authorization change:** if membership/permission state can
  change concurrently, verify the adapter's transaction/isolation strategy
  cannot apply an operation using stale authorization.

The test report must record database engine/version, isolation level, unique
constraint definition, conflict/claim SQL strategy, and whether a retry opens a
new transaction or safely reuses the current one. A passing core unit test is
not evidence for any of these database-level properties.

## Acceptance criteria before adapter implementation

- Every outcome has a stable Rust representation and explicit serialization name.
- Unknown response codes fail closed; clients must not treat them as success.
- Receipt identity and digest are checked against the pending operation before local acknowledgement.
- Duplicate delivery returns the original receipt.
- Authorization failures never trigger blind retry loops.
- Transient failures preserve the local outbox entry and retry metadata.
- Contract tests cover every outcome, unknown codes, mismatched operation IDs/digests, and replay after an ambiguous network timeout.


## FIFO delivery scheduler contract

The core scheduler is a pure decision function over one scope's ordered pending
entries. The caller supplies the expected complete user/organization scope;
the scheduler rejects the input if **any** entry belongs to another scope,
including entries after the head. The runtime must still load the queue from the
matching authenticated partition; this check is a second defensive boundary.
It considers only the oldest pending entry and returns exactly one of:

- `idle`: the scope has no pending entries.
- `dispatch(operation_id)`: the head entry is due; persist its attempt metadata
  before starting network I/O, then send that exact operation.
- `wait_until(timestamp)`: the head entry is not due; do not skip it to send a
  later entry, even if a later entry has no retry delay.

This strict head-of-line rule preserves enqueue order for operations whose
meaning may depend on earlier local changes. A conflict is removed from the
automatic pending sequence only after it is durably marked conflicted; its
explicit replacement is a new operation and enters the queue at its own
durable enqueue position.

A timeout, connection loss, or unknown delivery outcome does not acknowledge,
conflict, or discard the head entry. It remains pending with the same scope,
operation ID, schema identity, canonical bytes, and digest. Once due, the
worker replays that same operation; server idempotency resolves whether the
first request committed.

The scheduler performs no storage or network I/O and does not own worker
lifecycle, authentication refresh, jitter, or background execution. Runtime
adapters must:
- load pending entries in stable enqueue order for exactly one immutable scope;
- persist the attempt increment and timestamp before dispatch;
- stop the current scope's run on unauthorized, conflict, permanent rejection,
  or any ambiguous local persistence result;
- acknowledge only after validating the exact success receipt;
- retain pending state after retryable failures and ambiguous transport errors;
- apply positive bounded jitter only in the runtime, never shortening the
  computed local/server minimum deadline.

A server-provided retry delay is a minimum for the head operation and is
combined as `max(local_backoff, server_retry_after)`. It is not a reason to
reorder the queue. The adapter must persist any server hint it intends to
honor across process restarts; otherwise it may only apply the hint to the
current in-memory scheduling decision.


## Concurrent local worker ownership

The core now defines `SyncDeliveryOwnerToken` and
`SyncDeliveryLease`, and extends `OfflineSyncQueuePort` with
`claim_delivery`, `acknowledge_claimed` and `mark_conflict_claimed`. Its
`SyncQueueEntry` recovery snapshot also carries an optional lease expiry
without exposing the owner token.
The token is opaque and redacted in Debug output. The core validates that it
is non-empty but does not generate it; each runtime must supply a fresh,
unpredictable token for each claim attempt.

The SQLite adapter implements this shared port on schema version 8.
`claim_delivery` conditionally claims only the oldest pending operation in
the scope, and only when no live owner exists (or the previous lease has
expired). This storage-level guard preserves FIFO even if a runtime mistakenly
asks to claim a later operation. It stores the opaque owner token, expiry
timestamp, attempt increment and attempt timestamp in one SQLite write
transaction. The caller must commit that transaction before starting network
I/O.

The core provides `SyncDeliveryLease::from_duration` to calculate an expiry
with checked arithmetic from a non-negative current timestamp and a strictly
positive duration. The runtime still owns token generation and must enforce a
maximum duration policy; the core does not generate randomness or choose a
lease length. The current adapter does not renew leases. The scheduler waits until the later of the
retry deadline and persisted lease expiry, so it does not poll or dispatch
while another worker's lease is still live. The runtime must keep its request
deadline shorter than the lease or treat a late response as unknown and replay
under a newly acquired lease. Claimed outcomes require the matching token and
a still-live database lease, and clear the lease in the same update as the
terminal state. The legacy `acknowledge`, `mark_conflict` and `record_attempt`
methods are restricted to rows without a claim, so they cannot bypass an
active or expired-but-unreclaimed lease. Lease-aware workers must use the owner-checked
methods on the shared port.

A process restart does not erase the lease. A later worker can reclaim the row
at or after its stored expiry; the stable operation ID, payload and digest do
not change. The shared contract and SQLite implementation are present, but
runtime worker wiring, cryptographically strong token generation,
lease-duration policy, renewal policy and a true multi-process claim race
test remain release gates. IndexedDB must implement the same port semantics
before Web workers can overlap.
