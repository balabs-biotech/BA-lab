# Mycology browser storage — synchronous/async boundary

Status: verified architecture constraint; no IndexedDB adapter or browser worker is claimed.

## Finding

The existing Mycology sync runtime is reusable in policy, but its persistence contract is synchronous:

- `LocalStorageUnitOfWork::begin_local` returns a transaction synchronously.
- `ApplicationTransaction::commit` commits synchronously.
- `OfflineSyncQueuePort` reads, claims, retries, acknowledges, and records conflicts synchronously.
- `MycologyCultivationRegisterPort` loads and saves the cultivation register synchronously.
- `run_one_mycology_cultivation_sync_worker` calls these ports around an asynchronous Supabase transport.

The browser's IndexedDB API is asynchronous. An IndexedDB transaction can become inactive when control returns to the event loop; it cannot safely be held open across arbitrary asynchronous work. A direct implementation of the synchronous Rust ports over browser IndexedDB is therefore not valid.

The existing `wasm32-unknown-unknown` compilation of `cultureops-supabase-adapter` proves that the Fetch transport compiles for WASM. It does **not** prove that the local persistence adapter, full worker, or browser offline workflow compiles or runs.

## Why a memory snapshot is not a safe shortcut

Hydrating IndexedDB into memory, running the current synchronous worker, then writing the result back after the worker returns is insufficient. The shared worker commits a delivery claim before making the network request, and commits the receipt/acknowledgement after the response. Those commit boundaries must be durable and ordered. Deferring all IndexedDB writes until the end could send a request before its lease is durable, or lose an acknowledgement after the server has accepted the event. It also breaks crash recovery and ambiguous-commit handling.

No JavaScript-only queue or second retry state machine may be added to work around this.

## Viable implementation paths

### A. Make the shared storage/runtime contract asynchronous

Introduce async transaction/unit-of-work and async queue/register ports for the sync path, then make the shared sync runtime await each persistence boundary. Preserve one runtime policy and one lifecycle state machine. Adapt native SQLite behind the async interface without changing its transaction semantics; implement the browser adapter with IndexedDB transactions that complete each atomic operation before returning.

Required proof:
- claim transaction completion is awaited before network dispatch;
- receipt/ack transaction completion is awaited before reporting success;
- register append and outbox enqueue complete in one IndexedDB transaction;
- failed commit never dispatches or acknowledges;
- lost responses and worker restarts recover through the same lease and receipt protocol.

This is the preferred route if IndexedDB is a product requirement, but it is a cross-cutting Rust interface change and needs careful compatibility tests for Android/native SQLite.

### B. Keep synchronous ports and use a synchronous WASM-capable database in a dedicated worker

Evaluate a SQLite-WASM backend using browser storage such as OPFS and a dedicated worker API that offers synchronous access. The existing synchronous ports could then be implemented without inventing an async-to-sync bridge. This avoids converting the shared runtime but adds a separate browser database adapter, OPFS compatibility requirements, worker-only execution constraints, and SQLite-WASM operational complexity.

This path must be evaluated against target browser support, mobile Safari behavior, storage persistence/eviction, backup/export, and recovery. It must not be assumed equivalent to IndexedDB.

## Decision gate

Do not implement browser persistence until the project explicitly selects A or B and proves the target browser support matrix. The next engineering change should be a focused design/compatibility spike with:
1. an executable compile test for the selected persistence API on `wasm32`;
2. a transaction test proving durable claim-before-send ordering;
3. a transaction test proving register-plus-outbox atomicity;
4. a crash/restart test for a claimed operation and for a server-accepted but locally unacknowledged operation.

## Security and privacy invariants retained

- Scope every local record and queue operation by verified user ID and organization ID.
- Never persist access or refresh tokens in the operational database.
- Never delete unsynchronized cultivation events merely because the user logs out.
- Keep server-side membership, role, tenant, domain validation, idempotency, and receipt verification authoritative.
- Document browser storage, retention, export, deletion, and account-switch behavior.
- No analytics, advertising, session replay, or third-party SDK is introduced by the storage layer.

## Current checkpoint

The native SQLite adapter atomically persists the Mycology register and appends new events to the existing outbox. The browser shell has a memory-only session and authenticated Fetch transport. The full browser storage adapter, browser worker, token rotation, and real-browser offline synchronization remain unimplemented.
