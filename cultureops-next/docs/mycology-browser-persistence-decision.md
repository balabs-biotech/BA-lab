# Mycology browser persistence — implementation gate

Status: architecture decision; no browser durable storage is implemented by this document.

## Decision

The browser application must use the existing Mycology domain and shared synchronization runtime. It must not introduce a second outbox, a JavaScript-only retry queue, or a browser-specific payload serializer.

The current Android implementation establishes the persistence contract:
- cultivation cycles are stored as a validated register;
- existing event history is append-only;
- each newly appended event is enqueued through the shared `OfflineSyncQueuePort`;
- register persistence and enqueue occur in one local transaction;
- the operation ID, canonical RFC 8785 payload bytes, SHA-256 digest, schema metadata, and tenant scope are pinned at enqueue time;
- the same runtime owns claim/lease, retry, receipt validation, durable acknowledgement, and conflict handling.

## Browser implementation order

1. **WASM runtime composition.** Expose the shared Mycology application/runtime boundary to the browser without reimplementing domain transitions, canonicalization, queue semantics, or receipt validation in JavaScript. The current WASM compile of the Supabase adapter is necessary but does not by itself prove that the complete sync runtime is browser-runnable.
2. **Transactional browser persistence.** Implement an IndexedDB adapter only after the runtime's storage and transaction interfaces are known to compile for the browser. Use a versioned database schema and compound tenant keys including both authenticated user ID and organization ID. A transaction must atomically persist the updated cultivation register and enqueue all newly appended events.
3. **Worker host.** Add a first-party Web Worker host that invokes the same runtime. It may coordinate scheduling and message passing, but must not own a second retry/lease state machine. If the runtime cannot run in a worker, stop and resolve that architectural boundary before shipping offline sync.
4. **Session lifecycle.** Keep authentication credentials separate from operational data. Never put access or refresh tokens in IndexedDB, localStorage, sessionStorage, URLs, logs, or application records. Implement refresh-token rotation and revocation only as a complete, tested lifecycle; until then, the current memory-only session expires on reload.
5. **Lifecycle and data rights.** Define account switch, organization switch, logout, retention, export, and deletion behavior. Logging out must not silently destroy unsynchronized cultivation events. On account/tenant change, data must remain inaccessible outside its original compound scope; deletion/export must be explicit and auditable.
6. **Browser verification.** Test real IndexedDB transaction rollback, concurrent tabs, worker restart, page reload, offline event capture, duplicate delivery, lost RPC response, server rejection after role revocation, and recovery after reconnect. Add browser-level tests; Node contract tests alone are insufficient.

## Required invariants

- Tenant scope is derived from the verified session and is not accepted from arbitrary UI input.
- Every local read/write is scoped by user ID and organization ID.
- Existing event history cannot be edited or removed by a normal cultivation command.
- A failed outbox enqueue rolls back the corresponding register update.
- Operation IDs and canonical payload bytes remain stable across retries.
- Only a validated durable server receipt can acknowledge an operation.
- Server-side membership, role, tenant, and domain checks remain authoritative for every shared mutation.
- No non-essential analytics, advertising, session replay, or third-party SDK is introduced by the browser persistence layer.
- IndexedDB is documented as persistent browser storage of personal/operational data; it is not described as a cookie and is subject to retention, export, deletion, and access controls.

## Explicit non-goals

- Do not copy GreenTech's browser data layer into Mycology.
- Do not implement a second JavaScript outbox.
- Do not claim offline browser synchronization merely because IndexedDB or a Service Worker exists.
- Do not persist authentication tokens to make sessions survive reload.
- Do not delete unsynchronized records automatically on logout.
- Do not claim browser end-to-end readiness until real-browser tests and the complete shared runtime path pass.

## Current verified checkpoint

The Mycology browser shell currently provides Supabase password sign-in, in-memory access-token handling, one-organization membership preflight, immediate local logout, restrictive CSP, and Node contract tests. The browser Supabase Fetch transport compiles for `wasm32-unknown-unknown`. The complete browser persistence adapter, worker host, token refresh lifecycle, and real-browser end-to-end flow are not implemented. The PR #517 CI run for head `064691ce900b50e117f4cd5242f89facb7f87926` completed successfully, including the Mycology browser-session tests in the CI audit job.
