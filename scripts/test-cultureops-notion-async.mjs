import fs from "node:fs";

const engine = fs.readFileSync("batch-tracker/tracker.js", "utf8");
const createStart = engine.indexOf("async function createCulture()");
const createEnd = engine.indexOf("/* ============================================================\n   CULTURES DISPONIBLES", createStart);
if (createStart < 0 || createEnd <= createStart) throw new Error("Could not isolate createCulture()");
const create = engine.slice(createStart, createEnd);
if (create.includes('await supabaseClient.functions.invoke(\n            "sync-culture-to-notion"')) {
  throw new Error("Culture creation still waits for Notion synchronization");
}
if (create.includes("await syncPendingCultures()")) {
  throw new Error("Culture creation still awaits the Notion queue");
}
if (!create.includes("void syncPendingCultures()")) {
  throw new Error("Culture creation does not trigger best-effort background reconciliation");
}

const initMarker = "setDefaultDate();";
const initStart = engine.indexOf(initMarker);
const initEnd = engine.indexOf("if (initializationWarnings.length)", initStart);
if (initStart < 0 || initEnd <= initStart) throw new Error("Could not isolate authenticated workspace initialization");
const init = engine.slice(initStart, initEnd);
if (init.includes("await syncPendingCultures()")) {
  throw new Error("Workspace initialization still waits for Notion");
}
if (!init.includes("void syncPendingCultures()")) {
  throw new Error("Workspace initialization does not start background reconciliation after rendering");
}
if (!engine.includes("let syncRequested = false;") ||
    !engine.includes("syncRequested = true;") ||
    !engine.includes("const shouldRunAgain = syncRequested && Boolean(organizationId);") ||
    !engine.includes("if (shouldRunAgain) void syncPendingCultures();")) {
  throw new Error("A sync request arriving during an active pass or tenant switch could be lost");
}
const biologicalStart = engine.indexOf("async function saveBiologicalOperation(");
const biologicalEnd = engine.indexOf("\nlet cultureDetailRequestId", biologicalStart);
if (biologicalStart < 0 || biologicalEnd <= biologicalStart) throw new Error("Could not isolate biological operation save");
const biologicalSave = engine.slice(biologicalStart, biologicalEnd);
if (biologicalSave.includes("await supabaseClient.functions.invoke('sync-culture-to-notion'")) {
  throw new Error("Biological propagation still waits for Notion synchronization");
}
if (!biologicalSave.includes("if (createdChildren) void syncPendingCultures();")) {
  throw new Error("Biological propagation does not enqueue background Notion reconciliation");
}
if (!engine.includes('notionSyncText("loading")') ||
    !engine.includes('notionSyncText("failed", { count: failed, lastError })') ||
    !engine.includes('childrenPending:')) {
  throw new Error("Localized Notion sync status messages are missing");
}
if (!engine.includes('window.addEventListener("online", () => {\\n  if (organizationId) void syncPendingCultures();')) {
  throw new Error("Notion pending records are not retried when the browser reconnects");
}
const notionInvokeCalls = engine.match(/functions\.invoke\(\s*["']sync-culture-to-notion["']/g) || [];
if (notionInvokeCalls.length !== 1) {
  throw new Error("Only the background queue worker may invoke sync-culture-to-notion");
}
const notionTextStart = engine.indexOf("function notionSyncText(");
const notionTextEnd = engine.indexOf("\nasync function syncPendingCultures", notionTextStart);
const notionTextSource = engine.slice(notionTextStart, notionTextEnd);
for (const language of ["fr:", "en:", "pt:", "ar:"]) {
  if (!notionTextSource.includes(language)) throw new Error("Missing localized Notion sync messages for " + language);
}
if (!engine.includes('.in("notion_sync_status", ["pending", "error"])') ||
    !engine.includes(".limit(20)")) {
  throw new Error("The existing durable Supabase pending/error queue or bounded batch is missing");
}
console.log("CultureOps Notion sync is non-blocking for culture creation, biological propagation and workspace initialization; status messages are localized and concurrent requests are retained.");
