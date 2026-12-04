/* Durable, tenant-scoped outbox for first-party manual CultureOps writes.
   Auth tokens are never persisted; only the signed-in user's operation payloads are stored. */
(() => {
  "use strict";

  const DB_NAME = "ba-labs-cultureops-manual-outbox";
  const DB_VERSION = 1;
  const STORE = "manual-writes";

  function openDatabase() {
    return new Promise((resolve, reject) => {
      if (!("indexedDB" in window)) {
        reject(new Error("IndexedDB indisponible : impossible de conserver la saisie hors ligne."));
        return;
      }
      const request = indexedDB.open(DB_NAME, DB_VERSION);
      request.onupgradeneeded = () => {
        const db = request.result;
        if (!db.objectStoreNames.contains(STORE)) {
          const store = db.createObjectStore(STORE, { keyPath: "id" });
          store.createIndex("scope", ["user_id", "organization_id"], { unique: false });
          store.createIndex("created_at", "created_at", { unique: false });
        }
      };
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error || new Error("Ouverture de la file locale impossible."));
      request.onblocked = () => reject(new Error("La file locale est bloquée par un autre onglet CultureOps."));
    });
  }

  async function transact(mode, operation) {
    const db = await openDatabase();
    try {
      return await new Promise((resolve, reject) => {
        const tx = db.transaction(STORE, mode);
        let value;
        let request;
        try {
          request = operation(tx.objectStore(STORE));
          if (request) {
            request.onsuccess = () => { value = request.result; };
            request.onerror = () => reject(request.error || new Error("Opération IndexedDB impossible."));
          }
        } catch (error) {
          tx.abort();
          reject(error);
          return;
        }
        tx.oncomplete = () => resolve(value);
        tx.onerror = () => reject(tx.error || new Error("Transaction IndexedDB échouée."));
        tx.onabort = () => reject(tx.error || new Error("Transaction IndexedDB annulée."));
      });
    } finally {
      db.close();
    }
  }

  async function enqueue({ organizationId, userId, recordType, event, data }) {
    if (!organizationId || !userId || !event || !data ||
        !["measurement", "observation"].includes(recordType) ||
        event.organization_id !== organizationId || data.organization_id !== organizationId) {
      throw new Error("Saisie manuelle invalide ou organisation incohérente.");
    }
    if (!window.crypto || typeof window.crypto.randomUUID !== "function") {
      throw new Error("Génération sécurisée d'identifiant indisponible.");
    }
    const operationId = window.crypto.randomUUID();
    const entry = {
      id: [userId, organizationId, operationId].join(":"),
      operation_id: operationId,
      organization_id: organizationId,
      user_id: userId,
      record_type: recordType,
      event,
      data,
      status: "pending",
      attempts: 0,
      created_at: new Date().toISOString(),
      last_attempt_at: null,
      last_error: null
    };
    await transact("readwrite", store => store.add(entry));
    return entry;
  }

  async function allEntries() {
    return (await transact("readonly", store => store.getAll())) || [];
  }

  async function listPending(userId, organizationId) {
    return (await allEntries())
      .filter(entry => entry.user_id === userId &&
        entry.organization_id === organizationId &&
        entry.status === "pending")
      .sort((a, b) => a.created_at.localeCompare(b.created_at));
  }

  async function listFailed(userId, organizationId) {
    return (await allEntries())
      .filter(entry => entry.user_id === userId &&
        entry.organization_id === organizationId &&
        entry.status === "failed")
      .sort((a, b) => a.created_at.localeCompare(b.created_at));
  }

  async function retryFailed(userId, organizationId, operationId = null) {
    const failed = await listFailed(userId, organizationId);
    const selected = operationId
      ? failed.filter(entry => entry.operation_id === operationId)
      : failed;
    for (const entry of selected) {
      await updateEntry(entry, { status: "pending", last_error: null });
    }
    return selected.length;
  }

  async function updateEntry(entry, patch) {
    const next = { ...entry, ...patch };
    await transact("readwrite", store => store.put(next));
    return next;
  }

  async function remove(entryId) {
    await transact("readwrite", store => store.delete(entryId));
  }

  function isRetryable(error) {
    const status = Number(error && error.status);
    if (status === 401 || status === 408 || status === 429 || status >= 500) return true;
    if (status === 403) return false;
    const code = String(error && error.code || "");
    if (/^(22|23|28|3D|42501|PGRST2)/.test(code)) return false;
    return !status;
  }

  async function flush({ userId, organizationId, rpc, isCurrent = () => true }) {
    if (!userId || !organizationId || typeof rpc !== "function") {
      throw new Error("Contexte de synchronisation incomplet.");
    }
    const entries = await listPending(userId, organizationId);
    if (typeof navigator !== "undefined" && navigator.onLine === false) {
      return { synced: 0, pending: entries.length, failed: 0, results: [] };
    }

    let synced = 0;
    let failed = 0;
    const results = [];

    for (const entry of entries) {
      if (!isCurrent()) break;
      const rpcName = entry.record_type === "measurement"
        ? "record_manual_measurement_idempotent"
        : "record_manual_observation_idempotent";
      const args = {
        p_operation_id: entry.operation_id,
        p_event: entry.event,
        [entry.record_type === "measurement" ? "p_measurement" : "p_observation"]: entry.data
      };

      let attemptedEntry = entry;
      try {
        attemptedEntry = await updateEntry(entry, {
          attempts: (entry.attempts || 0) + 1,
          last_attempt_at: new Date().toISOString(),
          last_error: null
        });
        const { data, error } = await rpc(rpcName, args);
        if (error) throw error;
        if (!data || !["inserted", "duplicate"].includes(data.status) ||
            data.operation_id !== entry.operation_id || !data.event_id) {
          throw new Error("Accusé de réception de saisie manuelle invalide.");
        }
        // If the user/tenant changed while the request was in flight, leave the
        // receipt locally. The next authorized replay is safe and idempotent.
        if (!isCurrent()) break;
        await remove(entry.id);
        synced += 1;
        results.push({ operation_id: entry.operation_id, status: data.status, event_id: data.event_id });
      } catch (error) {
        const message = String(error && error.message ? error.message : error).slice(0, 500);
        if (isRetryable(error)) {
          await updateEntry(attemptedEntry, { last_error: message });
          results.push({ operation_id: entry.operation_id, status: "pending", error: message });
          break;
        }
        await updateEntry(attemptedEntry, { status: "failed", last_error: message });
        failed += 1;
        results.push({ operation_id: entry.operation_id, status: "failed", error: message });
      }
    }

    const remaining = await listPending(userId, organizationId);
    return { synced, pending: remaining.length, failed, results };
  }

  window.BALabsManualWriteOutbox = Object.freeze({ enqueue, flush, listPending, listFailed, retryFailed });
})();
