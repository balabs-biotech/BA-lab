import fs from "node:fs";
import vm from "node:vm";
const root=fs.readFileSync("index.html","utf8");
const engine=fs.readFileSync("batch-tracker/tracker.js","utf8");
const authCredentialsStart = engine.indexOf("function readAuthCredentials(");
const authCredentialsEnd = engine.indexOf("\n/*", authCredentialsStart);
if (authCredentialsStart < 0 || authCredentialsEnd < 0) throw new Error("Shared auth credential validator is missing");
const authCredentials = engine.slice(authCredentialsStart, authCredentialsEnd);
if (!authCredentials.includes("minimumPasswordLength") || !authCredentials.includes("password.length < minimumPasswordLength") ||
    !authCredentials.includes("return { email, password }")) throw new Error("Shared auth credential validation is incomplete");
for (const [fn, call] of [
  ["async function signIn()", 'readAuthCredentials("Entrez une adresse email.", "Entrez le mot de passe.")'],
  ["async function signUp()", 'readAuthCredentials("Entrez une adresse email.", "Entrez un mot de passe.", 6)']
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\nasync function ", start + fn.length);
  if (start < 0 || next < 0 || !engine.slice(start, next).includes(call)) throw new Error("Authentication handler lost its credential policy: " + fn);
}
const template=fs.readFileSync("batch-tracker/workspace.html","utf8");
new vm.Script(engine,{filename:"batch-tracker/tracker.js"});
const historyTargetStart=engine.indexOf("function formatHistoryTarget(");
const historyTargetEnd=engine.indexOf("async function loadRecentMeasurements()",historyTargetStart);
const historyTargetHelper=engine.slice(historyTargetStart,historyTargetEnd);
const measurementHistoryStart=engine.indexOf("async function loadRecentMeasurements()");
const measurementHistoryEnd=engine.indexOf("async function saveObservation()",measurementHistoryStart);
const observationHistoryStart=engine.indexOf("async function loadRecentObservations()");
const observationHistoryEnd=engine.indexOf("\nfunction ",observationHistoryStart);
const historyRenderers=engine.slice(measurementHistoryStart,measurementHistoryEnd)+engine.slice(observationHistoryStart,observationHistoryEnd);
const selectHelperStart=engine.indexOf("function replaceSelectOptions(");
const selectHelperEnd=engine.indexOf("async function loadMeasurementReferences()",selectHelperStart);
const selectHelper=engine.slice(selectHelperStart,selectHelperEnd);
const measurementReferencesStart=engine.indexOf("async function loadMeasurementReferences()");
const measurementReferencesEnd=engine.indexOf("function renderMeasurementTargets()",measurementReferencesStart);
const measurementReferencesCode=engine.slice(measurementReferencesStart,measurementReferencesEnd);
if(!measurementReferencesCode.includes("fetchAllComparisonPages(")||
   !measurementReferencesCode.includes('.order("label", { ascending: true }).order("code", { ascending: true })')||
   !measurementReferencesCode.includes('.order("code", { ascending: true })')||
   !measurementReferencesCode.includes("const loadDomain = document.body.dataset.domain || \"mycology\";")||
   !measurementReferencesCode.includes("const isCurrent = () => loadRevision === authStateRevision")||
   !measurementReferencesCode.includes("if (!isCurrent()) return;")||
   !measurementReferencesCode.includes("measurementVariablesLoaded = true;"))throw new Error("Measurement reference catalogs must use stable complete pagination, preserve cache state and reject stale domain responses");
const measurementUnitsStart=engine.indexOf("function updateMeasurementUnits()");
const measurementUnitsEnd=engine.indexOf("function cultureWorkflowText(",measurementUnitsStart);
const measurementUnitsCode=engine.slice(measurementUnitsStart,measurementUnitsEnd);
if(!selectHelper.includes("select.replaceChildren(")||!selectHelper.includes("new Option(")||
   !measurementReferencesCode.includes("replaceSelectOptions(\\n    measurementVariableSelect")||
   !measurementReferencesCode.includes("replaceSelectOptions(\\n    observationVariableSelect")||
   !measurementUnitsCode.includes("replaceSelectOptions(\\n    measurementUnitSelect")||
   !measurementReferencesCode.includes("Aucun paramètre adapté à cet univers")||
   !measurementReferencesCode.includes("Aucune catégorie adaptée à cet univers")||
   !measurementUnitsCode.includes("Aucune unité compatible"))throw new Error("Measurement, observation and unit selects must share safe option rendering and preserve domain-specific empty states");
const cultureOptionsStart=engine.indexOf("async function loadCultureOptions()");
const cultureOptionsEnd=engine.indexOf("/* ============================================================\\n   BATCHS EXISTANTS",cultureOptionsStart);
const cultureOptionsCode=engine.slice(cultureOptionsStart,cultureOptionsEnd);
if(!cultureOptionsCode.includes("batchCultureSelect.replaceChildren(")||
   !cultureOptionsCode.includes("new Option(")||
   !cultureOptionsCode.includes("Aucune culture disponible")||
   !cultureOptionsCode.includes("culture.code} — ${culture.culture_type || \"culture\"}")||
   cultureOptionsCode.includes("for (\\n    const culture of cultureOptions"))throw new Error("Culture select must use compact, text-safe option rendering and preserve its empty state");
const historyIndexesStart=engine.indexOf("function createWorkspaceHistoryIndexes()");
const historyIndexesEnd=engine.indexOf("async function loadWorkspaceEventLookup()",historyIndexesStart);
const historyIndexes=engine.slice(historyIndexesStart,historyIndexesEnd);
if(historyIndexesStart<0||historyIndexesEnd<0||
   !historyIndexes.includes("new Set(cultureOptions.map(item => item.id))")||
   !historyIndexes.includes("new Set(plantCultureOptions.map(item => item.id))")||
   !historyIndexes.includes("new Map(latestBatches.map(item => [item.id, item]))")||
   !historyIndexes.includes("new Map(cultureOptions.map(item => [item.id, item]))")||
   !historyIndexes.includes("new Map(plantCultureOptions.map(item => [item.id, item]))")||
   !historyIndexes.includes("new Map(measurementVariables.map(item => [item.code, item]))")||
   historyRenderers.split("formatHistoryTarget(row, eventsById, indexes)").length-1!==2||
   historyRenderers.split("indexes.variablesByCode.get(row.variable_code)").length-1!==2||
   !historyRenderers.includes("belongsToActiveWorkspace(row, eventsById, indexes)"))throw new Error("Measurement and observation histories must build and reuse indexed workspace lookups for target filtering and rendering");

const workspaceStart=engine.indexOf("function setupDomainWorkspaces()");
const workspaceEnd=engine.indexOf("\nsetupDomainWorkspaces();",workspaceStart);
const workspaceCode=engine.slice(workspaceStart,workspaceEnd);
if(!workspaceCode.includes("const isCurrentSwitch = () => switchRevision === workspaceSwitchRevision && activeDomain === document.body.dataset.domain;")||
   workspaceCode.split("!isCurrentSwitch()").length-1!==7||
   workspaceCode.includes("switchRevision !== workspaceSwitchRevision || activeDomain !== document.body.dataset.domain"))throw new Error("Workspace switching must use the shared stale-switch guard at every async boundary");

const workspaceCatalogStart=engine.indexOf("async function loadOrganizationRowsInPages(");
const workspaceCatalogEnd=engine.indexOf("async function loadCultureOptions()",workspaceCatalogStart);
const workspaceCatalogHelper=engine.slice(workspaceCatalogStart,workspaceCatalogEnd);
if(workspaceCatalogStart<0||workspaceCatalogEnd<0||
   !workspaceCatalogHelper.includes('.eq("organization_id", requestedOrganizationId)')||
   !workspaceCatalogHelper.includes('.order("created_at", { ascending: false })')||
   !workspaceCatalogHelper.includes('.order("id", { ascending: false })')||
   !workspaceCatalogHelper.includes('.range(offset, offset + pageSize - 1)')||
   !workspaceCatalogHelper.includes('requestedOrganizationId !== organizationId || !isCurrent()'))throw new Error("Workspace catalogs must use tenant-scoped stable pagination and abort stale page requests");
for (const [loader, label] of [
  ["async function loadCultureOptions()", "Chargement des cultures impossible"],
  ["async function loadLatestBatches()", "Chargement des batchs impossible"],
  ["async function loadPlantCultures()", "Chargement du registre végétal impossible"]
]) {
  const start=engine.indexOf(loader);
  const end=engine.indexOf("\nasync function ",start+loader.length);
  const code=engine.slice(start,end<0?engine.length:end);
  if(start<0||!code.includes("loadOrganizationRowsInPages(")||!code.includes(label)||
     !code.includes("isCurrentWorkspaceRevision(loadRevision, loadOrganizationId)"))throw new Error("Workspace catalog loader lost paginated stale-workspace protection: "+loader);
}
console.log("✓ Culture, batch and plant catalogs use stable tenant-scoped pagination with stale-page cancellation");

const cultureDetailStart=engine.indexOf("async function loadCultureDetail(cultureId)");
const cultureDetailEnd=engine.indexOf("\nfunction ",cultureDetailStart);
const cultureDetailCode=engine.slice(cultureDetailStart,cultureDetailEnd);
const cultureDetailHelperStart=engine.indexOf("async function fetchCultureDetailRows(");
const cultureDetailHelperEnd=engine.indexOf("async function loadCultureDetail(cultureId)",cultureDetailHelperStart);
const cultureDetailHelper=engine.slice(cultureDetailHelperStart,cultureDetailHelperEnd);
if(!cultureDetailHelper.includes('.eq("organization_id", organizationId)')||
   !cultureDetailHelper.includes('query.or(`culture_id.eq.${cultureId},${relatedField}.in.(${relatedFilter})`)')||
   !cultureDetailHelper.includes('relatedIds.join(",")')||
   !cultureDetailHelper.includes("fetchAllComparisonPages(")||
   !cultureDetailHelper.includes('.eq("culture_id", cultureId)')||
   !cultureDetailHelper.includes('.order(timestamp, { ascending: false }).order("id", { ascending: true })')||
   cultureDetailHelper.includes('.limit(200)')||
   cultureDetailHelper.includes('.limit(100)')||
   !cultureDetailHelper.includes("new Map(")||
   !cultureDetailHelper.includes("errorLabel + \": \" + result.error.message")||
   cultureDetailHelper.includes("Promise.all(queries)"))throw new Error("Culture detail query helper must combine tenant-scoped culture/relation reads with stable full pagination, deduplication and error handling");
if(cultureDetailCode.split('fetchCultureDetailRows("measurements"').length-1 + cultureDetailCode.split('fetchCultureDetailRows("observations"').length-1 + cultureDetailCode.split('fetchCultureDetailRows("events"').length-1 !== 3)throw new Error("Culture detail events, measurements and observations must use the shared query helper");
if(!cultureDetailCode.includes('"batch_id", batchIds')||!cultureDetailCode.includes('events.sort((a, b) => new Date(b.occurred_at || 0) - new Date(a.occurred_at || 0))'))throw new Error("Culture detail event lookup lost batch relation or chronological ordering");
if(cultureDetailCode.includes("const uniqueRows ="))throw new Error("Culture detail retains duplicated result deduplication logic");

const lineageStart=engine.indexOf("async function loadBiologicalLineage(cultureId)");
const lineageEnd=engine.indexOf("\nasync function ",lineageStart);
const lineageCode=engine.slice(lineageStart,lineageEnd);
const biologicalSaveStart=engine.indexOf("async function saveBiologicalOperation()");
const biologicalSaveEnd=engine.indexOf("\nlet cultureDetailRequestId",biologicalSaveStart);
const biologicalSaveCode=engine.slice(biologicalSaveStart,biologicalSaveEnd);
if(!lineageCode.includes(".from('cultures')")||!lineageCode.includes(".eq('organization_id', loadOrganizationId)")||
   !lineageCode.includes(".from('materials')")||!lineageCode.includes(".eq('organization_id', loadOrganizationId)")||
   !lineageCode.includes("fetchAllComparisonPages(")||
   lineageCode.includes(".limit(1000)")||lineageCode.includes(".limit(2000)")||
   !lineageCode.includes("descendantsTruncated")||
   !lineageCode.includes("isCurrentWorkspaceRevision(loadRevision, loadOrganizationId)"))throw new Error("Biological lineage must retain tenant-scoped full pagination, real descendant truncation detection and workspace freshness guards");
if(!cultureDetailCode.includes("loadBiologicalLineage(culture.id)")||
   biologicalSaveCode.split("loadCultureDetail(cultureId)").length-1!==1||
   biologicalSaveCode.includes("loadBiologicalLineage(cultureId)"))throw new Error("Biological operation save must refresh lineage only through the culture detail loader, not issue a duplicate lineage load");
console.log("✓ Biological lineage refresh is single-triggered after an operation; tenant scope, limits and stale-workspace guards remain intact");

const activityTimeline=fs.readFileSync("batch-tracker/mycology-activity-timeline.js","utf8");
new vm.Script(activityTimeline,{filename:"batch-tracker/mycology-activity-timeline.js"});
if(!activityTimeline.includes("new MutationObserver(records =>")||
   !activityTimeline.includes("records.some(record => record.target !== shell && !shell.contains(record.target))")||
   !activityTimeline.includes("observer.observe(target, { childList: true, subtree: true })")||
   !activityTimeline.includes("collectEntries()")||
   activityTimeline.includes("ResizeObserver")||
   activityTimeline.includes("resizeObserver"))throw new Error("Activity timeline must rerender on source-entry mutations without redundant container-resize rebuilds");
console.log("✓ Mycology activity timeline rerenders on data changes without rebuilding PixiJS on container resize");
if(activityTimeline.includes("const timestamp =")||activityTimeline.includes("timestamp:")||activityTimeline.includes("return { index, title"))throw new Error("Activity timeline must not retain unused entry index/timestamp metadata");
console.log("✓ Activity timeline keeps only entry fields consumed by its renderer");
for (const [source, label] of [
  [lineageVisual, "lineage graph"],
  [activityVisual, "activity timeline"]
]) {
  if (!source.includes("let pixiPromise = null") ||
      !source.includes("if (!pixiPromise)") ||
      !source.includes("pixiPromise = import(") ||
      !source.includes("pixiPromise = null;") ||
      !source.includes("throw error;") ||
      !source.includes("return pixiPromise;")) {
    throw new Error(label + " must share concurrent PixiJS imports and allow retry after a failed import");
  }
}
console.log("✓ Mycology visualizations memoize concurrent PixiJS imports and reset failed imports for retry");

const workspaceEntry=fs.readFileSync("batch-tracker/workspace-entry.js","utf8");
for (const required of [
  "../mycology-lineage-visuals.js?v=20261129-pixi-lifecycle-37",
  "../mycology-activity-timeline.js?v=20261129-pixi-lifecycle-37"
]) {
  if (!workspaceEntry.includes(required)) throw new Error("Mycology visualization module cache key must be refreshed with lifecycle changes: " + required);
}
console.log("✓ Mycology visualization modules use refreshed cache keys for the lifecycle update");

const lineageVisual=fs.readFileSync("batch-tracker/mycology-lineage-visuals.js","utf8");
const activityVisual=fs.readFileSync("batch-tracker/mycology-activity-timeline.js","utf8");
for (const [source, required, label] of [
  [lineageVisual, ["lastRenderedNodes", "sameRenderedNodes(nodes)", "node.button === previous.button", "if (app && sameRenderedNodes(nodes)) return", "lastRenderedNodes = nodes.slice()"], "lineage graph"],
  [activityVisual, ["lastRenderedSignature", "JSON.stringify({ pageIndex, entries })", "if (signature === lastRenderedSignature) return", "lastRenderedSignature = signature"], "activity timeline"]
]) {
  for (const snippet of required) if (!source.includes(snippet)) throw new Error(label + " must skip unchanged visual data: " + snippet);
}
new vm.Script(lineageVisual,{filename:"batch-tracker/mycology-lineage-visuals.js"});
new vm.Script(activityVisual,{filename:"batch-tracker/mycology-activity-timeline.js"});
console.log("✓ Mycology lineage and activity visuals skip unchanged data snapshots while retaining selection identity and timeline pagination");
if (!activityVisual.includes("const axis = new Graphics().moveTo(left + nodeWidth / 2, y).lineTo(baseWidth - left - nodeWidth / 2, y)") ||
    activityVisual.includes("const connector = new Graphics()") ||
    activityVisual.includes("root.addChild(connector)")) {
  throw new Error("Activity timeline must use its continuous axis without allocating redundant per-entry connector graphics");
}
console.log("✓ Activity timeline draws one continuous axis without duplicate connector graphics");
if (!lineageVisual.includes("child && (!node.parentId || !byId.has(node.parentId))") ||
    lineageVisual.includes("child && !node.parentId) drawEdge")) {
  throw new Error("Lineage graph must bridge a referenced parent that is absent from the loaded node set");
}
console.log("✓ Lineage graph preserves the ancestor chain when a referenced parent is not loaded");
if (!lineageVisual.includes("let maxDepth = 0, maxCount = 1;") ||
    !lineageVisual.includes("levels.forEach((items, depth) => {\n      if (depth > maxDepth) maxDepth = depth;\n      if (items.length > maxCount) maxCount = items.length;\n    });") ||
    lineageVisual.includes("Math.max(0, ...levels.keys())") ||
    lineageVisual.includes("[...levels.values()].map(items => items.length)")) {
  throw new Error("Lineage layout sizing must avoid spread and intermediate arrays over descendant levels");
}
console.log("✓ Lineage layout computes maximum depth and level size without spread/intermediate arrays");
const lineageTraversalStart = engine.indexOf("const childrenByParent = new Map();");
const lineageTraversalEnd = engine.indexOf("const renderNode = (row, label", lineageTraversalStart);
const lineageTraversal = engine.slice(lineageTraversalStart, lineageTraversalEnd);
if (lineageTraversalStart < 0 || lineageTraversalEnd < 0 ||
    !lineageTraversal.includes("childrenByParent.get(node.id) || []") ||
    !lineageTraversal.includes("for (let queueIndex = 0; queueIndex < queue.length") ||
    !lineageTraversal.includes("const visited = new Set([current.id])") ||
    lineageTraversal.includes("rows.filter(row => row.parent_culture_id === node.id)") ||
    lineageTraversal.includes("queue.shift()")) {
  throw new Error("Biological lineage traversal must index children once and advance its BFS queue by index");
}
console.log("✓ Biological lineage builds a parent-to-children index and traverses the queue without repeated scans or shifts");

const timelinePageCount = activityVisual.indexOf("const pageCount = Math.max(1, Math.ceil(entries.length / pageSize));");
const timelinePageClamp = activityVisual.indexOf("pageIndex = Math.min(Math.max(0, pageIndex), pageCount - 1);");
const timelineSignature = activityVisual.indexOf("const signature = JSON.stringify({ pageIndex, entries });");
if (timelinePageCount < 0 || timelinePageClamp < timelinePageCount || timelineSignature < timelinePageClamp ||
    activityVisual.includes("Math.ceil(allEntries.length / pageSize)")) {
  throw new Error("Activity timeline must normalize its page index before computing the render signature");
}
console.log("✓ Activity timeline normalizes pagination before signature comparison to avoid stale-page rebuilds");


for (const [source, token, label] of [
  [lineageVisual, "renderToken", "lineage graph"],
  [activityVisual, "revision", "activity timeline"]
]) {
  const catchStart = source.lastIndexOf("} catch (error) {");
  const catchEnd = source.indexOf("\n    }", catchStart);
  const catchBlock = source.slice(catchStart, catchEnd < 0 ? undefined : catchEnd);
  if (catchStart < 0 || !catchBlock.includes("if (token !== " + token + ")") ||
      !catchBlock.includes("pendingApp.destroy(true, true)") || !catchBlock.includes("return;")) {
    throw new Error(label + " must discard stale render failures and dispose of any pending PixiJS application");
  }
}
console.log("✓ Stale PixiJS failures cannot replace a newer culture selection or leak a pending application");

const lineagePanelGuard = lineageVisual.indexOf('const panel = target.closest(".bio-lineage-panel");');
const lineageReadyMarker = lineageVisual.indexOf('target.dataset.graphEnhanced = "true";');
if (lineagePanelGuard < 0 || lineageReadyMarker < lineagePanelGuard ||
    !lineageVisual.slice(lineagePanelGuard, lineageReadyMarker).includes("if (!panel) return;")) {
  throw new Error("Lineage visual must validate its host panel before marking the target initialized");
}
console.log("✓ Lineage visual remains retryable when its host panel is not yet available");

for (const required of [
  "const handlePointerMove = event =>",
  'window.addEventListener("pointermove", handlePointerMove)',
  'window.removeEventListener("pointermove", handlePointerMove)',
  'window.removeEventListener("pointerup", stopDrag)',
  'window.removeEventListener("pointercancel", stopDrag)',
  "cancelAnimationFrame(frame)",
  "renderToken += 1"
]) {
  if (!lineageVisual.includes(required)) throw new Error("Lineage graph must release global listeners and pending work on pagehide: " + required);
}
console.log("✓ Lineage graph releases global pointer listeners and cancels stale scheduled renders on pagehide");

for (const required of [
  "observer.disconnect()",
  "cancelAnimationFrame(frame)",
  "revision += 1",
  "if (app) app.destroy(true, true)"
]) {
  if (!activityTimeline.includes(required)) throw new Error("Activity timeline must invalidate pending renders and release resources on pagehide: " + required);
}
console.log("✓ Activity timeline cancels scheduled and in-flight renders on pagehide");




const statisticsStart=engine.indexOf("async function loadStatistics()");
const statisticsEnd=engine.indexOf("function biologicalWorkflowText",statisticsStart);
const statisticsCode=engine.slice(statisticsStart,statisticsEnd);
const statisticsGuard=engine.slice(engine.indexOf("function isCurrentStatisticsRequest("),statisticsStart);
if(!statisticsGuard.includes("requestId === statisticsRequestId")||!statisticsGuard.includes("isCurrentWorkspaceRevision(revision, expectedOrganizationId)")||!statisticsGuard.includes('domain === (document.body.dataset.domain || "mycology")')||statisticsCode.split("isCurrentStatisticsRequest(requestId, loadRevision, loadOrganizationId, domain)").length-1!==6)throw new Error("Statistics stale-response guard must preserve request, tenant and domain checks across all paths");
if(!statisticsCode.includes("latestBatches\n        .filter(batch => batch.culture_id === cultureId)\n        .slice(0, 1000)")||statisticsCode.includes('.from("batches")'))throw new Error("Culture statistics must reuse the current tenant/domain-scoped batch index instead of issuing a duplicate batches query");
const quantityUnitsStart=engine.indexOf("async function loadQuantityUnitOptions()");
const quantityUnitsEnd=engine.indexOf("function renderMovementEnvironmentOptions()",quantityUnitsStart);
const quantityUnitsCode=engine.slice(quantityUnitsStart,quantityUnitsEnd);
const measurementReferencesStart2=engine.indexOf("async function loadMeasurementReferences()");
const measurementReferencesEnd2=engine.indexOf("function renderMeasurementTargets()",measurementReferencesStart2);
const measurementReferencesCode2=engine.slice(measurementReferencesStart2,measurementReferencesEnd2);
if(!engine.includes("let quantityUnitOptionsLoaded = false;")||!quantityUnitsCode.includes("quantityUnitOptionsLoaded = true;")||!quantityUnitsCode.includes("quantityUnitOptionsLoaded = false;")||!measurementReferencesCode2.includes("quantityUnitOptionsLoaded\n    ? Promise.resolve({ data: quantityUnitOptions, error: null })")||!measurementReferencesCode2.includes('supabaseClient.from("units")'))throw new Error("Unit catalog reuse must retain loaded-state tracking and retry the units query when the initial load failed");
if(!engine.includes("let measurementVariablesLoaded = false;")||!measurementReferencesCode2.includes("measurementVariablesLoaded\n    ? Promise.resolve({ data: measurementVariables, error: null })")||!measurementReferencesCode2.includes('supabaseClient.from("variables")')||!measurementReferencesCode2.includes("measurementVariablesLoaded = true;"))throw new Error("Measurement variable catalog must be reused across domain switches after a successful load");
const batchDetailStart=engine.indexOf("async function loadBatch(");
const batchDetailEnd=engine.indexOf("function updateHarvestEntryState(",batchDetailStart);
const batchDetailCode=engine.slice(batchDetailStart,batchDetailEnd);
if(!batchDetailCode.includes("const [stagesResult, qcResult, batchEventsResult] = await Promise.all([")||batchDetailCode.split('.eq("organization_id", loadOrganizationId)').length-1<3||!batchDetailCode.includes('.limit(50)')||!batchDetailCode.includes("requestId !== batchDetailRequestId || !isCurrentWorkspaceRevision(loadRevision, loadOrganizationId)"))throw new Error("Batch detail parallel loading must retain tenant filters, the event cap and stale-request guard");
const reloadHandlerStart=engine.indexOf('reloadBatchButton.addEventListener(');
const reloadHandlerEnd=engine.indexOf('signInButton.addEventListener(',reloadHandlerStart);
const reloadHandler=engine.slice(reloadHandlerStart,reloadHandlerEnd);
if(reloadHandlerStart<0||reloadHandlerEnd<0||!reloadHandler.includes("await refreshBatchViews(selectedBatchId)")||!reloadHandler.includes("await loadLatestBatches()")||reloadHandler.includes("await loadBatch("))throw new Error("Batch reload must reuse the guarded parallel refresh helper, with a list-only fallback when no batch is selected");
const clearedWorkspaceState=engine.slice(engine.indexOf("function clearAuthenticatedWorkspaceState()"),engine.indexOf("\nfunction ",engine.indexOf("function clearAuthenticatedWorkspaceState()")+10));
if(!clearedWorkspaceState.includes("quantityUnitOptionsLoaded = false;")||!clearedWorkspaceState.includes("measurementVariablesLoaded = false;"))throw new Error("Shared reference caches must be invalidated when authenticated workspace state is cleared");
if(!statisticsCode.includes('.eq("organization_id", loadOrganizationId)')||!statisticsCode.includes('.or("culture_id.eq." + cultureId')||statisticsCode.includes("cultureEventQueries")||statisticsCode.includes("Promise.all(cultureEventQueries)"))throw new Error("Culture statistics must combine direct and batch-linked event lookup in one tenant-scoped query");

if (engine.includes("window.BALabsDomainEngine.filterMeasurementVariables")) throw new Error("Tracker calls the domain engine without loading that dependency");
if(!engine.includes('/invalid refresh token|refresh token not found/i')||!engine.includes('auth.signOut({ scope: "local" })')||!engine.includes("La session enregistrée sur cet appareil n’est plus valide"))throw new Error("Invalid local refresh-token recovery is missing");
const routes=[
 {domain:"agronomy",url:"batch-tracker/green-tech/",file:"batch-tracker/green-tech/index.html"},
 {domain:"mycology",url:"batch-tracker/mycology/",file:"batch-tracker/mycology/index.html"},
 {domain:"laboratory",url:"batch-tracker/laboratory/",file:"batch-tracker/laboratory/index.html"}
];
for(const r of routes){
 const html=fs.readFileSync(r.file,"utf8");
 if(!html.includes(`window.BA_LABS_DOMAIN = "${r.domain}"`))throw new Error("Wrong domain: "+r.file);
 if(!/fetch\("\.\.\/workspace\.html(?:\?v=[^"]*)?"\)/.test(html)||!/script\.src = "\.\.\/tracker\.js(?:\?v=[^"]*)?"/.test(html))throw new Error("Shared engine missing: "+r.file);
 if(!root.includes(`href="${r.url}"`))throw new Error("Root link missing: "+r.url);
}
if(template.includes('class="domain-switcher"'))throw new Error("Switcher remains inside workspace");
if(!engine.includes("const modulesByDomain")||!engine.includes('domain !== "laboratory"'))throw new Error("Domain module scope missing");
if(!/if \(document\.body\.dataset\.domain === "agronomy"\) \{[\s\S]*?await loadPlantCultures\(\);[\s\S]*?\}/.test(engine))throw new Error("Non-agronomy workspaces must not depend on plant registry loading during authentication");
const css=fs.readFileSync("batch-tracker/tracker.css","utf8");
const activeCss=css.replace(/\/\*[\s\S]*?\*\//g,"");
for(const obsoleteSelector of [".domain-switcher",".domain-switcher-copy",".domain-overline",".domain-options",".domain-option",".domain-option-icon"]){if(activeCss.includes(obsoleteSelector))throw new Error("Obsolete workspace-switcher CSS remains: "+obsoleteSelector);}
if(!css.includes("--brand:#a94f1d")||!css.includes("--focus:#a94f1d"))throw new Error("Terracotta palette missing");
if(!root.includes(".universe.myco{--accent:#B96B4D}"))throw new Error("Chooser mycology accent must use the BA Labs copper");
if(!template.includes('id="batchCompareSelect"')||!template.includes('id="batchCompareResults"'))throw new Error("Batch comparison UI missing");
if(!engine.includes("async function compareSelectedBatches")||!engine.includes('from("batch_stages")')||!engine.includes('from("measurements")'))throw new Error("Batch comparison data flow missing");
if(!engine.includes('map(batch => batch.environment_id)')||!engine.includes('environmentMeasurementResult')||!engine.includes('row.environment_id === batch.environment_id'))throw new Error("Environment-linked measurements are not included in batch comparison");
if(!engine.includes("Résumé numérique séparé par source")||!engine.includes("${labels.culture} : ${summarize(cultureLinked)} | ${labels.environment} : ${summarize(environmentLinked)}"))throw new Error("Culture and environment summaries are not separated or localised");
if(!engine.includes("row.environment_id === batch.environment_id && !(batch.culture_id && row.culture_id === batch.culture_id)"))throw new Error("Culture-linked measurements may be double-counted as environmental-only data");
if(!engine.includes('from("cultures")')||!engine.includes('select("id,experiment_id,experimental_unit_id")'))throw new Error("Culture experimental context is not loaded");
if(!engine.includes('from("experimental_units")')||!engine.includes('unit_code,replicate_no,treatment_code'))throw new Error("Experimental unit treatment/replicate context is not loaded");
if(!engine.includes('from("experiments")')||!engine.includes('select("id,code,name")'))throw new Error("Experiment metadata is not loaded");
if(!engine.includes("<th>Expérience</th><th>Unité / traitement / répétition</th>"))throw new Error("Experimental context columns are missing from batch comparison");
if(!engine.includes('...units.map(row => row.experiment_id)'))throw new Error("Experiment lookup does not fall back to the experimental unit link");
if(!engine.includes("async function fetchAllComparisonPages")||!engine.includes("queryBuilder.range(from, from + pageSize - 1)"))throw new Error("Batch comparison pagination is missing");
const comparisonStart=engine.indexOf("async function compareSelectedBatches()");
const comparisonEnd=engine.indexOf('document.getElementById("compareBatchesButton")?.addEventListener',comparisonStart);
const comparisonCode=engine.slice(comparisonStart,comparisonEnd);
const comparisonQueryCalls =
  comparisonCode.split('fetchComparisonRows("measurements"').length - 1 +
  comparisonCode.split('fetchComparisonRows("observations"').length - 1;
if(comparisonQueryCalls !== 4) throw new Error("All four comparison relations must use the shared paginated query helper");
const comparisonQueryHelper=engine.slice(engine.indexOf("function fetchComparisonRows("),engine.indexOf("async function compareSelectedBatches()"));
if(!comparisonQueryHelper.includes('if (!ids.length) return Promise.resolve({ data: [], error: null })')||
   !comparisonQueryHelper.includes('.eq("organization_id", organizationId).in(relation, ids)')||
   !comparisonQueryHelper.includes('.order(timestamp, { ascending: false }).order("id", { ascending: true })')||
   !comparisonQueryHelper.includes("fetchAllComparisonPages("))throw new Error("Shared comparison query helper lost empty-result, tenant, pagination or deterministic-order safeguards");
if(comparisonCode.includes("fetchAllComparisonPages(supabaseClient.from"))throw new Error("Comparison queries bypass the shared pagination helper");
if(comparisonCode.includes(".limit(1000)"))throw new Error("Batch comparison still has a hard 1,000-row cap");
if(!engine.includes("normalized_value,normalized_unit_code")||!engine.includes("raw_value,raw_unit_code"))throw new Error("Numeric measurement fields missing from comparison");
if(!engine.includes('row.quality_state === "excluded"'))throw new Error("Excluded measurements are not handled explicitly");
if(!engine.includes("min–max")||!engine.includes("values.length"))throw new Error("Descriptive numeric summary missing");
if(!engine.includes("n_mesures=${values.length}"))throw new Error("Numeric summary does not distinguish measurement count from independent replicates");
if(!engine.includes("repeatedUnitCount")||!engine.includes("répétitions indépendantes"))throw new Error("Shared experimental units are not flagged as non-independent replicates");
const i18n=fs.readFileSync("batch-tracker/i18n.js","utf8");
for(const label of ["Résumé numérique par variable","Resumo numérico por variável","ملخص رقمي حسب المتغير"]){
 if(!i18n.includes(label))throw new Error("Comparison heading translation missing: "+label);
}
console.log("✓ JavaScript syntax parsed");
console.log("✓ Three fixed-domain entry pages and chooser links verified");
console.log("✓ Shared workspace excludes universe switcher");
console.log("✓ Batch production scoped to Laboratory");
console.log("✓ Mycology terracotta palette verified in workspace and chooser");
if(!engine.includes('from("observations")')||!engine.includes('value_text,observed_at,quality_state'))throw new Error("Qualitative observations are not loaded");
if(!engine.includes('in("experimental_unit_id", unitIds)'))throw new Error("Unit-linked observations are not loaded");
if(!engine.includes("<th>Observations qualitatives</th>"))throw new Error("Qualitative observation column is missing");
if(!engine.includes("batchObservations.slice(0, 3)"))throw new Error("Observation summary is not bounded");

if(!template.includes('id="batchEvents"')||!template.includes('id="batchEventList"'))throw new Error("Batch event timeline UI missing");
if(!engine.includes('from("events")')||!engine.includes("renderBatchEventTimeline")||!engine.includes('eq("batch_id", batchId)'))throw new Error("Batch event timeline is not linked to the selected batch");
if(!engine.includes("measurement_recorded")||!engine.includes("batch_stage_advanced")||!engine.includes("batch_released"))throw new Error("Batch timeline omits key workflow event types");
if(!engine.includes("const measurementUnitsByVariable = new Map()")||!engine.includes("unitMismatchCount > 0 ? labels.unitMismatch(unitMismatchCount) : \"\""))throw new Error("Mixed measurement units are not flagged in batch comparison");
for(const label of ["Comparabilité :","Comparability:","Comparabilidade:","قابلية المقارنة:"]){
 if(!engine.includes(label))throw new Error("Mixed-unit warning translation missing: "+label);
}
console.log("✓ Batch comparison warns when a variable uses incompatible/missing units across selected batches");

if(!template.includes('id="harvestQuantity"')||!template.includes('id="harvestUnit"')||!template.includes('id="recordHarvestButton"'))throw new Error("Harvest entry form missing");
if(!engine.includes('function recordBatchHarvest')||!engine.includes('current_stage !== "harvest"')||!engine.includes('rpc("record_batch_harvest"'))throw new Error("Harvest event workflow missing, not RPC-backed, or not restricted to harvest stage");
if(!engine.includes('from("units")')||!engine.includes('p_unit_code: unit.code'))throw new Error("Harvest unit validation or RPC payload missing");
if(engine.slice(engine.indexOf("async function recordBatchHarvest()"), engine.indexOf("\nrecordHarvestButton?.addEventListener")).includes('from("events").insert({'))throw new Error("Harvest handler still inserts events directly");

if(!engine.includes("const eventAnchor = selectedBatch.culture_id")||!engine.includes("Ce lot doit être lié à une culture ou à un matériau"))throw new Error("Harvest event biological anchor validation missing");
for(const label of ["Chronologie du lot","Enregistrer une récolte","Récolte enregistrée","Batch timeline","Record a harvest","Harvest recorded","Cronologia do lote","Registar uma colheita","Colheita registada","الخط الزمني للدفعة","تسجيل حصاد","تم تسجيل الحصاد"]){
 if(!i18n.includes(label))throw new Error("Harvest timeline translation missing: "+label);
}
for(const label of ["Lot créé","Batch created","Lote criado","تم إنشاء الدفعة","Étape avancée","Stage advanced","Etapa avançada","تم الانتقال إلى المرحلة التالية","Aucun événement enregistré pour ce lot.","No events recorded for this batch.","Nenhum evento registado para este lote.","لا توجد أحداث مسجلة لهذه الدفعة.","Chronologie indisponible : ","Timeline unavailable: ","Cronologia indisponível: ","الخط الزمني غير متاح: "]){
 if(!i18n.includes(label))throw new Error("Dynamic batch timeline localisation missing: "+label);
}
console.log("✓ Harvest entry, timeline labels and feedback are covered in French, English, Portuguese and Arabic");
if(!template.includes('<select id="batchUnit"')||!template.includes('<select id="harvestUnit"'))throw new Error("Batch and harvest quantities must use controlled unit selectors");
if(template.includes('<input\n          id="batchUnit"')||template.includes('<input id="harvestUnit"'))throw new Error("Free-text quantity units remain in the forms");
for(const type of ["CULTURE","TRICHODERMA","PLEUROTUS_SPAWN","MUSHROOM_PRODUCT","BIOSTIMULANT","FORMULATION"]){
 if(!template.includes('value="'+type+'"'))throw new Error("Batch category missing: "+type);
}
if(!engine.includes('async function loadQuantityUnitOptions')||!engine.includes('.from("units")')||!engine.includes('select("code,label,dimension")'))throw new Error("Batch/harvest units are not loaded from the canonical unit catalogue");
if(!engine.includes("quantityPlanned <= 0")||!engine.includes("Choisissez une unité dans le référentiel pour la quantité prévue."))throw new Error("Planned quantity validation does not require a valid unit");
if(!engine.includes("quantityPlanned === null && quantityUnit")||!engine.includes("Saisissez la quantité prévue ou effacez l’unité sélectionnée."))throw new Error("Planned quantity and unit can be recorded inconsistently");
for(const label of ["Choisir une famille de lot…","Mycélium sur grain — Pleurotus","Biostimulant / biofertilisant","Choisir une unité…","Choose a batch category…","Escolha uma categoria de lote…","اختر فئة الدفعة…"]){
 if(!i18n.includes(label))throw new Error("Batch form localisation missing: "+label);
}
if(!template.includes('id="batchCultureHint"')||!template.includes("filiation biologique"))throw new Error("Batch source culture purpose is not explained");
if(!i18n.includes("Ce choix détermine les contrôles qualité associés."))throw new Error("Batch category guidance translation missing");
for(const label of ["Culture ou ressource source","Culture biologique / lot de culture générique","Source culture or resource","Cultura ou recurso de origem","المستنبت أو المورد المصدر"]){
 if(!i18n.includes(label))throw new Error("Batch source guidance localisation missing: "+label);
}
if(!template.includes('id="bioChildCodesField"')||!engine.includes("function setupBioOperationFormGuidance")||!engine.includes('"division_aliquotes"'))throw new Error("Descendant-code field is not restricted to compatible biological operations");
if(!template.includes('min="0.000001"'))throw new Error("Planned batch quantity does not require a positive value");
console.log("✓ Batch types align with QC template keys; planned and harvested quantities use canonical units");

if(!engine.includes("const BATCH_STAGES_BY_TYPE = {")||!engine.includes("function getBatchStages(batchType)"))throw new Error("Batch-specific stage sequences are missing");
for(const type of ["CULTURE","TRICHODERMA","PLEUROTUS_SPAWN","MUSHROOM_PRODUCT","BIOSTIMULANT","FORMULATION"]){
 if(!engine.includes(type+": ["))throw new Error("Batch-specific stage sequence missing: "+type);
}
if(!engine.includes("getBatchStages(batchType)"))throw new Error("Batch creation still sends one universal stage sequence");
if(!engine.includes("const orderedStages = stages.length")||!engine.includes("orderedStages[index]"))throw new Error("Batch stages are not rendered from persisted sequence order");
for(const type of ["TRICHODERMA","PLEUROTUS_SPAWN","MUSHROOM_PRODUCT","BIOSTIMULANT","FORMULATION"]){
 const match=engine.match(new RegExp(type+": \\[([^\\]]+)\\]"));
 if(!match||!match[1].includes('"qc"')||!match[1].includes('"release"'))throw new Error("QC/release stages missing for "+type);
}
console.log("✓ Batch-specific workflows retain QC and release gates; UI follows saved stage order");

if(!template.includes('id="batchLocation"')||!template.includes('id="batchEnvironment"'))throw new Error("Batch location/environment selectors are missing");
if(!engine.includes('from("locations").select("id,code,name")')||!engine.includes('from("environments").select("id,name,location_id")'))throw new Error("Batch place options are not loaded from the existing schema");
if(!/\.eq\("organization_id", (?:organizationId|loadOrganizationId)\)\.order\("name"\)/.test(engine))throw new Error("Batch place options are not scoped to the active organization");
if(!engine.includes('p_location_id:')||!engine.includes('batchLocationInput?.value || null')||!engine.includes('batchEnvironmentInput?.value || null'))throw new Error("Batch creation does not persist the selected location/environment");
for(const label of ["Emplacement (facultatif)","Location (optional)","Localização (opcional)","الموقع (اختياري)","Environnement (facultatif)","Environment (optional)","Ambiente (opcional)","البيئة (اختياري)"]){
 if(!i18n.includes(label))throw new Error("Batch location/environment localisation missing: "+label);
}
console.log("✓ Batch creation supports organization-scoped location and environment selection");
if(!template.includes('id="moveBatchLocation"')||!template.includes('id="moveBatchEnvironment"')||!template.includes('id="moveBatchButton"'))throw new Error("Batch movement controls are missing");
for(const snippet of [
 'rpc("move_batch_to_location"',
 'p_batch_id: selectedBatchId',
 'p_location_id: locationId',
 'p_environment_id: environmentId',
 'p_note: note',
 'prepareMovementControls(batch)',
 'batch_moved: "Déplacement du lot"',
 'event_type === "batch_moved"'
]) if(!engine.includes(snippet))throw new Error("Batch movement UI integration missing: "+snippet);
for(const label of ["Déplacer le lot","Move batch","Mover lote","نقل الدفعة","Enregistrer le déplacement","Save move","Guardar movimentação","حفظ النقل"]){
 if(!i18n.includes(label))throw new Error("Batch movement localisation missing: "+label);
}
console.log("✓ Batch movement calls the atomic RPC and refreshes the traceability timeline");
if(!engine.includes("const hasCurrentAssignment = Boolean(batch?.location_id || batch?.environment_id)"))throw new Error("Assigned batches cannot retain movement controls when destination options are unavailable");
if(!engine.includes("const locationName = batchLocationOptions.find")||!engine.includes("const environmentName = batchEnvironmentOptions.find")||!engine.includes("escapeHtml(locationName)")||!engine.includes("escapeHtml(environmentName)"))throw new Error("Batch detail does not safely display its selected location/environment");

const comparisonSummaryStart = engine.indexOf("const summarize = rows =>");
const comparisonSummaryEnd = engine.indexOf("batches.forEach(batch =>", comparisonSummaryStart);
const comparisonSummary = engine.slice(comparisonSummaryStart, comparisonSummaryEnd);
if (!comparisonSummary.includes("let min = Infinity") || !comparisonSummary.includes("let max = -Infinity") || comparisonSummary.includes("Math.min(...values)") || comparisonSummary.includes("Math.max(...values)")) {
  throw new Error("Comparison summary must handle large arrays without spread-argument limits");
}
if (!comparisonSummary.includes("!Number.isFinite(Number(value))")) {
  throw new Error("Non-numeric comparison values must be counted explicitly");
}
console.log("✓ Batch comparison summaries handle large datasets and classify non-numeric values");

const comparisonQuartileStart = engine.indexOf("const summarize = rows =>");
const comparisonQuartileEnd = engine.indexOf("batches.forEach(batch =>", comparisonQuartileStart);
const comparisonQuartileSummary = engine.slice(comparisonQuartileStart, comparisonQuartileEnd);
for (const snippet of [
  'median:"médiane"',
  'median:"median"',
  'median:"mediana"',
  'median:"الوسيط"',
  'const median = quantile(0.5)',
  'const q1 = quantile(0.25)',
  'const q3 = quantile(0.75)',
  'labels.quartiles'
]) {
  if (!comparisonQuartileSummary.includes(snippet)) throw new Error("Batch comparison median/quartile summary missing: " + snippet);
}
console.log("✓ Batch comparison reports median and interquartile range with four-language labels");

for (const snippet of [
  'outlierCaution:"à examiner, pas automatiquement erronées"',
  'outliers:"valeurs atypiques (règle IQR)"',
  'outlierCaution:"à examiner, pas automatiquement erronées"',
  'outlierCaution:"review; not automatically erroneous"',
  'outlierCaution:"rever; não são automaticamente erros"',
  'outlierCaution:"تحتاج إلى مراجعة ولا تعني أنها خاطئة تلقائيًا"',
  '(${labels.outlierCaution})',
  'outliers:"valeurs atypiques (règle IQR)"',
  'outliers:"potential outliers (IQR rule)"',
  'outliers:"valores atípicos potenciais (regra IQR)"',
  'outliers:"قيم شاذة محتملة (قاعدة المدى الربيعي)"',
  "const iqr = q3 - q1",
  "values.length >= 4",
  "sorted.filter(value => value < q1 - 1.5 * iqr || value > q3 + 1.5 * iqr).length"
]) {
  if (!comparisonQuartileSummary.includes(snippet) && !comparisonSummary.includes(snippet)) throw new Error("IQR outlier summary missing: " + snippet);
}
console.log("✓ Potential outliers use the 1.5×IQR rule only with at least four numeric measurements");

const plantMigration=fs.readFileSync("supabase/migrations/20261023010136_add_agritech_plant_cultures.sql","utf8");
if(!template.includes('id="plantCultureForm"')||!template.includes('id="plantCard"')||!template.includes('value="tomato_cherry"')||!template.includes('value="tomato"'))throw new Error("AgriTech plant registry form or tomato types are missing");
if(!engine.includes('from("plant_cultures")')||!engine.includes('domain: "agronomy"')||!engine.includes('if (activeDomain === "agronomy") return false;'))throw new Error("AgriTech registry persistence or domain separation is missing");
const cultureCreateStart=engine.indexOf('supabaseClient.rpc(\n        "create_culture_with_generation"');
const cultureCreateEnd=engine.indexOf('if (!isCurrentWorkspaceRevision(operationRevision, operationOrganizationId)) return;',cultureCreateStart);
const cultureCreatePayload=engine.slice(cultureCreateStart,cultureCreateEnd);
if(cultureCreateStart<0||!cultureCreatePayload.includes('p_metadata:')||cultureCreatePayload.includes('domain:'))throw new Error("Culture creation must leave biological domain assignment to the trusted server-side parent-material resolver");
for(const snippet of ["create table if not exists public.plant_cultures","alter table public.plant_cultures enable row level security","private.is_org_member(organization_id)","constraint plant_cultures_org_code_key unique"])if(!plantMigration.includes(snippet))throw new Error("Plant registry migration missing security/constraint: "+snippet);
console.log("✓ AgriTech plant records are separate from mycology/laboratory culture lineages");


if(!root.includes('class="kicker"')||!root.includes('document.querySelector(".kicker").textContent'))throw new Error("Landing-page language switcher references a missing translated kicker");
if(!root.includes('<a class="skip-link" href="#main">')||!root.includes('<main id="main" tabindex="-1">'))throw new Error("Landing page skip link/main target missing");
if(!root.includes('id="pageLanguage"')||!root.includes('value="ar"'))throw new Error("Landing-page multilingual selector missing Arabic option");
console.log("✓ Landing page language switcher target exists; skip navigation and multilingual options are present");

if(!root.includes('"Every biological culture","has its own universe."')||!root.includes('"Cada cultura biológica","tem o seu universo."')||!root.includes('"لكل زراعة","عالمها الخاص."'))throw new Error("Landing-page headline translation is missing a complete phrase");
for(const selector of ['.section-head h2','.intro-note strong','.section-head p','.agronomy .universe-label','.myco .universe-label','.lab .universe-label','.agronomy h3','.myco h3','.lab h3'])if(!root.includes('document.querySelector("'+selector+'").textContent'))throw new Error("Landing-page translated selector missing: "+selector);
for(const label of ["Choose your workspace","Escolha o seu espaço de trabalho","اختر مساحة العمل"])if(!root.includes('"'+label+'"'))throw new Error("Landing-page translated workspace heading missing: "+label);
console.log("✓ English, Portuguese and Arabic landing headlines are grammatical; workspace headings are wired to translation arrays");

const landingCopyMatch=root.match(/const copy = (\{[\s\S]*?\n  \});\n  const select/);
if(!landingCopyMatch)throw new Error("Landing-page translation dictionary cannot be parsed by the audit");
const landingCopy=vm.runInNewContext("("+landingCopyMatch[1]+")");
for(const lang of ["fr","en","pt","ar"])if(!Array.isArray(landingCopy[lang])||landingCopy[lang].length!==20)throw new Error("Landing-page translation array must contain 20 mapped strings: "+lang);
for(const lang of ["fr","en","pt","ar"])for(const index of [0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19])if(typeof landingCopy[lang][index]!=="string"||!landingCopy[lang][index].trim())throw new Error("Landing-page translation missing: "+lang+"["+index+"]");
console.log("✓ Landing-page translation dictionaries parse correctly and contain all 20 mapped strings for FR/EN/PT/AR");

const signOutStart=engine.indexOf("async function signOut()");
const authUiStart=engine.indexOf("/* ============================================================\n   AUTH UI",signOutStart);
if(signOutStart<0||authUiStart<0)throw new Error("Could not isolate signOut for session-failure regression guard");
const signOutBlock=engine.slice(signOutStart,authUiStart);
if(!signOutBlock.includes("const { error } = await supabaseClient.auth.signOut()")||!signOutBlock.includes("if (error)")||!signOutBlock.includes("Déconnexion impossible")||!signOutBlock.includes("return;"))throw new Error("Sign-out failure must be surfaced without clearing authenticated state");
if(signOutBlock.indexOf("return;")>signOutBlock.indexOf("organizationId = null"))throw new Error("Sign-out failure return must precede local session-state reset");
console.log("✓ Sign-out checks Supabase's returned error and preserves local state when logout fails");

if(!engine.includes("let authStateRevision = 0;"))throw new Error("Auth revision guard is missing");
const initStart=engine.indexOf("async function initializeAuthenticatedTracker(");
const initEnd=engine.indexOf("function setDefaultDate()",initStart);
if(initStart<0||initEnd<0)throw new Error("Could not isolate authenticated initialization");
const initBlock=engine.slice(initStart,initEnd);
if(!initBlock.includes("const initRevision = revision;")||!initBlock.includes("if (initRevision !== authStateRevision) return;")||!initBlock.includes("if (initRevision !== authStateRevision) {"))throw new Error("Authenticated initialization must reject stale work and reconcile the latest session");
const authListener=engine.slice(engine.indexOf("supabaseClient.auth.onAuthStateChange("),engine.indexOf("async function init()",engine.indexOf("supabaseClient.auth.onAuthStateChange(")));
if(!authListener.includes("authStateRevision += 1;"))throw new Error("Auth-state changes must increment the revision");
console.log("✓ Auth initialization rejects stale session work and refreshes against the latest auth revision");

const refreshStart=engine.indexOf("async function refreshAuthUI(");
const refreshEnd=engine.indexOf("/* ============================================================\n   INITIALISATION AUTHENTIFIEE",refreshStart);
if(refreshStart<0||refreshEnd<0)throw new Error("Could not isolate auth UI refresh");
const refreshBlock=engine.slice(refreshStart,refreshEnd);
if(!refreshBlock.includes("revision = authStateRevision")||!refreshBlock.includes("if (revision !== authStateRevision) return;")||!refreshBlock.includes("session,\n    revision"))throw new Error("Stale auth refresh must be rejected before initialization");
if(!engine.includes("let initializationWarnings = [];")||!engine.includes('initializationWarnings.push("unités")')||!engine.includes('initializationWarnings.push("registre végétal")')||!engine.includes("Chargement partiel"))throw new Error("Partial data-load failures must be reported to the user");
const historyOrchestratorStart=engine.indexOf("async function loadWorkspaceHistories()");
const historyOrchestratorEnd=engine.indexOf("async function loadRecentMeasurements()",historyOrchestratorStart);
const historyOrchestrator=engine.slice(historyOrchestratorStart,historyOrchestratorEnd);
if(!historyOrchestrator.includes("return Promise.allSettled([")||!historyOrchestrator.includes("loadRecentMeasurements()")||!historyOrchestrator.includes("loadRecentObservations()")||engine.split("loadWorkspaceHistories()").length-1!==4||!initBlock.includes("const [measurementHistoryResult, observationHistoryResult] = await loadWorkspaceHistories();")||!initBlock.includes('measurementHistoryResult.status === "rejected"')||!initBlock.includes('observationHistoryResult.status === "rejected"')||!engine.includes('historyResults.some(result => result.status === "rejected")')||!engine.includes("recentObservations = [];")||!engine.includes('measurementHistory.textContent = "Impossible d’actualiser l’historique des mesures dans cet univers."')||!engine.includes('observationHistory.textContent = "Impossible d’actualiser l’historique des observations dans cet univers."'))throw new Error("Workspace history refresh must share one concurrent orchestrator, handle partial failures and clear stale cross-domain panels");
console.log("✓ Auth refreshes are revision-checked and optional data-load failures are surfaced as partial-load warnings");

if(!refreshBlock.includes("catch (error)")||!refreshBlock.includes("Session non vérifiable.")||!refreshBlock.includes("Impossible de vérifier votre session.")||!refreshBlock.includes("Vos données ne sont pas supprimées.")||!refreshBlock.includes("hideAuthenticatedWorkspace()")||!engine.includes("function hideAuthenticatedWorkspace()")||!engine.includes("    trackerCard,"))throw new Error("Auth session verification failures must fail closed and explain the recovery action");
console.log("✓ Unverifiable sessions hide protected workspace content and show a recovery message without claiming data loss");

for (const [fn, button, label] of [
  ["async function saveMeasurement()", "saveMeasurementButton.disabled = true;", "mesure"],
  ["async function saveObservation()", "saveObservationButton.disabled = true;", "observation"]
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\nasync function ", start + fn.length);
  if (start < 0 || next < 0) throw new Error("Could not isolate " + label + " save handler");
  const block = engine.slice(start, next);
  if (!block.includes("let session;") || !block.includes("catch (error)") || !block.includes("Impossible de vérifier votre session.") || !block.includes("Aucune " + label + " n’a été enregistrée.") || block.indexOf("Impossible de vérifier votre session.") > block.indexOf(button)) {
    throw new Error("Session verification failure must be handled before writing " + label + " data");
  }
}
console.log("✓ Measurement and observation writes handle session-verification failures before enabling the write operation");

const targetResolverStart = engine.indexOf("function resolveManualRecordTarget(");
const targetResolverEnd = engine.indexOf("\nfunction belongsToActiveWorkspace", targetResolverStart);
if (targetResolverStart < 0 || targetResolverEnd < 0) throw new Error("Shared manual-record target resolver is missing");
const targetResolver = engine.slice(targetResolverStart, targetResolverEnd);
for (const required of ["cultureOptions.find", "plantCultureOptions.find", "latestBatches.find", "target.environmentId", "target.locationId", "return target"]) {
  if (!targetResolver.includes(required)) throw new Error("Shared target resolver is missing " + required);
}
for (const [fn, invalidKey] of [
  ["async function saveMeasurement()", "invalidTarget"],
  ["async function saveObservation()", "observationInvalid"]
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\nasync function ", start + fn.length);
  const block = engine.slice(start, next);
  if (!block.includes('resolveManualRecordTarget(targetValue, cultureWorkflowText("' + invalidKey + '"))')) {
    throw new Error("Manual record handler does not use shared target resolution: " + fn);
  }
}
console.log("✓ Measurement and observation share one validated culture/plant/batch target resolver");

const eventLookupStart = engine.indexOf("async function loadWorkspaceEventLookup(");
const eventLookupEnd = engine.indexOf("\nasync function loadRecentMeasurements", eventLookupStart);
if (eventLookupStart < 0 || eventLookupEnd < 0) throw new Error("Shared history event lookup is missing");
const eventLookup = engine.slice(eventLookupStart, eventLookupEnd);
if (!eventLookup.includes('.from("events")') || !eventLookup.includes('.eq("organization_id", organizationId)') ||
    !eventLookup.includes('.in("id", eventIds)')) throw new Error("Shared event lookup lost tenant-scoped filtering");
const historyLoaderStart=engine.indexOf("async function loadWorkspaceHistoryRows(");
const historyLoaderEnd=engine.indexOf("async function loadRecentMeasurements()",historyLoaderStart);
const historyLoader=engine.slice(historyLoaderStart,historyLoaderEnd);
if (!historyLoader.includes('.eq("organization_id", organizationId)') ||
    !historyLoader.includes('.order(timestamp, { ascending: false }).order("id", { ascending: true })') ||
    !historyLoader.includes('.limit(1000)') ||
    !historyLoader.includes("loadWorkspaceEventLookup(eventIds, organizationId)") ||
    !historyLoader.includes("if (!isCurrent()) return null")) {
  throw new Error("Shared history loader lost tenant scoping, deterministic capped ordering, event hydration or stale-response checks");
}
for (const [fn, requestId, warning] of [
  ["async function loadRecentMeasurements()", "measurementHistoryRequestId", "Détails des événements de mesure indisponibles"],
  ["async function loadRecentObservations()", "observationHistoryRequestId", "Détails des événements d’observation indisponibles"]
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\nasync function ", start + fn.length);
  const block = engine.slice(start, next);
  if (!block.includes("await loadWorkspaceHistoryRows(") ||
      !block.includes(requestId) || !block.includes(warning) ||
      !block.includes("() => requestId ===")) {
    throw new Error("History loader must use the shared tenant-scoped loader with per-history stale-response guards: " + fn);
  }
}
console.log("✓ Measurement and observation histories share tenant-scoped loading, event hydration and stale-response guards");

const statisticsStart = engine.indexOf("async function loadStatistics()");
const statisticsEnd = engine.indexOf("\\nfunction biologicalWorkflowText", statisticsStart);
const statisticsCode = engine.slice(statisticsStart, statisticsEnd);
if (statisticsStart < 0 || statisticsEnd < 0 ||
    !statisticsCode.includes("const prepared = [];") ||
    !statisticsCode.includes("for (const row of rows)") ||
    !statisticsCode.includes("if (!Number.isFinite(plotValue)) continue;") ||
    !statisticsCode.includes("prepared.push({") ||
    statisticsCode.includes("rows.map(row => { const normalized =") ||
    !statisticsCode.includes('.eq("organization_id", loadOrganizationId)') ||
    !statisticsCode.includes("isCurrentStatisticsRequest(requestId, loadRevision, loadOrganizationId, domain)")) {
  throw new Error("Statistics preparation must use one allocation pass and retain tenant/request guards");
}
console.log("✓ Statistics preparation filters numeric values in one pass without changing unit selection or tenant guards");


const historyOrchestratorStart = engine.indexOf("async function loadWorkspaceHistories()");
const historyOrchestratorEnd = engine.indexOf("\\nasync function loadRecentMeasurements()", historyOrchestratorStart);
const historyOrchestrator = engine.slice(historyOrchestratorStart, historyOrchestratorEnd);
if (historyOrchestratorStart < 0 || historyOrchestratorEnd < 0 ||
    !historyOrchestrator.includes("const indexes = createWorkspaceHistoryIndexes();") ||
    !historyOrchestrator.includes("loadRecentMeasurements(indexes)") ||
    !historyOrchestrator.includes("loadRecentObservations(indexes)")) {
  throw new Error("Paired history refreshes must reuse one workspace index snapshot");
}
for (const fn of ["async function loadRecentMeasurements(indexes = null)", "async function loadRecentObservations(indexes = null)"]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\\nasync function ", start + fn.length);
  const block = engine.slice(start, next);
  if (!block.includes("indexes || createWorkspaceHistoryIndexes()") ||
      !block.includes("belongsToActiveWorkspace(row, eventsById, historyIndexes)")) {
    throw new Error("Individual history refreshes must retain a local index fallback and workspace filtering: " + fn);
  }
}
console.log("✓ Paired history refreshes share one index snapshot; standalone refreshes retain safe local indexes");


for (const [fn, rpc, savedFlag] of [
  ["async function saveMeasurement()", "record_manual_measurement", "measurementSaved"],
  ["async function saveObservation()", "record_manual_observation", "observationSaved"]
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\nasync function ", start + fn.length);
  const block = engine.slice(start, next);
  if (!block.includes('rpc("' + rpc + '"') ||
      !block.includes(savedFlag + " = true;") ||
      block.includes('.from("events").delete(') ||
      block.includes("eventCleanupFailed")) {
    throw new Error("Atomic save must not attempt separate event cleanup for " + rpc);
  }
}
console.log("✓ Atomic measurement/observation writes no longer perform separate event cleanup");

const forbiddenDirectWrite = engine.match(/\.from\(["'](?:events|measurements|observations)["']\)\s*\.(?:insert|upsert|update|delete)\s*\(/);
if (forbiddenDirectWrite) throw new Error("Audit-sensitive event/measurement/observation writes must go through validated RPCs, not direct table mutations");
console.log("✓ Tracker uses RPC-backed writes for events, measurements and observations");

const selectHelperStart = engine.indexOf("function replaceSelectOptions(");
const selectHelperEnd = engine.indexOf("\nasync function loadMeasurementReferences", selectHelperStart);
if (selectHelperStart < 0 || selectHelperEnd < 0) throw new Error("Shared select option renderer is missing");
const selectHelper = engine.slice(selectHelperStart, selectHelperEnd);
if (!selectHelper.includes("select.replaceChildren(") || !selectHelper.includes("items.map(item => new Option(")) {
  throw new Error("Shared select renderer must rebuild options with text-safe Option nodes");
}
for (const [fn, required] of [
  ["async function loadCultureOptions()", "replaceSelectOptions("],
  ["function renderBatchEnvironmentOptions()", "replaceSelectOptions("],
  ["function renderMovementEnvironmentOptions()", "replaceSelectOptions("],
  ["function prepareMovementControls(batch)", "replaceSelectOptions("],
  ["async function loadBatchPlaceOptions()", "replaceSelectOptions("]
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\n}", start);
  if (start < 0 || next < 0 || !engine.slice(start, next).includes(required)) {
    throw new Error("Batch culture/place selector must use shared option rendering: " + fn);
  }
}
console.log("✓ Culture, location and environment selectors share text-safe option rendering");

const refreshStart = engine.indexOf("async function refreshBatchViews(");
const refreshEnd = engine.indexOf("\n\nasync function loadLatestBatches()", refreshStart);
if (refreshStart < 0 || refreshEnd < 0) throw new Error("Shared batch refresh helper is missing");
const refreshHelper = engine.slice(refreshStart, refreshEnd);
if (!refreshHelper.includes("Promise.all([loadLatestBatches(), loadBatch(batchId)])") ||
    !refreshHelper.includes("isCurrentWorkspaceRevision(revision, expectedOrganizationId)")) {
  throw new Error("Batch refresh must load list/detail together and retain workspace revision guards");
}
for (const [fn, required] of [
  ["async function createBatch()", "refreshBatchViews(createdBatch.id, operationRevision, operationOrganizationId)"],
  ["async function recordBatchHarvest()", "refreshBatchViews(batchId, operationRevision, operationOrganizationId)"],
  ["async function advanceBatch()", "refreshBatchViews(batchId, operationRevision, operationOrganizationId)"],
  ["async function releaseBatch()", "refreshBatchViews(batchId, operationRevision, operationOrganizationId)"],
  ["async function moveSelectedBatch()", "refreshBatchViews(batchId, operationRevision, operationOrganizationId)"]
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\nasync function ", start + fn.length);
  const end = next < 0 ? engine.length : next;
  if (start < 0 || !engine.slice(start, end).includes(required)) {
    throw new Error("Batch mutation must use the shared guarded refresh: " + fn);
  }
}
for (const [fn, required] of [
  ["async function advanceBatch()", "p_batch_id:\n            batchId"],
  ["async function releaseBatch()", "p_batch_id:\n            batchId"],
  ["async function moveSelectedBatch()", "p_batch_id: batchId"],
  ["async function recordBatchHarvest()", "p_batch_id: batchId"]
]) {
  const start = engine.indexOf(fn);
  const next = engine.indexOf("\nasync function ", start + fn.length);
  const end = next < 0 ? engine.length : next;
  if (start < 0 || !engine.slice(start, end).includes(required)) {
    throw new Error("Batch mutation must use its captured batch id: " + fn);
  }
}
console.log("✓ Batch mutations refresh list/detail together and retain the originally selected batch id");

const statisticsStart=engine.indexOf("async function loadStatistics()");
const statisticsEnd=engine.indexOf("\nasync function ",statisticsStart+1);
const statisticsCode=engine.slice(statisticsStart,statisticsEnd);
if(statisticsStart<0||statisticsEnd<0||
   !statisticsCode.includes("const batchEventIdSet = new Set(batchEventIds);")||
   !statisticsCode.includes("cultureEventIds.filter(id => batchEventIdSet.has(id))")||
   !statisticsCode.includes("for (const batch of latestBatches)")||
   !statisticsCode.includes("if (cultureBatchIds.length === 1000) break;")||
   statisticsCode.includes("batchEventIds.includes(id)")||
   statisticsCode.includes(".filter(batch => batch.culture_id === cultureId)")) {
  throw new Error("Statistics event intersections and culture-batch selection must use indexed membership and a bounded single pass");
}
console.log("✓ Statistics uses Set membership for event intersections and a bounded single pass for culture batches");

if (!statisticsCode.includes("const firstVisibleIndex = Math.max(0, rows.length - 200);") ||
    !statisticsCode.includes("for (let index = rows.length - 1; index >= firstVisibleIndex; index--)") ||
    statisticsCode.includes("rows.slice().reverse().slice(0,200)") ||
    statisticsCode.includes("cells.forEach(") ||
    !statisticsCode.includes("appendCell(row.method || \"—\")")) {
  throw new Error("Statistics table must render the newest 200 rows in descending order without temporary row/cell arrays");
}
console.log("✓ Statistics table renders the newest 200 rows in descending order without temporary row/cell arrays");

const dataChartStart=statisticsCode.indexOf("let min=Infinity,max=-Infinity;");
const dataChartEnd=statisticsCode.indexOf("const xl=document.createElementNS",dataChartStart);
const dataChart=statisticsCode.slice(dataChartStart,dataChartEnd);
if(dataChartStart<0||dataChartEnd<0||
   !dataChart.includes("for (const row of plotted)")||
   !dataChart.includes("let pointCoordinates=\"\";")||
   !dataChart.includes("pointCoordinates+=(i?\" \" : \"\")")||
   !dataChart.includes("for(let i=0;i<plotted.length;i++)")||
   dataChart.includes("plotted.map(row=>row.plotValue)")||
   dataChart.includes("plotted.map((row,i)=>")||
   dataChart.includes("plotted.forEach(")) {
  throw new Error("Data SVG rendering must compute bounds and points without intermediate value/coordinate arrays");
}
console.log("✓ Data SVG computes bounds and polyline coordinates without intermediate arrays");

const comparableStart=statisticsCode.indexOf("const canonical = variable?.canonical_unit_code;");
const comparableEnd=statisticsCode.indexOf("const excluded = prepared.length - plotted.length;",comparableStart);
const comparableCode=statisticsCode.slice(comparableStart,comparableEnd);
if(comparableStart<0||comparableEnd<0||
   !comparableCode.includes("const plotted = [];")||
   !comparableCode.includes("let comparisonUnit = canonical;")||
   !comparableCode.includes("let comparisonUnitResolved = Boolean(canonical);")||
   !comparableCode.includes("if (!comparisonUnitResolved)")||
   !comparableCode.includes("comparisonUnit = preparedRow.plotUnit;")||
   !comparableCode.includes("if (comparisonUnit && preparedRow.plotUnit === comparisonUnit) plotted.push(preparedRow);")||
   !comparableCode.includes("prepared.push(preparedRow);")||
   comparableCode.includes("prepared.filter(row => row.plotUnit")) {
  throw new Error("Comparable statistics must be selected during the numeric preparation pass while preserving canonical/first-row unit fallback");
}
console.log("✓ Comparable statistics are collected during numeric preparation without a second filtering pass");

const lineageStart=engine.indexOf("const descendantsByDepth = new Map();");
const lineageEnd=engine.indexOf("const renderNode = (row, label",lineageStart);
const lineageGrouping=engine.slice(lineageStart,lineageEnd);
if(lineageStart<0||lineageEnd<0||
   !lineageGrouping.includes("let descendantCount = 0;")||
   !lineageGrouping.includes("generation.items.push({ row: child, label: generation.label, depth });")||
   !lineageGrouping.includes("descendantCount < 200")||
   !lineageGrouping.includes("if (descendantCount >= 200) break;")||
   !lineageGrouping.includes("descendantsByDepth.keys()")||
   !lineageGrouping.includes("generation.items, 'descendant'")||
   lineageGrouping.includes("descendants.filter(")||
   lineageGrouping.includes("descendants.map(")) {
  throw new Error("Lineage descendants must be grouped by generation during bounded BFS, without repeated full-list filtering/mapping");
}
console.log("✓ Lineage descendants are grouped during bounded BFS and rendered without per-generation rescans");

if (!engine.includes("if (!ancestors.length && !descendantCount)") ||
    engine.includes("if (!ancestors.length && !descendants.length)")) {
  throw new Error("Lineage empty state must use the grouped descendant count after removing the flat descendants array");
}
console.log("✓ Lineage empty state uses the grouped descendant count without stale flat-array references");

const cultureDetailStart=engine.indexOf("async function loadCultureDetail(");
const cultureDetailEnd=engine.indexOf("\nfunction ",cultureDetailStart);
const cultureDetailCode=engine.slice(cultureDetailStart,cultureDetailEnd);
if(cultureDetailStart<0||cultureDetailEnd<0||
   !cultureDetailCode.includes("const variableLabelsByCode = new Map(measurementVariables.map(item => [item.code, item.label]));")||
   !cultureDetailCode.includes("variableLabelsByCode.get(code)")||
   !cultureDetailCode.includes("const eventIdSet = new Set(linkedEventIds);")||
   cultureDetailCode.includes("measurementVariables.find(item => item.code === code)")||
   cultureDetailCode.includes("new Set(events.map(event => event.id))")) {
  throw new Error("Culture detail must index variable labels once and reuse the linked event IDs for membership checks");
}
console.log("✓ Culture detail uses a variable-label index and reuses linked event IDs");

const cultureCatalogStart=engine.indexOf("function renderCultureCatalog()");
const cultureCatalogEnd=engine.indexOf("\nfunction ",cultureCatalogStart+1);
const cultureCatalogCode=engine.slice(cultureCatalogStart,cultureCatalogEnd);
if(cultureCatalogStart<0||cultureCatalogEnd<0||
   !engine.includes("const cultureCatalogTypeCache = new WeakMap();")||
   !cultureCatalogCode.includes("cultureCatalogTypeCache.get(cultureOptions)")||
   !cultureCatalogCode.includes("cultureCatalogTypeCache.set(cultureOptions, types)")||
   !cultureCatalogCode.includes("const optionsMatch = typeFilter.options.length === types.length + 1")||
   !cultureCatalogCode.includes("if (!optionsMatch)")||
   cultureCatalogCode.includes("typeFilter.innerHTML = '<option value=\\"\\">Tous les types</option>'")) {
  throw new Error("Culture catalog type options must be cached per culture registry and DOM options must not be rebuilt on every search keystroke");
}
console.log("✓ Culture catalog caches sorted type options per registry and avoids rebuilding unchanged filter DOM");

if (!engine.includes("const cultureCatalogSearchCache = new WeakMap();") ||
    !cultureCatalogCode.includes("cultureCatalogSearchCache.get(cultureOptions)") ||
    !cultureCatalogCode.includes("cultureCatalogSearchCache.set(cultureOptions, searchIndex)") ||
    !cultureCatalogCode.includes("String(culture.code || \\"\\").toLocaleLowerCase(\\"fr\\")") ||
    !cultureCatalogCode.includes("String(culture.culture_type || \\"\\").toLocaleLowerCase(\\"fr\\")") ||
    !cultureCatalogCode.includes("searchableFields[0].includes(query) || searchableFields[1].includes(query)") ||
    cultureCatalogCode.includes("[culture.code, culture.culture_type].some(") ||
    cultureCatalogCode.includes("cultureOptions.filter(culture =>")) {
  throw new Error("Culture catalog search must reuse per-registry normalized fields and preserve separate code/type matching");
}
console.log("✓ Culture catalog search reuses normalized code/type fields and avoids per-keystroke normalization allocations");

if (!cultureCatalogCode.includes("let searchIndex = query ? cultureCatalogSearchCache.get(cultureOptions) : null;") ||
    !cultureCatalogCode.includes("if (query && !searchIndex)") ||
    !cultureCatalogCode.includes("if (!query) {") ||
    !cultureCatalogCode.includes("filtered.push(culture);") ||
    !cultureCatalogCode.includes("continue;") ||
    cultureCatalogCode.includes("const searchableFields = searchIndex.get(culture) || [\\"\\", \\"\\"];")) {
  throw new Error("Culture catalog must skip search-index construction and lookup entirely for an empty query");
}
console.log("✓ Culture catalog skips normalized search-index construction for an empty query");


if (!cultureCatalogCode.includes('if (list.dataset.cultureActionsBound !== "true")') ||
    !cultureCatalogCode.includes('list.addEventListener("click", event =>') ||
    !cultureCatalogCode.includes('event.target?.closest?.("button[data-culture-action]")') ||
    !cultureCatalogCode.includes('cultureOptions.find(item => String(item.id) === cultureId)') ||
    (cultureCatalogCode.match(/dataset.cultureId = String\\(culture.id\\)/g) || []).length !== 3 ||
    cultureCatalogCode.includes('Action.addEventListener("click"')) {
  throw new Error("Culture catalog actions must use one delegated list listener rather than per-row click closures");
}
for (const required of [
  'if (actionType === "history")',
  'loadCultureDetail(culture.id)',
  'observationAtInput.value',
  'measurementAtInput.value',
  'activateWorkspaceModule("measurementCard")',
  'observationValueInput : measurementVariableSelect'
]) {
  if (!cultureCatalogCode.includes(required)) {
    throw new Error("Delegated culture action handling lost behavior: " + required);
  }
}
console.log("✓ Culture catalog uses one delegated click listener and preserves observe/measure/history actions");

if (!cultureCatalogCode.includes("const fragment = document.createDocumentFragment();") ||
    !cultureCatalogCode.includes("fragment.appendChild(row);") ||
    !cultureCatalogCode.includes("list.appendChild(fragment);") ||
    cultureCatalogCode.includes("list.appendChild(row);")) {
  throw new Error("Culture catalog rows must be assembled in a DocumentFragment and inserted into the live list once");
}
console.log("✓ Culture catalog batches row insertion through one DocumentFragment append");

if (!engine.includes("const cultureCatalogDateCache = new WeakMap();") ||
    !cultureCatalogCode.includes("cultureCatalogDateCache.get(cultureOptions)") ||
    !cultureCatalogCode.includes("cultureCatalogDateCache.set(cultureOptions, dateLabels)") ||
    !cultureCatalogCode.includes("const startedAt = culture.started_at || \\"\\";") ||
    !cultureCatalogCode.includes("dateLabel.startedAt !== startedAt") ||
    !cultureCatalogCode.includes("date.textContent = dateLabel.text;")) {
  throw new Error("Culture catalog must cache localized date labels per registry and invalidate each label when started_at changes");
}
console.log("✓ Culture catalog reuses localized date labels and refreshes them when started_at changes");

const cultureActionsStart = cultureCatalogCode.indexOf("const actions = document.createElement(\"div\");");
const cultureActionsEnd = cultureCatalogCode.indexOf("actions.append(observeAction, measureAction, detailAction);", cultureActionsStart);
const cultureActionsCode = cultureCatalogCode.slice(cultureActionsStart, cultureActionsEnd);
if (cultureActionsStart < 0 || cultureActionsEnd < 0 ||
    !cultureActionsCode.includes("const cultureId = String(culture.id);") ||
    !cultureActionsCode.includes('const actionCultureLabel = culture.code || "cette culture";') ||
    (cultureActionsCode.split("dataset.cultureId = cultureId;").length - 1) !== 3 ||
    (cultureActionsCode.split("String(culture.id)").length - 1) !== 1 ||
    !cultureActionsCode.includes('"Ajouter une observation à " + actionCultureLabel') ||
    !cultureActionsCode.includes('"Ajouter une mesure à " + actionCultureLabel')) {
  throw new Error("Culture catalog actions must reuse the row culture ID and accessible label without repeating conversions");
}
console.log("✓ Culture catalog action metadata reuses one culture ID conversion and one accessible label per row");

if (!engine.includes("const cultureCatalogIdCache = new WeakMap();") ||
    !cultureCatalogCode.includes("cultureCatalogIdCache.get(cultureOptions)") ||
    !cultureCatalogCode.includes("cultureCatalogIdCache.set(cultureOptions, culturesById)") ||
    !cultureCatalogCode.includes("culturesById.set(String(item.id), item)") ||
    !cultureCatalogCode.includes("const culture = culturesById.get(cultureId);") ||
    cultureCatalogCode.includes("cultureOptions.find(item => String(item.id) === cultureId)")) {
  throw new Error("Culture catalog delegated actions must resolve IDs through a registry-scoped Map rather than scan the culture array per click");
}
console.log("✓ Culture catalog delegated actions use a cached ID index instead of a linear lookup per click");

const cultureLoaderStart = engine.indexOf("async function loadCultureOptions()");
const cultureLoaderEnd = engine.indexOf("\n/*", cultureLoaderStart);
const cultureLoaderCode = engine.slice(cultureLoaderStart, cultureLoaderEnd);
if (cultureLoaderStart < 0 || cultureLoaderEnd < 0 ||
    !engine.includes("Catalog caches are scoped to each freshly filtered registry array.") ||
    !cultureLoaderCode.includes("cultureOptions = (data || []).filter(culture =>") ||
    /cultureOptions\.(?:push|splice|sort|reverse)\s*\(/.test(engine)) {
  throw new Error("Culture catalog caches require a freshly replaced registry array and must not rely on in-place registry mutation");
}
console.log("✓ Culture catalog cache invalidation is tied to a freshly filtered registry array");

const historyIndexesStart = engine.indexOf("function createWorkspaceHistoryIndexes()");
const historyIndexesEnd = engine.indexOf("\nfunction belongsToActiveWorkspace", historyIndexesStart);
const historyIndexesCode = engine.slice(historyIndexesStart, historyIndexesEnd);
if (historyIndexesStart < 0 || historyIndexesEnd < 0 ||
    !historyIndexesCode.includes("for (const item of cultureOptions)") ||
    !historyIndexesCode.includes("indexes.cultureIds.add(item.id)") ||
    !historyIndexesCode.includes("indexes.culturesById.set(item.id, item)") ||
    !historyIndexesCode.includes("for (const item of plantCultureOptions)") ||
    !historyIndexesCode.includes("indexes.plantIds.add(item.id)") ||
    !historyIndexesCode.includes("indexes.plantsById.set(item.id, item)") ||
    !historyIndexesCode.includes("for (const item of latestBatches)") ||
    !historyIndexesCode.includes("indexes.batchesById.set(item.id, item)") ||
    !historyIndexesCode.includes("for (const item of measurementVariables)") ||
    !historyIndexesCode.includes("indexes.variablesByCode.set(item.code, item)") ||
    /(?:cultureOptions|plantCultureOptions|latestBatches|measurementVariables)\.map\(/.test(historyIndexesCode)) {
  throw new Error("Workspace history indexes must be populated directly without intermediate mapped arrays");
}
console.log("✓ Workspace history indexes are populated in direct passes without temporary mapped arrays");

const cultureLookupStart = engine.indexOf("function getCultureCatalogItemById(");
const cultureLookupEnd = engine.indexOf("\nfunction ", cultureLookupStart + 10);
const cultureLookupCode = engine.slice(cultureLookupStart, cultureLookupEnd);
const cultureDetailStart = engine.indexOf("async function loadCultureDetail(cultureId)");
const cultureDetailEnd = engine.indexOf("\\nasync function ", cultureDetailStart + 20);
const cultureDetailCode = engine.slice(cultureDetailStart, cultureDetailEnd);
if (cultureLookupStart < 0 || cultureLookupEnd < 0 ||
    !cultureLookupCode.includes("cultureCatalogIdCache.get(cultureOptions)") ||
    !cultureLookupCode.includes("cultureCatalogIdCache.set(cultureOptions, culturesById)") ||
    !cultureLookupCode.includes("culturesById.get(String(cultureId))") ||
    !cultureDetailCode.includes("getCultureCatalogItemById(cultureId)") ||
    cultureDetailCode.includes("cultureOptions.find(item => item.id === cultureId)") ||
    !cultureDetailCode.includes("for (const item of measurementVariables) variableLabelsByCode.set(item.code, item.label)") ||
    cultureDetailCode.includes("new Map(measurementVariables.map(")) {
  throw new Error("Culture detail must reuse the registry-scoped ID index and build variable labels without temporary mapped arrays");
}
console.log("✓ Culture detail reuses the catalog ID index and avoids temporary variable-label arrays");












const statisticsStart = engine.indexOf("async function loadStatistics()");
const statisticsEnd = engine.indexOf("\nfunction ", statisticsStart + 20);
const statisticsCode = engine.slice(statisticsStart, statisticsEnd);
if (!engine.includes("function getCultureCatalogIndex()") ||
    !engine.includes("return getCultureCatalogIndex().get(String(cultureId))") ||
    !statisticsCode.includes("cultureById = getCultureCatalogIndex()") ||
    statisticsCode.includes("new Map(cultureOptions.map(")) {
  throw new Error("Statistics must reuse the registry-scoped culture catalog index");
}
console.log("✓ Statistics rendering reuses the registry-scoped culture index");


const statisticsEventScopeStart = engine.indexOf("async function loadStatistics()");
const statisticsEventScopeEnd = engine.indexOf("\\nfunction ", statisticsEventScopeStart + 20);
const statisticsEventScopeCode = engine.slice(statisticsEventScopeStart, statisticsEventScopeEnd);
if (!statisticsEventScopeCode.includes("const workspaceEventIdSet = new Set();") ||
    !statisticsEventScopeCode.includes("for (const result of eventResults)") ||
    !statisticsEventScopeCode.includes("for (const event of result.data || []) workspaceEventIdSet.add(event.id);") ||
    !statisticsEventScopeCode.includes("const workspaceEventIds = [...workspaceEventIdSet];") ||
    statisticsEventScopeCode.includes("eventResults.flatMap(") ||
    statisticsEventScopeCode.includes("(result.data || []).map(event => event.id)")) {
  throw new Error("Statistics event scope must deduplicate IDs in a direct pass without flatMap/map intermediate arrays");
}
console.log("✓ Statistics event IDs are deduplicated in a direct pass without nested temporary arrays");

const statisticsSortStart = engine.indexOf("async function loadStatistics()");
const statisticsSortEnd = engine.indexOf("\\nfunction ", statisticsSortStart + 20);
const statisticsSortCode = engine.slice(statisticsSortStart, statisticsSortEnd);
if (!statisticsSortCode.includes("const rows = data || [];") ||
    !statisticsSortCode.includes("rows.sort((a,b) => {") || !statisticsSortCode.includes("if (!Number.isFinite(aTimestamp)) return Number.isFinite(bTimestamp) ? -1 : 0;") ||
    statisticsSortCode.includes("(data || []).slice().sort(")) {
  throw new Error("Statistics rows must be sorted in their request-local array without cloning the full result set");
}
console.log("✓ Statistics rows are sorted in place without a redundant full-array clone");

const statisticsTimestampStart = engine.indexOf("async function loadStatistics()");
const statisticsTimestampEnd = engine.indexOf("\\nfunction ", statisticsTimestampStart + 20);
const statisticsTimestampCode = engine.slice(statisticsTimestampStart, statisticsTimestampEnd);
if (!statisticsTimestampCode.includes("const measurementTimestamps = new WeakMap();") ||
    !statisticsTimestampCode.includes("for (const row of rows) measurementTimestamps.set(row, row.measured_at ? Date.parse(row.measured_at) : NaN);") ||
    !statisticsTimestampCode.includes("if (!Number.isFinite(aTimestamp)) return Number.isFinite(bTimestamp) ? -1 : 0;") ||
    !statisticsTimestampCode.includes("if (!Number.isFinite(bTimestamp)) return 1;") ||
    !statisticsTimestampCode.includes("return aTimestamp - bTimestamp;") ||
    statisticsTimestampCode.includes("rows.sort((a,b) => new Date(a.measured_at || 0).getTime()")) {
  throw new Error("Statistics sorting must parse each measurement timestamp once rather than constructing dates in every comparator call");
}
console.log("✓ Statistics sorting caches each measurement timestamp before comparison");

const statisticsDateLabelHelper = 'const formatMeasurementDateTime = (row, fallback) => {';
if (!statisticsTimestampCode.includes(statisticsDateLabelHelper) ||
    !statisticsTimestampCode.includes('const measurementDateTimeLabels = new WeakMap();') ||
    !statisticsTimestampCode.includes('preparedRow.plotDateTimeLabel = formatMeasurementDateTime(row, L.unknownDate);') ||
    !statisticsTimestampCode.includes('if (comparisonUnit && preparedRow.plotUnit === comparisonUnit && Number.isFinite(preparedRow.plotTimestamp)) {') ||
    !statisticsTimestampCode.includes('const timestamp = measurementTimestamps.get(row);') ||
    !statisticsTimestampCode.includes('if (!Number.isFinite(timestamp)) return fallback;') ||
    !statisticsTimestampCode.includes('new Date(timestamp).toLocaleString("fr-FR")') ||
    !statisticsTimestampCode.includes('Number.isFinite(plotted[0].plotTimestamp)') ||
    !statisticsTimestampCode.includes('plotTimestamp: measurementTimestamps.get(row)') ||
    !statisticsTimestampCode.includes('new Date(plotted[0].plotTimestamp).toLocaleDateString("fr-FR")') ||
    !statisticsTimestampCode.includes('title.textContent=row.plotDateTimeLabel+') ||
    !statisticsTimestampCode.includes('appendCell(formatMeasurementDateTime(row, "Date inconnue"));') ||
    statisticsTimestampCode.includes('new Date(row.measured_at).toLocaleString("fr-FR")') && !statisticsTimestampCode.includes('measurementDateTimeLabels.set(row, new Date(row.measured_at).toLocaleString("fr-FR"))')) {
  throw new Error("Statistics date labels must share a lazy WeakMap cache between SVG tooltips and table rows");
}
console.log("✓ Statistics date labels share a lazy per-row cache between chart and table");

const statisticsSvgPointsStart = statisticsTimestampCode.indexOf('const pointNodes=document.createDocumentFragment();');
const statisticsSvgPointsEnd = statisticsTimestampCode.indexOf('svg.appendChild(pointNodes);', statisticsSvgPointsStart);
const statisticsSvgPointsCode = statisticsTimestampCode.slice(statisticsSvgPointsStart, statisticsSvgPointsEnd);
if (statisticsSvgPointsStart < 0 || statisticsSvgPointsEnd < 0 ||
    !statisticsSvgPointsCode.includes('const row=plotted[i],pointX=x(i),pointY=y(row.plotValue);') ||
    !statisticsSvgPointsCode.includes('circle.setAttribute("cx",pointX);circle.setAttribute("cy",pointY);') ||
    !statisticsSvgPointsCode.includes('pointCoordinates+=(i?" ":"")+pointX+","+pointY;') ||
    statisticsSvgPointsCode.includes('x(i)') && statisticsSvgPointsCode.split('x(i)').length > 2 ||
    statisticsSvgPointsCode.includes('y(row.plotValue)') && statisticsSvgPointsCode.split('y(row.plotValue)').length > 2) {
  throw new Error("Statistics SVG points must compute each point coordinate once and reuse it for the polyline and marker");
}
console.log("✓ Statistics SVG point coordinates are computed once and reused");

const statisticsTableStart = statisticsTimestampCode.indexOf('const firstVisibleIndex = Math.max(0, rows.length - 200);');
const statisticsTableEnd = statisticsTimestampCode.indexOf('if (rows.length > 200)', statisticsTableStart);
const statisticsTableCode = statisticsTimestampCode.slice(statisticsTableStart, statisticsTableEnd);
if (statisticsTableStart < 0 || statisticsTableEnd < 0 ||
    !statisticsTableCode.includes('const tableRows = document.createDocumentFragment();') ||
    !statisticsTableCode.includes('const appendCell = (tr, value) =>') ||
    !statisticsTableCode.includes('tableRows.appendChild(tr);') ||
    !statisticsTableCode.includes('tbody.appendChild(tableRows);') ||
    statisticsTableCode.includes('tbody.appendChild(tr);')) {
  throw new Error("Statistics table rows must be assembled in one fragment with a shared cell helper");
}
console.log("✓ Statistics table rows are inserted in one fragment");
if (!statisticsTableCode.includes('cultureById.get(String(row.culture_id))') ||
    !statisticsTableCode.includes('row.culture_id ? cultureById.get(String(row.culture_id)) : null')) {
  throw new Error("Statistics table culture lookups must normalize IDs to the catalog index key type");
}
console.log("✓ Statistics table culture IDs are normalized before index lookup");
if (!statisticsPreparationCode.includes('String(batch.culture_id) !== String(cultureId)')) {
  throw new Error("Statistics batch-to-culture matching must normalize both identifier values");
}
console.log("✓ Statistics batch-to-culture matching normalizes identifier types");







const statisticsPreparationStart = engine.indexOf("async function loadStatistics()");
const statisticsPreparationEnd = engine.indexOf("\nfunction ", statisticsPreparationStart + 20);
const statisticsPreparationCode = engine.slice(statisticsPreparationStart, statisticsPreparationEnd);
const statisticsQueryStart = engine.indexOf('let query = supabaseClient.from("measurements").select("id, variable_code, raw_value');
const statisticsQueryEnd = engine.indexOf("const queryResult =", statisticsQueryStart);
const statisticsQueryCode = engine.slice(statisticsQueryStart, statisticsQueryEnd);
if (!statisticsQueryCode.includes("const periodEnd = new Date();") ||
    !statisticsQueryCode.includes("const periodStart = new Date(periodEnd);") ||
    !statisticsQueryCode.includes('query.gte("measured_at", periodStart.toISOString()).lte("measured_at", periodEnd.toISOString())')) {
  throw new Error("Finite statistics periods must be bounded by both start and current end timestamps");
}
console.log("✓ Statistics date windows exclude future measurements beyond the captured period end");

if (!statisticsPreparationCode.includes('const hasNormalizedValue = row.normalized_value !== null && row.normalized_value !== undefined && row.normalized_value !== "";') ||
    !statisticsPreparationCode.includes('const raw = hasNormalizedValue ? row.normalized_value : row.raw_value;') ||
    !statisticsPreparationCode.includes('hasNormalizedValue ? row.normalized_unit_code : row.raw_unit_code') ||
    !statisticsPreparationCode.includes('normalized: hasNormalizedValue,')) {
  throw new Error("A present normalized value must never fall back to raw data when its normalized unit is missing");
}
console.log("✓ Statistics never silently pairs a normalized value with the raw unit");

const comparisonCodeStart = engine.indexOf("const measurementVariableByCode = new Map(measurementVariables.map(variable => [variable.code, variable]));");
const comparisonCodeEnd = engine.indexOf("batches.forEach(batch => {", comparisonCodeStart);
const comparisonCode = engine.slice(comparisonCodeStart, comparisonCodeEnd);
if (!comparisonCode.includes('row.quality_state === "excluded"') ||
    !comparisonCode.includes('const hasNormalizedValue = row.normalized_value !== null && row.normalized_value !== undefined && row.normalized_value !== "";') ||
    !comparisonCode.includes('hasNormalizedValue ? row.normalized_unit_code : row.raw_unit_code') ||
    !comparisonCode.includes('!unit || unit.dimension !== variable.dimension') ||
    !comparisonCode.includes('Number.isFinite(value)') ||
    !comparisonCode.includes('JSON.stringify([comparable.variable, comparable.unit, comparable.quality])') ||
    !comparisonCode.includes('JSON.parse(key)')) {
  throw new Error("Comparative summaries must include only numeric, dimension-compatible measurements with an explicit matching unit");
}
console.log("✓ Comparative summaries exclude incomplete, excluded and dimension-incompatible measurements");

if (!statisticsPreparationCode.includes('const unitByCode = new Map(measurementUnits.map(unit => [unit.code, unit]));') ||
    !statisticsPreparationCode.includes('canonicalUnit.dimension === variable.dimension') ||
    !statisticsPreparationCode.includes('const hasVariableDimension = typeof variable?.dimension === "string"') ||
    !statisticsPreparationCode.includes('plotUnitDefinition?.dimension === variable.dimension') ||
    !statisticsPreparationCode.includes('if (!comparisonUnitResolved && unitMatchesVariableDimension)') ||
    !statisticsPreparationCode.includes('unitMatchesVariableDimension && preparedRow.plotUnit === comparisonUnit')) {
  throw new Error("Statistics plotting must validate canonical and observed unit dimensions against the selected variable");
}
console.log("✓ Statistics plotting rejects units whose catalog dimension differs from the selected variable");

if (!statisticsPreparationCode.includes("let numericValueCount = 0;") ||
    !statisticsPreparationCode.includes("numericValueCount++;") ||
    !statisticsPreparationCode.includes("const excluded = numericValueCount - plotted.length;") ||
    !statisticsPreparationCode.includes("String(numericValueCount)") ||
    statisticsPreparationCode.includes("const prepared = [];") ||
    statisticsPreparationCode.includes("prepared.push(") ||
    statisticsPreparationCode.includes("prepared.length")) {
  throw new Error("Statistics preparation must count numeric values without allocating a redundant prepared array");
}
console.log("✓ Statistics preparation counts numeric values without a redundant prepared array");


const statisticsTenantScope = statisticsPreparationCode;
const measurementQueryStart = statisticsTenantScope.indexOf('let query = supabaseClient.from("measurements")');
const measurementQueryEnd = statisticsTenantScope.indexOf(';', measurementQueryStart);
const measurementQueryCode = statisticsTenantScope.slice(measurementQueryStart, measurementQueryEnd);
const batchEventQueryStart = statisticsTenantScope.indexOf('const {data: batchEvents, error: batchEventsError}');
const batchEventQueryEnd = statisticsTenantScope.indexOf(';', batchEventQueryStart);
const batchEventQueryCode = statisticsTenantScope.slice(batchEventQueryStart, batchEventQueryEnd);
const cultureEventQueryStart = statisticsTenantScope.indexOf('const cultureEventsQuery = supabaseClient.from("events")');
const cultureEventQueryEnd = statisticsTenantScope.indexOf(';', cultureEventQueryStart);
const cultureEventQueryCode = statisticsTenantScope.slice(cultureEventQueryStart, cultureEventQueryEnd);
if (measurementQueryStart < 0 || !measurementQueryCode.includes('.eq("organization_id", loadOrganizationId)') ||
    batchEventQueryStart < 0 || !batchEventQueryCode.includes('.eq("organization_id", loadOrganizationId)') ||
    cultureEventQueryStart < 0 || !cultureEventQueryCode.includes('.eq("organization_id", loadOrganizationId)') ||
    !statisticsTenantScope.includes('eventQueries.push(supabaseClient.from("events").select("id").eq("organization_id", loadOrganizationId)')) ||
    !statisticsTenantScope.includes('isCurrentStatisticsRequest(requestId, loadRevision, loadOrganizationId, domain)')) {
  throw new Error("Statistics data queries must remain organization-scoped and stale-request guarded");
}
console.log("✓ Statistics measurement and event queries retain organization scoping and stale-request guards");

if (!statisticsPreparationCode.includes('const visibleVariables = workspaceMeasurementVariables(measurementVariables, domain);') ||
    !statisticsPreparationCode.includes('const visibleTargets = domain === "agronomy" ? plantCultureOptions : cultureOptions;') ||
    !statisticsPreparationCode.includes('visibleVariables.some(variable => variable.code === variableCode)') ||
    !statisticsPreparationCode.includes('visibleTargets.some(target => String(target.id) === String(selectedTargetId))') ||
    !statisticsPreparationCode.includes('latestBatches.some(batch => String(batch.id) === String(batchId))') ||
    !statisticsPreparationCode.includes('Filtre invalide ou périmé. Actualisez les filtres.')) {
  throw new Error("Statistics filters must be validated against the active workspace catalogs before querying");
}
console.log("✓ Statistics filters are validated against active workspace catalogs before Supabase queries");

if (!statisticsPreparationCode.includes('const periodDays = period === "all" ? null : Number(period);') ||
    !statisticsPreparationCode.includes('Number.isSafeInteger(periodDays)') ||
    !statisticsPreparationCode.includes('periodDays <= 0 || periodDays > 3650') ||
    !statisticsPreparationCode.includes('if (periodDays !== null)') ||
    !statisticsPreparationCode.includes('since.setDate(since.getDate() - periodDays)') ||
    !statisticsPreparationCode.includes('const sinceIso = since.toISOString();') ||
    statisticsPreparationCode.includes('Number(period)); query = query.gte')) {
  throw new Error("Statistics period must be validated as a bounded positive integer before constructing the date filter");
}
console.log("✓ Statistics period is validated before its date filter is constructed");





const demoChartStart = engine.indexOf("const demoSets = {");
const demoChartEnd = engine.indexOf("const note=document.createElement", demoChartStart);
const demoChartCode = engine.slice(demoChartStart, demoChartEnd);
if (!demoChartCode.includes('let demoPointCoordinates="";') ||
    !demoChartCode.includes('demoPointCoordinates+=(i?" ":"")+x(i)+","+y(values[i]);') ||
    !demoChartCode.includes('polyline.setAttribute("points",demoPointCoordinates)') ||
    demoChartCode.includes("values.map(") ||
    demoChartCode.includes(".join(\" \" )")) {
  throw new Error("Illustrative chart coordinates must be assembled directly without a mapped temporary array");
}
console.log("✓ Illustrative chart coordinates are assembled without a mapped temporary array");

const batchDateSummaryStart = engine.indexOf("const latestMeasurementTimestamp = linkedRows.reduce(");
const batchDateSummaryEnd = engine.indexOf("const values = [", batchDateSummaryStart);
const batchDateSummary = engine.slice(batchDateSummaryStart, batchDateSummaryEnd);
if (batchDateSummaryStart < 0 || batchDateSummaryEnd < 0 ||
    !batchDateSummary.includes("Date.parse(row.measured_at)") ||
    !batchDateSummary.includes("Number.isFinite(timestamp)") ||
    !batchDateSummary.includes("new Date(latestMeasurementTimestamp)")) {
  throw new Error("Batch comparison summary must ignore invalid measurement timestamps when finding the latest date");
}
const measurementHistoryDateStart = engine.indexOf('const stamp = Number.isFinite(timestamp) ? new Date(timestamp).toLocaleString() : "Date inconnue";');
const measurementHistoryDateEnd = engine.indexOf("const note =", measurementHistoryDateStart);
const measurementHistoryDate = engine.slice(measurementHistoryDateStart - 100, measurementHistoryDateEnd);
if (measurementHistoryDateStart < 0 || measurementHistoryDateEnd < 0 ||
    !measurementHistoryDate.includes("Number.isFinite(timestamp)") ||
    !measurementHistoryDate.includes('"Date inconnue"') ||
    measurementHistoryDate.includes("new Date(row.measured_at).toLocaleString()")) {
  throw new Error("Measurement history must render missing and invalid timestamps consistently as unknown");
}
console.log("✓ Batch comparison summaries and measurement history ignore invalid dates instead of displaying Invalid Date");



const comparisonPagingStart = engine.indexOf("async function fetchAllComparisonPages(");
const comparisonPagingEnd = engine.indexOf("function fetchComparisonRows(", comparisonPagingStart);
const comparisonPaging = engine.slice(comparisonPagingStart, comparisonPagingEnd);
if (comparisonPagingStart < 0 || comparisonPagingEnd < 0 ||
    !comparisonPaging.includes("queryBuilder.range(from, from + pageSize - 1)") ||
    !comparisonPaging.includes("if (page.length < pageSize) return { data: rows, error: null };") ||
    !comparisonPaging.includes("from += pageSize")) {
  throw new Error("Batch comparison must fetch every page rather than silently truncating at the first 1,000 rows");
}
const historyCapStart = engine.indexOf("async function loadWorkspaceHistoryRows(");
const historyCapEnd = engine.indexOf("async function loadWorkspaceHistories()", historyCapStart);
const historyCap = engine.slice(historyCapStart, historyCapEnd);
const measurementHistoryCapStart = engine.indexOf("async function loadRecentMeasurements(");
const measurementHistoryCapEnd = engine.indexOf("async function saveObservation()", measurementHistoryCapStart);
const measurementHistoryCap = engine.slice(measurementHistoryCapStart, measurementHistoryCapEnd);
if (!historyCap.includes("capped: rows.length === 1000") ||
    !measurementHistoryCap.includes("const { rows, eventsById, capped } = history;") ||
    !measurementHistoryCap.includes('cultureWorkflowText("measurementHistoryCapped")') ||
    !measurementHistoryCap.includes("measurementHistory.appendChild(notice)")) {
  throw new Error("Measurement history must disclose when its organization-wide 1,000-row source query may be truncated");
}
const statsCapStart = engine.indexOf("async function loadStatistics()");
const statsCapEnd = engine.indexOf("\nasync function ", statsCapStart + 20);
const statsCap = engine.slice(statsCapStart, statsCapEnd);
if (!statsCap.includes("rows.length >= 1000 ? L.capped") ||
    !statsCap.includes("query = supabaseClient.from(\"measurements\")") ||
    !statsCap.includes(".limit(1000)")) {
  throw new Error("Statistics must keep an explicit truncation warning at its 1,000-row cap");
}
console.log("✓ Measurement history and statistics disclose their 1,000-row limits; batch comparisons page through all results");


const sharedCultureWarningStart = engine.indexOf("const selectedCultureIds = batches.map(batch => batch.culture_id).filter(Boolean);");
const sharedCultureWarningEnd = engine.indexOf("const statusParts = [", sharedCultureWarningStart);
const sharedCultureWarning = engine.slice(sharedCultureWarningStart, sharedCultureWarningEnd);
if (sharedCultureWarningStart < 0 || sharedCultureWarningEnd < 0 ||
    !sharedCultureWarning.includes("selectedCultureIds.length - new Set(selectedCultureIds).size") ||
    !sharedCultureWarning.includes("labels.sharedCulture(sharedCultureCount)")) {
  throw new Error("Batch comparison must disclose repeated culture measurements when multiple selected batches share one culture");
}
const comparisonStart = engine.indexOf("async function compareSelectedBatches()");
const comparisonEnd = engine.indexOf("\nasync function ", comparisonStart + 40);
const comparison = engine.slice(comparisonStart, comparisonEnd);
if (!["leurs mesures de culture sont répétées","their culture measurements are repeated","as suas medições são repetidas","وتتكرر قياساتها"].every(phrase => comparison.includes(phrase))) {
  throw new Error("Shared-culture comparison warning must be localized across supported languages");
}
console.log("✓ Batch comparison warns when a shared culture causes the same culture measurements to appear in multiple batch rows");
