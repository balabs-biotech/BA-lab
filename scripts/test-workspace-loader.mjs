import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const source = fs.readFileSync("batch-tracker/workspace-loader.js", "utf8");

async function boot(domain, { supabase = true, failEnvironmental = false, failCore = null, failWorkspaceFetch = false } = {}) {
  const scripts = [];
  const logs = [];
  const root = { innerHTML: "loading" };
  const document = {
    body: {
      dataset: { domain },
      appendChild(script) {
        scripts.push(script.src);
        queueMicrotask(() => {
          if (failEnvironmental && script.src.includes("environmental-data.js")) script.onerror?.();
          else if (failCore && script.src.includes(failCore)) script.onerror?.();
          else script.onload?.();
        });
      },
    },
    getElementById(id) { return id === "workspace-root" ? root : null; },
    createElement() { return {}; },
  };
  const window = {};
  if (supabase) window.supabase = { createClient() {} };
  let fetched = 0;
  vm.runInNewContext(source, {
    document,
    window,
    fetch: async () => {
      fetched++;
      return { ok: !failWorkspaceFetch, text: async () => "<main>workspace</main>" };
    },
    console: {
      info: (...args) => logs.push(["info", ...args]),
      error: (...args) => logs.push(["error", ...args]),
    },
    Promise,
    queueMicrotask,
  }, { filename: "batch-tracker/workspace-loader.js" });

  for (let attempt = 0; attempt < 20 && !scripts.some(src => src.includes("bal-json-import.js")); attempt++) {
    await new Promise(resolve => setTimeout(resolve, 0));
  }
  return { scripts, logs, root, window, fetched };
}

const expected = {
  mycology: [
    "workspace-visuals.js", "workspace-interactions.js", "i18n.js", "tracker.js",
    "mycology-lineage-visuals.js", "mycology-activity-timeline.js", "smart-entry.js", "bal-json-import.js",
  ],
  agronomy: [
    "workspace-visuals.js", "workspace-interactions.js", "i18n.js", "tracker.js",
    "environmental-data.js", "greentech-climate-signature.js", "bal-json-import.js",
  ],
  laboratory: [
    "workspace-visuals.js", "workspace-interactions.js", "i18n.js", "tracker.js",
    "laboratory-process-visuals.js", "smart-entry.js", "bal-json-import.js",
  ],
};

for (const [domain, required] of Object.entries(expected)) {
  const result = await boot(domain);
  for (const name of required) assert.ok(result.scripts.some(src => src.includes(name)), domain + " must load " + name);
  assert.ok(result.scripts.indexOf(result.scripts.find(src => src.includes("tracker.js"))) < result.scripts.indexOf(result.scripts.find(src => src.includes(required.at(-2)))),
    domain + " domain modules must load after the shared tracker");
  assert.ok(result.window.BA_LABS_DOMAIN === domain, domain + " must establish the active domain before loading modules");
  assert.equal(result.root.innerHTML, "<main>workspace</main>", domain + " must retain the shared workspace markup");
  console.log("✓ Shared loader: " + domain + " module contract");
}

const greenFailure = await boot("agronomy", { failEnvironmental: true });
assert.ok(!greenFailure.scripts.some(src => src.includes("greentech-climate-signature.js")),
  "GreenTech climate visualization must not start without environmental initialization");
assert.ok(greenFailure.scripts.some(src => src.includes("bal-json-import.js")),
  "A failed optional environmental module must not prevent BAL-JSON from loading");
assert.equal(greenFailure.root.innerHTML, "<main>workspace</main>",
  "A failed optional environmental module must not abort the workspace");
console.log("✓ Shared loader: optional GreenTech failure remains non-blocking");

const noSupabase = await boot("mycology", { supabase: false });
assert.equal(noSupabase.fetched, 0, "Workspace must not fetch or initialize without Supabase");
assert.ok(noSupabase.root.innerHTML.includes("Service de données indisponible"));
console.log("✓ Shared loader: missing Supabase produces a controlled error");

const unknown = await boot("unknown");
assert.equal(unknown.fetched, 0, "Unknown workspace must not fetch shared content");
assert.ok(unknown.root.innerHTML.includes("Espace CultureOps inconnu"));
console.log("✓ Shared loader: unknown domain is rejected");

const failedTracker = await boot("laboratory", { failCore: "tracker.js" });
assert.ok(failedTracker.root.innerHTML.includes("Le moteur de CultureOps n’a pas pu être chargé"),
  "A failed core tracker module must display a controlled startup error");
assert.ok(!failedTracker.scripts.some(src => src.includes("bal-json-import.js")),
  "BAL-JSON must not initialize when the core tracker failed");
console.log("✓ Shared loader: core tracker failure blocks dependent modules safely");

const failedWorkspace = await boot("mycology", { failWorkspaceFetch: true });
assert.ok(failedWorkspace.root.innerHTML.includes("Impossible de charger l’interface commune"),
  "A failed shared workspace fetch must display a controlled startup error");
assert.ok(!failedWorkspace.scripts.some(src => src.includes("tracker.js")),
  "The core tracker must not load when shared workspace markup is unavailable");
console.log("✓ Shared loader: shared markup failure blocks dependent modules safely");
