import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { randomUUID } from "node:crypto";
import vm from "node:vm";

const source = await readFile(new URL("../batch-tracker/manual-write-outbox.js", import.meta.url), "utf8");
const tracker = await readFile(new URL("../batch-tracker/tracker.js", import.meta.url), "utf8");
const entry = await readFile(new URL("../batch-tracker/workspace-entry.js", import.meta.url), "utf8");
const passport = await readFile(new URL("../product-passport/passport.js", import.meta.url), "utf8");

assert.match(entry, /manual-write-outbox\.js[\s\S]*tracker\.js/);
assert.match(tracker, /record_manual_measurement_idempotent/);
assert.match(tracker, /record_manual_observation_idempotent/);
assert.match(tracker, /syncPendingManualWrites/);
assert.doesNotMatch(passport, /IndexedDB|manual-write-outbox|record_manual_.*_idempotent/i,
  "The public Product Passport must not depend on CultureOps offline-write infrastructure.");
assert.doesNotMatch(source, /localStorage|sessionStorage|access_token|refresh_token/i,
  "The outbox must never persist authentication tokens.");

const database = { stores: new Map() };
function requestFor(transaction, operation) {
  const request = {};
  queueMicrotask(() => {
    try {
      request.result = operation();
      request.onsuccess?.();
    } catch (error) {
      request.error = error;
      request.onerror?.();
      transaction.onerror?.();
    }
    queueMicrotask(() => transaction.oncomplete?.());
  });
  return request;
}
const fakeIndexedDB = {
  open(name, version) {
    const request = {};
    queueMicrotask(() => {
      const db = {
        objectStoreNames: { contains: store => database.stores.has(store) },
        createObjectStore(store, options) {
          const rows = new Map();
          database.stores.set(store, { rows, keyPath: options.keyPath });
          return { createIndex() {} };
        },
        transaction(storeName) {
          const storeState = database.stores.get(storeName);
          const transaction = {
            objectStore() {
              const makeRequest = operation => requestFor(transaction, operation);
              return {
                add(value) {
                  return makeRequest(() => {
                    const key = value[storeState.keyPath];
                    if (storeState.rows.has(key)) throw new Error("ConstraintError");
                    storeState.rows.set(key, structuredClone(value));
                  });
                },
                put(value) {
                  return makeRequest(() => storeState.rows.set(value[storeState.keyPath], structuredClone(value)));
                },
                getAll() {
                  return makeRequest(() => [...storeState.rows.values()].map(value => structuredClone(value)));
                },
                delete(key) {
                  return makeRequest(() => storeState.rows.delete(key));
                }
              };
            }
          };
          return transaction;
        },
        close() {}
      };
      request.result = db;
      if (version > 0 && !database.stores.has("manual-writes")) request.onupgradeneeded?.();
      queueMicrotask(() => request.onsuccess?.());
    });
    return request;
  }
};

const window = { crypto: { randomUUID }, BALabsManualWriteOutbox: null };
const navigator = { onLine: false };
vm.runInNewContext(source, { window, indexedDB: fakeIndexedDB, navigator, Date, Promise, Map, String, Number, Error, Object });
const outbox = window.BALabsManualWriteOutbox;
assert.ok(outbox, "Outbox API must be installed.");

const userA = randomUUID();
const userB = randomUUID();
const orgA = randomUUID();
const orgB = randomUUID();
const event = { organization_id: orgA, event_type: "measurement_recorded" };
const data = { organization_id: orgA, variable_code: "temperature", raw_value: 22 };

const queued = await outbox.enqueue({
  organizationId: orgA, userId: userA, recordType: "measurement", event, data
});
assert.equal((await outbox.listPending(userA, orgA)).length, 1);
assert.equal((await outbox.listPending(userB, orgA)).length, 0, "Another user must not see the pending write.");
assert.equal((await outbox.listPending(userA, orgB)).length, 0, "Another organization must not see the pending write.");

let rpcCalls = 0;
const offline = await outbox.flush({
  userId: userA, organizationId: orgA,
  rpc: async () => { rpcCalls += 1; return { data: null, error: null }; }
});
assert.equal(offline.pending, 1);
assert.equal(rpcCalls, 0, "Offline flush must not attempt network writes.");

navigator.onLine = true;
const retryPayloads = [];
const firstAttempt = await outbox.flush({
  userId: userA, organizationId: orgA,
  rpc: async (name, args) => {
    rpcCalls += 1;
    retryPayloads.push({ name, args });
    return { data: null, error: { message: "network unavailable", status: 503 } };
  }
});
assert.equal(firstAttempt.pending, 1, "Transient failure must retain the local write.");
assert.equal(retryPayloads[0].name, "record_manual_measurement_idempotent");
assert.equal(retryPayloads[0].args.p_operation_id, queued.operation_id);

const secondAttempt = await outbox.flush({
  userId: userA, organizationId: orgA,
  rpc: async (name, args) => {
    retryPayloads.push({ name, args });
    return { data: { status: "duplicate", operation_id: args.p_operation_id, event_id: randomUUID() }, error: null };
  }
});
assert.equal(secondAttempt.synced, 1);
assert.equal(secondAttempt.pending, 0);
assert.equal(retryPayloads[0].args.p_operation_id, retryPayloads[1].args.p_operation_id,
  "Retries must reuse the same operation ID.");
assert.deepEqual(retryPayloads[0].args.p_event, retryPayloads[1].args.p_event,
  "Retries must reuse the same immutable payload.");

const invalid = await outbox.enqueue({
  organizationId: orgA, userId: userA, recordType: "observation",
  event: { organization_id: orgA, event_type: "observation_recorded" },
  data: { organization_id: orgA, variable_code: "appearance", value_text: "white" }
});
const denied = await outbox.flush({
  userId: userA, organizationId: orgA,
  rpc: async () => ({ data: null, error: { message: "permission denied", status: 403 } })
});
assert.equal(denied.failed, 1);
assert.equal((await outbox.listFailed(userA, orgA)).length, 1);
assert.equal(await outbox.retryFailed(userA, orgA, invalid.operation_id), 1);
assert.equal((await outbox.listPending(userA, orgA)).length, 1,
  "A failed operation may be explicitly retried without changing its operation ID.");

console.log("PASS: CultureOps manual outbox persistence, tenant/user isolation, offline retention, stable idempotent retry and explicit recovery.");
