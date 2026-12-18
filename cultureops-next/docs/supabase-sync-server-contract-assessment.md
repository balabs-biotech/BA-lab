# Supabase sync-server contract — compatibility assessment

**Status:** architecture preparation only; no sync endpoint or database change is authorized by this document.  
**Scope:** compare the existing BAL-JSON ingestion path with the requirements of the CultureOps Next offline-sync worker.

## Decision

The existing `bal-json-ingest` Edge Function and `ingest_bal_json_record` PostgreSQL RPC are a useful implementation precedent, but they are **not** a compatible server adapter for the Next sync worker. Do not point `SyncTransportPort` at this endpoint, reuse its receipt as a sync acknowledgement, or modify its schema to make it appear compatible.

The Next worker requires a distinct, explicitly versioned server contract and a separate adapter. The existing BAL-JSON import remains unchanged.

## What the existing BAL-JSON path proves

Inspected on the `cultureops-next/rust-first` branch:

- `supabase/functions/bal-json-ingest/index.ts`
- `supabase/migrations/20261111160000_add_bal_json_atomic_ingestion.sql`
- `scripts/test-bal-json-import-ui.mjs`

The current ingestion path establishes these patterns:

1. **Authenticated caller:** the Edge Function requires a Bearer token, creates a Supabase client carrying that token, and validates the user with `auth.getUser()`.
2. **Tenant membership:** the PostgreSQL RPC checks `private.is_org_member(organization_id)`; the Edge Function also scopes biological/environmental reference lookups to the submitted organization.
3. **Bounded input:** the Edge Function enforces a 64,000-byte body limit and validates the BAL-JSON schema before invoking the RPC.
4. **Idempotent transaction:** `private.bal_json_ingestion_receipts` is keyed by `(organization_id, record_id)`. The RPC inserts the receipt, performs the domain write, and records `event_id` in one PostgreSQL transaction.
5. **Payload-reuse protection:** reusing the same record ID with a different SHA-256 digest or record type is rejected.
6. **Duplicate handling:** a replay with the same ID and digest returns the prior event ID instead of creating a second domain event.

These are reusable design principles, not a wire protocol for sync.

## Why it is not the Next sync contract

| Requirement from the Next worker | BAL-JSON ingestion today | Assessment |
|---|---|---|
| Stable sync operation ID and complete local scope (user + organization) | Receipt key is organization + BAL-JSON record UUID; user identity is authenticated but not part of the receipt key | Not equivalent |
| Exact versioned canonical payload bytes and digest | Hash is computed over the raw BAL-JSON request string | Canonicalization contract differs and is not interchangeable |
| Negotiated protocol, payload schema, digest/canonicalization capabilities | BAL-JSON schema validation is local to that import contract | Not implemented for sync |
| Atomic application of one sync operation and durable sync receipt | BAL-JSON receipt and domain event share a transaction | Useful precedent, but different receipt identity and result |
| Receipt correlated to operation ID, scope, digest, positive server revision and acknowledgement timestamp | BAL-JSON returns `inserted/duplicate`, `record_id`, and `event_id` | Does not satisfy the Rust receipt validator |
| Typed applied / conflict / permanent rejection / transient / authorization outcomes | Import maps a limited set of SQL errors to HTTP errors | Not a complete sync outcome taxonomy |
| Replay of the exact original sync acknowledgement after lost response | BAL-JSON replay returns the existing event ID | Not the same acknowledgement contract |
| Server-side concurrency tests using independent PostgreSQL connections | Existing UI contract test checks static integration and client behavior | Does not prove PostgreSQL transaction/concurrency guarantees for sync |

## Required contract before implementing the adapter

The server-side contract must be approved against the actual Rust types in `cultureops-core`, especially `SyncTransportEnvelope`, `SyncServerResponse`, and the receipt validation rules. At minimum it must specify:

1. **Authentication and identity:** how the Edge Function validates the JWT; how the authenticated user and organization scope are derived; how membership and permissions are checked. Never trust a client-supplied user ID or organization membership claim.
2. **Request envelope:** exact protocol version, operation ID, user/organization scope, payload kind and schema version, canonicalization identifier, digest algorithm, digest, and exact payload bytes. Limits and unknown-field behavior must be explicit.
3. **Server verification:** recompute the digest from received bytes; validate protocol/schema/capabilities; reject unsupported or malformed requests before domain mutation.
4. **Idempotency:** define the unique key and a database uniqueness constraint. Same key + same scope + same digest must return the original durable result. Same key with a different scope, schema identity, or digest must be rejected as key reuse.
5. **Atomicity:** authorization, idempotency reservation, domain mutation, and durable receipt creation/update must be in one PostgreSQL transaction. A receipt must never commit without its domain mutation, or vice versa.
6. **Receipt shape:** the applied result must return the exact operation ID, scope, digest, server revision, and acknowledgement timestamp expected by the Rust validator. A replay must return the same durable receipt, not manufacture a new revision or timestamp.
7. **Outcome taxonomy:** define stable typed codes for applied/already-applied, conflict, permanent rejection, retryable failure, and authorization/session failure. Define which errors are safe to retry and how any retry delay is represented.
8. **Concurrency semantics:** specify behavior for two concurrent requests using the same idempotency key and for distinct operations targeting the same domain record. The database constraint/locking behavior, not an Edge Function in-memory check, is authoritative.
9. **Observability and privacy:** correlation IDs and safe diagnostic codes may be logged; bearer tokens and raw sensitive payloads must not be logged.

## PostgreSQL conformance test matrix

These tests belong to a dedicated server integration suite and must execute against the actual PostgreSQL migration/function implementation, not a Rust fake or a static source regex.

| Case | Setup | Required assertion |
|---|---|---|
| First apply | Valid authenticated member, new operation ID | One domain mutation and one durable receipt commit |
| Exact replay | Same scope, operation ID, schema identity, and bytes | Original receipt returned; no second domain mutation |
| Concurrent exact replay | Two independent PostgreSQL connections submit the same operation concurrently | Exactly one domain mutation; both callers converge on the same durable receipt |
| Key reuse | Same operation ID, different digest or schema identity | Typed permanent rejection; original receipt and domain state unchanged |
| Cross-tenant attempt | Authenticated user is not a member of submitted organization | Authorization denied; no receipt and no domain mutation |
| Scope substitution | Same operation ID presented under a different user/organization scope | Rejected; no cross-scope receipt disclosure |
| Invalid digest | Payload bytes do not match submitted digest | Rejected before domain mutation |
| Unsupported protocol/schema | Version or payload kind not supported | Typed permanent rejection; no mutation |
| Domain conflict | Valid operation conflicts with current domain state | Durable typed conflict result; no false applied receipt |
| Transaction rollback | Force domain write or receipt update to fail | Neither receipt nor domain mutation remains committed |
| Lost response | Commit server transaction, drop response, replay exact request | Original receipt returned; one domain mutation total |
| Authorization revoked | Membership removed before request | No mutation; authorization result is not cached from an earlier request |

The suite must use isolated fixtures, independent database connections for concurrency cases, and cleanup that does not alter shared production data. It must also prove that the receipt and domain mutation are atomic under rollback.

## Implementation gate

Do not create an Edge Function, migration, table, or RPC until all of the following are available:

- the final request/response schema mapped to the Rust contract;
- an explicit idempotency-key and canonical-byte decision;
- an approved domain-application boundary for each operation kind;
- a test database/CI service capable of running the PostgreSQL conformance matrix;
- migration review confirming no impact on the existing BAL-JSON ingestion path.

Until then, keep the transport behind `SyncTransportPort` and keep the worker disabled in production. This is an intentional safety boundary, not a completed Supabase milestone.
