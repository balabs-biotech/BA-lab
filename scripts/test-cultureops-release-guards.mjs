import assert from "node:assert/strict";
import fs from "node:fs";

const read = path => fs.readFileSync(path, "utf8");
const tracker = read("batch-tracker/tracker.js");
const entry = read("batch-tracker/workspace-entry.js");
const workspace = read("batch-tracker/workspace.html");
const importer = read("batch-tracker/bal-json-import.js");
const editorial = read("batch-tracker/styles/editorial-harmonization.css");
const pages = read("batch-tracker/workspace-pages.js");
const pageStyles = read("batch-tracker/styles/horizontal-pages.css");

for (const [path, domain] of [
  ["batch-tracker/green-tech/index.html", "agronomy"],
  ["batch-tracker/mycology/index.html", "mycology"],
  ["batch-tracker/laboratory/index.html", "laboratory"]
]) {
  const html = read(path);
  assert.match(html, new RegExp('data-domain="' + domain + '"'));
  assert.match(html, /workspace-entry\.js\?v=20261201-visual-experience-2-1/);
}

assert.match(entry, /workspace\.html\?v=20261130-cultureops-release-1/);
assert.match(entry, /workspace-pages\.js\?v=20261201-visual-experience-2-1/);
assert.match(pages, /pageDefinitions/);
assert.match(pages, /spatialNeighbors/);
assert.match(pages, /data-spatial-target/);
assert.match(pages, /ArrowUp/);
assert.match(pages, /ArrowDown/);
assert.match(pages, /workspace-page-controls/);
assert.match(pageStyles, /workspace-direction-pad/);
assert.match(pageStyles, /cultureops-enter-x/);
assert.ok(pages.includes("new URL(def.cover, document.baseURI)") && pages.includes("../../ecosystem/assets/cultureops-lab-cultures.jpg"), "sector-specific chapter hero photographs must resolve from the repository base path");
assert.match(pages, /pointerup/);
assert.match(pages, /ArrowLeft/);
assert.match(pages, /workspace-authenticated/);
assert.match(pageStyles, /workspace-page-hero/);
assert.match(pageStyles, /body\[data-domain\]\.workspace-authenticated #authCard/);
assert.match(pageStyles, /body\[data-domain\]:not\(\.workspace-authenticated\) \.workspace-pages/);
assert.match(pageStyles, /body\[data-domain\]:not\(\.workspace-authenticated\) \.section-nav/);
assert.match(pageStyles, /body\[data-domain\]:not\(\.workspace-authenticated\) #resultCard/);
assert.match(pageStyles, /prefers-reduced-motion:reduce/);
assert.match(entry, /tracker\.js\?v=20261130-cultureops-domain-scope-3/);
assert.match(entry, /bal-json-import\.js\?v=20261130-domain-admin-panel-2/);
assert.match(entry, /void optional\("\.\.\/workspace-visuals\.js/);
assert.match(entry, /void optional\("\.\.\/workspace-visuals\.js[\s\S]*?\.then\(\(\) => optional\("\.\.\/cultureops-pixi-scenes\.js\?v=20261201-pixi-scenes-2/);
assert.match(entry, /void optional\("\.\.\/workspace-interactions\.js/);

const strainStart = tracker.indexOf("async function loadStrainOptions()");
const strainEnd = tracker.indexOf("/* ============================================================", strainStart);
assert.ok(strainStart >= 0 && strainEnd > strainStart, "strain loader must remain identifiable");
const strainLoader = tracker.slice(strainStart, strainEnd);
assert.match(strainLoader, /!\["mycology", "laboratory"\]\.includes\(activeDomain\)/);
assert.match(strainLoader, /biological_domain/);
assert.match(strainLoader, /activeDomain/);

const createStart = tracker.indexOf('supabaseClient.rpc(\n        "create_culture_with_generation"');
const createEnd = tracker.indexOf("if (!isCurrentWorkspaceRevision(operationRevision, operationOrganizationId)) return;", createStart);
assert.ok(createStart >= 0 && createEnd > createStart, "culture creation RPC must remain guarded");
const createPayload = tracker.slice(createStart, createEnd);
assert.match(createPayload, /p_metadata:/);
assert.doesNotMatch(createPayload, /domain:\s*document\.body\.dataset\.domain/,
  "biological domain must not be client-selected");

assert.match(tracker, /getAuthenticatedDomainAdminRole\(expectedOrganizationId\)/);
assert.match(tracker, /organization_members/);
assert.match(tracker, /BA_LABS_GET_DOMAIN_ADMIN_CONTEXT/);
assert.match(tracker, /BA_LABS_CLASSIFY_LEGACY_DOMAIN/);
assert.match(tracker, /ba-labs-organization-ready/);
assert.match(tracker, /ba-labs-organization-cleared/);

assert.match(importer, /assertAllowedKeys/);
assert.match(importer, /targetExists/);
assert.match(importer, /setupLegacyDomainAdmin/);
assert.match(workspace, /legacyDomainAdminPanel/);
assert.match(workspace, /Copier le schéma JSON Schema/);
assert.match(editorial, /html body\[data-domain="mycology"\] #measurementCard > \.section-kicker[\s\S]*?#D69A78/);

assert.match(read("batch-tracker/workspace-unified.css"), /horizontal-pages\.css\?v=20261201-spatial-navigation-1/);
for (const path of ["batch-tracker/green-tech/index.html","batch-tracker/mycology/index.html","batch-tracker/laboratory/index.html"]) assert.match(read(path), /workspace-unified\.css\?v=20261201-visual-experience-shell-1/);

for (const path of ["batch-tracker/green-tech/index.html","batch-tracker/mycology/index.html","batch-tracker/laboratory/index.html"]) assert.match(read(path), /editorial-harmonization\.css\?v=20261202-opaque-surfaces-1/);

console.log("✓ CultureOps release guards: shared bootstrap, server-derived domain, tenant-filtered catalogue, BAL-JSON and Mycology contrast");
