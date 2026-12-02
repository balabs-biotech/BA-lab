/* Durable, tenant-scoped outbox for first-party manual CultureOps writes. */
(() => {
  "use strict";

  const DB_NAME = "ba-labs-cultureops-outbox";
  const DB_VERSION = 1;
  const STORE = "manual-writes";

  function openDatabase() {
    return new Promise((resolve, reject) => {
      if (!("indexedDB" in window)) {
        reject(new Error("IndexedDB indisponible : la saisie hors ligne n'est pas prise en charge."));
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
      request.onblocked = () => reject(new Error("La file locale est utilisée par un autre onglet. Fermez les autres onglets CultureOps puis réessayez."));
    });
  }

  async function withStore(mode, callback) {
    const db = await openDatabase();
    try {
      return await new Promise((resolve, reject) => {
        const transaction = db.transaction(STORE, mode);
        const store = transaction.objectStore(STORE);
        let result;
        try {
          result = callback(store);
        } catch (error) {
          reject(error);
          return;
        }
        transaction.oncomplete = () => resolve(result && result.result !== undefined ? result.result : result);
        transaction.onerror = () => reject(transaction.error || new Error("Transaction IndexedDB échouée."));
        transaction.onabort = () => reject(transaction.error || new Error("Transaction IndexedDB annulée."));
      });
    } finally {
      db.close();
    }
  }

  function requestResult(request) {
    return new Promise((resolve, reject) => {
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error || new Error("Opération IndexedDB échouée."));
    });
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
      id: userId + ":" + organizationId + ":" + operationId,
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
    await withStore("readwrite", store => store.add(entry));
    return entry;
  }

  async function listPending(userId, organizationId) {
    const rows = await withStore("readonly", store => store.getAll());
    return (rows || [])
      .filter(row => row.user_id === userId &&
        row.organization_id === organizationId &&
        row.status === "pending")
      .sort((a, b) => a.created_at.localeCompare(b.created_at));
  }

  async function remove(entryId) {
    await withStore("readwrite", store => store.delete(entryId));
  }

  async function noteFailure(entry, error) {
    const db = await openDatabase();
    try {
      await new Promise((resolve, reject) => {
        const transaction = db.transaction(STORE, "readwrite");
        const store = transaction.objectStore(STORE);
        const request = store.get(entry.id);
        request.onsuccess = () => {
          if (!request.result) return;
          const current = request.result;
          current.attempts = (current.attempts || 0) + 1;
          current.last_attempt_at = new Date().toISOString();
          current.last_error = String(error && error.message ? error.message : error).slice(0, 500);
          store.put(current);
        };
        request.onerror = () => reject(request.error);
        transaction.oncomplete = resolve;
        transaction.onerror = () => reject(transaction.error);
        transaction.onabort = () => reject(transaction.error || new Error("Mise à jour de la file locale annulée."));
      });
    } finally {
      db.close();
    }
  }

  async function flush({ userId, organizationId, rpc, isCurrent = () => true }) {
    if (!userId || !organizationId || typeof rpc !== "function") {
      throw new Error("Contexte de synchronisation incomplet.");
    }
    if (navigator.onLine === false) return { synced: 0, pending: (await listPending(userId, organizationId)).length };
    const entries = await listPending(userId, organizationId);
    let synced = 0;
    let pending = 0;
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
      try {
        const { data, error } = await rpc(rpcName, args);
        if (error) throw error;
        if (!data || !["inserted", "duplicate"].includes(data.status) ||
            data.operation_id !== entry.operation_id || !data.event_id) {
          throw new Error("Accusé de réception de saisie manuelle invalide.");
        }
        await remove(entry.id);
        synced += 1;
      } catch (error) {
        await noteFailure(entry, error);
        pending += 1;
      }
    }
    return { synced, pending: pending + (await listPending(userId, organizationId)).length - pending };
  }

  window.BALabsManualWriteOutbox = Object.freeze({ enqueue, flush, listPending });
})();
