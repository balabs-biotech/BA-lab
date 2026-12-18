# CultureOps synchronization capability contract

Status: normative application contract, version 1 proposal.

This document defines how Android and Web discover server compatibility before sending synchronization operations. It is transport-neutral and does not define an HTTP route, Supabase RPC, database schema, or authentication SDK.
The immutable payload metadata and safe evolution rules are defined in [the payload evolution contract](sync-payload-evolution-contract.md). That contract records the current partial implementation: Rust and SQLite can persist metadata for explicitly versioned operations, while legacy rows remain unversioned, legacy callers still exist, and IndexedDB persistence plus digest-to-canonical-payload verification remain incomplete. Do not enable multi-version delivery until those gaps are closed.

## 1. Purpose and trust boundary

Capability discovery answers only: "Which synchronization protocol and payload formats can this server process, and within which published limits?"

It does not:
- authenticate a user or prove that a session is valid;
- authorize access to an organization, record, or operation;
- reserve capacity or guarantee that a later operation will succeed;
- replace per-operation validation, authorization, idempotency, or receipt checks.

The endpoint must not disclose private organization or record information. It may require an authenticated session, but its response is deployment capability metadata, not a permission grant. The server still derives user identity from the verified session and independently authorizes every submitted operation.

## 2. Capability document

A successful capability response must contain:

| Field | Meaning | Validation |
|---|---|---|
| `capability_document_version` | Schema version of this capability response | Required, non-zero, understood by client |
| `supported_protocol_versions` | Exact protocol versions accepted by this server | Required, non-empty, unique, non-zero |
| `payload_schemas` | Supported schema versions grouped by stable operation/payload kind | Required; each list unique and non-zero |
| `batch_supported` | Whether the server accepts multi-operation envelopes | Required boolean |
| `max_batch_operations` | Maximum number of operations in one batch | Required positive integer; must be 1 when batching is false |
| `max_batch_encoded_bytes` | Maximum uncompressed UTF-8 encoded request-envelope size | Required positive integer |
| `max_operation_payload_bytes` | Maximum uncompressed UTF-8 encoded payload size for one operation | Required positive integer |
| `digest_algorithms` | Supported digest algorithm and canonicalization identifiers | Required, non-empty, explicit identifiers |
| `response_features` | Explicitly supported response semantics, including per-item results and not-processed markers | Required feature identifiers; unknown features are not assumed |

The byte limits apply to the uncompressed UTF-8 encoding of the complete request envelope and of each payload respectively, before transport compression. The client must measure the actual serialized representation it sends; an estimate based on character count is insufficient.

The capability document must be internally consistent: an advertised batch limit cannot exceed the server's actual configured limit, every advertised payload schema must have a corresponding validator, and every advertised digest/canonicalization pair must be implemented by the server.

Unknown fields may be ignored only if the capability document version's compatibility rules explicitly permit it. An unknown document version or malformed/inconsistent required field makes the response unusable; the client fails closed and sends no operations.

## 3. Client negotiation algorithm

At the start of each online synchronization run, the client must:

1. Establish a verified session and capture one immutable user/organization scope for the run.
2. Fetch the capability document from the intended server environment.
3. Validate the document version, required fields, uniqueness, positive limits, and internal consistency.
4. Select the highest protocol version in the intersection of the client's implemented versions and the server's exact advertised list. Do not infer support for intermediate versions from a range.
5. For each pending operation, select only the payload kind, schema version and digest/canonicalization pair durably pinned to that operation and advertised by the server. The client must not silently rewrite queued payloads to a newer schema.
6. If an operation lacks proven historical schema/digest metadata, pause it; do not infer metadata from the current app version or compute a replacement digest from a reserialized object.
7. If batch support is advertised, construct only batches within both published limits and the ordered partial-delivery rules in the synchronization response contract. Otherwise send one operation per request.
8. Begin delivery only after all applicable checks succeed. The server repeats protocol, schema, digest, scope, and authorization checks on every request.

If there is no common protocol version, no supported schema for a pending operation, no compatible digest/canonicalization pair, or no usable capability document, pause delivery for the affected queue. Preserve all pending payloads and identifiers. Surface a typed compatibility diagnostic; do not discard, relabel, or automatically regenerate operations.

A client may continue creating local work while offline or while compatibility is unavailable, subject to local domain validation. Such work remains queued and is not delivered until negotiation succeeds.

## 4. Version selection and compatibility

- Protocol versions are exact identifiers. A client must not send version N merely because the server advertises N+1.
- A server may advertise multiple protocol versions during a staged rollout. It must retain each advertised implementation for the duration of that advertisement.
- A payload schema version is pinned to the queued operation. Upgrading the application does not mutate the historical operation's schema or digest.
- If an old queued schema is no longer supported, the operation remains preserved and blocked pending an explicit migration/replacement policy. A replacement is a new operation with a new ID and a traceable relationship to the original; it is not an in-place edit.
- A newer client talking to an older server must select a mutually supported protocol/schema or pause. It must never downgrade by guessing.
- A server that removes support for a version must stop advertising it before rejecting new requests for it. The retirement policy and minimum support window must be published before release; no duration is assumed by this contract.
- Capability negotiation is repeated for each new online sync run and after an environment, endpoint, or authenticated-session change. A previously fetched document is not an authorization cache.

## 5. Limit handling

The client must obey the smallest applicable limit advertised by the server and imposed by its own implementation.

- If batching is unsupported, use single-operation requests.
- If a queue prefix exceeds the batch count or byte limit, split it into smaller contiguous prefixes without reordering, changing payload content, changing schema versions, or generating new operation IDs.
- If one operation exceeds `max_operation_payload_bytes`, do not split or truncate its domain payload. Preserve it and surface a typed size/compatibility error for explicit product handling.
- If a request is rejected as oversized despite being within the advertised limits, treat this as a capability/configuration mismatch. Do not repeatedly send the same oversized envelope; preserve its identity and stop the run while reporting diagnostics.
- Limits are deployment configuration. They must not be hard-coded as universal protocol constants in the Rust domain core.

## 6. Failure behavior

| Condition | Client behavior |
|---|---|
| Capability request unavailable or transiently fails | Do not start delivery; retain queue and retry discovery with bounded backoff |
| Authentication fails during discovery | Pause the captured scope; do not switch credentials mid-run |
| Unknown capability document version | Fail closed; retain queue; report client/server compatibility |
| No common protocol version | Pause delivery; do not guess or downgrade |
| Unsupported queued payload schema | Keep that operation and later ordered work pending; require explicit migration/replacement |
| Invalid or contradictory limits | Reject the capability document and send nothing |
| Server capability changes during deployment | Server validates each request; incompatibility response stops the run and triggers fresh discovery |
| Session or organization changes | Cancel the run and require a new verified context and negotiation |

A capability response never guarantees that the session remains valid until the batch is applied. Session validity, membership, and permission are checked at the operation's authorization boundary.

## 7. Server implementation requirements

- Publish only capabilities implemented by the currently serving deployment.
- Validate the capability document against the same configuration used by request validators and batch limits.
- Validate every request independently; do not trust the client's selected version or declared digest.
- Treat the declared payload kind, schema version, digest algorithm, canonicalization identifier, exact canonical bytes, and digest as one immutable payload identity. Validate that the exact received bytes hash to the declared digest before decoding or applying them.
- Reject unsupported digest algorithms, canonicalization identifiers, payload kinds, and schema versions before domain writes. The server must decode the domain payload from the validated canonical bytes; a separately serialized logical payload must never override or disagree with those bytes.
- Bind idempotency to the verified user, requested organization, operation ID, and verified digest. A repeated key with the same digest returns the original durable receipt without repeating writes; the same key with a different digest is rejected without overwriting the receipt or applying any writes.
- Commit the domain change and the durable idempotency receipt in one transaction protected by a database uniqueness/serialization primitive. A read-then-write absence check outside that transaction is insufficient.
- Return a stable typed incompatibility response when a request uses an unsupported protocol, schema, digest, or batch feature.
- Do not partially apply a batch rejected by preflight checks such as unsupported protocol, invalid envelope, duplicate operation IDs, or size/count limit violations.
- During rolling deployments, every server instance behind the endpoint must honor the advertised compatibility set. If that cannot be guaranteed, the capability endpoint must advertise only the safe intersection across active instances.
- Do not advertise a feature until its server implementation and required contract tests are deployed.

## 8. Acceptance tests

Before enabling capability negotiation, tests must prove:

1. A valid capability document is parsed and all required fields are validated.
2. Unknown document versions, missing fields, duplicate versions, zero limits, and contradictory limits fail closed.
3. Protocol negotiation selects the highest exact common version and never assumes range support.
4. No common protocol version prevents any operation request from being sent.
5. A queued payload schema remains unchanged across application upgrade and negotiation.
6. Unsupported queued schemas remain preserved and block ordered delivery.
7. Batch-disabled capability causes single-operation delivery.
8. Count and encoded-byte limits split only contiguous queue prefixes without changing operation identity or payload bytes.
9. A single oversized operation is retained and is not truncated or silently rewritten.
10. A session/scope change invalidates the run and requires fresh negotiation.
11. Every request is still independently authorized and validated even after successful capability discovery.
12. Rolling-deployment capability output is the safe intersection of active server instances.

These tests belong in the capability parser and client/server contract suites. They do not prove database idempotency or authorization-race safety; those retain their separate integration test requirements.
