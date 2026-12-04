# CultureOps synchronization response contract

Status: normative application contract, version 1 proposal.

This document defines the response semantics shared by Android, Web and future desktop clients. It does not define an HTTP framework, Supabase RPC, or database schema.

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

The server hint is a lower bound, not a replacement for client backoff. The client must still apply its bounded retry policy and may add jitter. No retry hint may cause an immediate retry loop.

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
5. `retryable_failure` leaves the operation pending and increments durable attempt metadata.
6. `rejected` leaves the payload available for diagnosis/export, but marks it as requiring correction or a protocol upgrade; it must not be silently discarded.
7. A response whose operation ID or digest does not match the request is a protocol-integrity failure. It must not acknowledge the operation.
8. Client clocks do not define server acknowledgement time or authoritative revisions.

## Security and privacy

- The server derives user identity from the authenticated session.
- The server authorizes the user against the requested organization and operation.
- The server validates protocol and payload schema versions before domain writes.
- The server recomputes the canonical payload digest; a client-provided digest is not trusted.
- Authorization, idempotency lookup, domain writes and receipt persistence must share one atomic server-side boundary.
- Error details must not disclose whether unrelated users, organizations, or records exist.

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

## Acceptance criteria before adapter implementation

- Every outcome has a stable Rust representation and explicit serialization name.
- Unknown response codes fail closed; clients must not treat them as success.
- Receipt identity and digest are checked against the pending operation before local acknowledgement.
- Duplicate delivery returns the original receipt.
- Authorization failures never trigger blind retry loops.
- Transient failures preserve the local outbox entry and retry metadata.
- Contract tests cover every outcome, unknown codes, mismatched operation IDs/digests, and replay after an ambiguous network timeout.
