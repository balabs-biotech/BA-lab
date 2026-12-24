import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const html = readFileSync(new URL("../apps/web/greentech/index.html", import.meta.url), "utf8");
const shellCss = readFileSync(new URL("../apps/web/shared/product-shell.css", import.meta.url), "utf8");
const greenTechCss = readFileSync(new URL("../apps/web/greentech/greentech.css", import.meta.url), "utf8");
const authApp = readFileSync(new URL("../apps/web/greentech/app.mjs", import.meta.url), "utf8");
const authModule = readFileSync(new URL("../apps/web/greentech/auth.mjs", import.meta.url), "utf8");
const dataAdapter = readFileSync(new URL("../apps/web/greentech/data.mjs", import.meta.url), "utf8");
const assistantImport = readFileSync(new URL("../apps/web/greentech/assistant-import.mjs", import.meta.url), "utf8");
const siteContextModule = readFileSync(new URL("../apps/web/greentech/site-context.mjs", import.meta.url), "utf8");
assert.match(siteContextModule, /previousSite\.id !== nextSite\.id/, "site context comparison includes stable site identity");
assert.match(siteContextModule, /previousSite\.latitude/, "site context comparison includes latitude");
assert.match(siteContextModule, /previousSite\.longitude/, "site context comparison includes longitude");

const futureWorkspaceStart = html.indexOf('<details class="future-workspaces">');
const futureWorkspaceEnd = html.indexOf("</details>", futureWorkspaceStart);
assert.ok(futureWorkspaceStart >= 0 && futureWorkspaceEnd > futureWorkspaceStart,
  "unfinished destinations must be grouped in a native disclosure");
const futureWorkspaceMarkup = html.slice(futureWorkspaceStart, futureWorkspaceEnd);
assert.ok(futureWorkspaceMarkup.includes("<summary>"), "the future-work disclosure must have a visible summary");
assert.ok(futureWorkspaceMarkup.includes('id="osint"') && futureWorkspaceMarkup.includes('id="devices"'),
  "OSINT and sensor placeholders must stay inside the collapsed future-work area");
const primaryNavigation = html.slice(html.indexOf('<nav class="side-nav"'), html.indexOf("</nav>", html.indexOf('<nav class="side-nav"')));
assert.ok(primaryNavigation.includes('href="#overview"') && primaryNavigation.includes('href="#sites"') &&
  primaryNavigation.includes('href="#observations"') && primaryNavigation.includes('href="#satellite"') &&
  primaryNavigation.includes('href="#history"'), "primary navigation must retain overview, sites, climate, vegetation and journal");
assert.ok(!primaryNavigation.includes('href="#osint"') && !primaryNavigation.includes('href="#devices"'),
  "unfinished workspaces must not appear in primary navigation");

const i18nModule = readFileSync(new URL("../apps/web/greentech/i18n.mjs", import.meta.url), "utf8");

const fieldNotesMigration = readFileSync(new URL("../../supabase/migrations/20261223190000_add_greentech_field_notes.sql", import.meta.url), "utf8");
const fieldNotesContractTest = readFileSync(new URL("../../supabase/tests/greentech-field-notes-contract.test.mjs", import.meta.url), "utf8");


const ids = ["sites", "observations", "satellite", "osint", "devices", "history"];
const nativeBridge = readFileSync(new URL("../apps/android/shared-shell/src/main/kotlin/com/balabs/cultureops/shared/NativeProductBridge.kt", import.meta.url), "utf8");
assert.match(nativeBridge, /external fun nativeAuthenticateSupabaseSession\(\s*projectUrl: String,\s*publishableKey: String,\s*accessToken: String,\s*\): String\?/, "Android shell exposes the verified Supabase session bridge");
assert.match(nativeBridge, /fun validateSupabaseSession\(/, "Android shell provides a typed validation result to product screens");
const rustBridge = readFileSync(new URL("../crates/cultureops-product-bridge/src/lib.rs", import.meta.url), "utf8");

const androidGreenTechReader = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/GreenTechSiteReader.kt", import.meta.url), "utf8");
const androidGreenTechActivity = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/MainActivity.kt", import.meta.url), "utf8");
const androidStringsFr = readFileSync(new URL("../apps/android/app/greentech/src/main/res/values/strings.xml", import.meta.url), "utf8");
const androidStringsEn = readFileSync(new URL("../apps/android/app/greentech/src/main/res/values-en/strings.xml", import.meta.url), "utf8");
const androidStringsAr = readFileSync(new URL("../apps/android/app/greentech/src/main/res/values-ar/strings.xml", import.meta.url), "utf8");


const androidGreenTechSiteTests = readFileSync(new URL("../apps/android/app/greentech/src/test/kotlin/com/balabs/cultureops/greentech/GreenTechSiteReaderTest.kt", import.meta.url), "utf8");
const androidFieldNoteFilters = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/GreenTechFieldNoteFilters.kt", import.meta.url), "utf8");
const androidFieldNoteFilterTests = readFileSync(new URL("../apps/android/app/greentech/src/test/kotlin/com/balabs/cultureops/greentech/GreenTechFieldNoteFilterTest.kt", import.meta.url), "utf8");
const androidFieldNoteRequest = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/GreenTechFieldNoteRequest.kt", import.meta.url), "utf8");
const androidFieldNoteRequestTests = readFileSync(new URL("../apps/android/app/greentech/src/test/kotlin/com/balabs/cultureops/greentech/GreenTechFieldNoteRequestTest.kt", import.meta.url), "utf8");
const androidTimeline = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/GreenTechEnvironmentalTimeline.kt", import.meta.url), "utf8");
const androidTimelineTests = readFileSync(new URL("../apps/android/app/greentech/src/test/kotlin/com/balabs/cultureops/greentech/GreenTechEnvironmentalTimelineTest.kt", import.meta.url), "utf8");
const androidAssistantImport = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/GreenTechAssistantImport.kt", import.meta.url), "utf8");
const androidAssistantImportTests = readFileSync(new URL("../apps/android/app/greentech/src/test/kotlin/com/balabs/cultureops/greentech/GreenTechAssistantImportTest.kt", import.meta.url), "utf8");

const androidCoordinateEditorTests = readFileSync(new URL("../apps/android/app/greentech/src/test/kotlin/com/balabs/cultureops/greentech/GreenTechCoordinateEditorStateTest.kt", import.meta.url), "utf8");
const androidCoordinateEditorState = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/GreenTechCoordinateEditorState.kt", import.meta.url), "utf8");
const androidGreenTechManifest = readFileSync(new URL("../apps/android/app/greentech/src/main/AndroidManifest.xml", import.meta.url), "utf8");
const androidLocaleConfig = readFileSync(new URL("../apps/android/app/greentech/src/main/res/xml/locales_config.xml", import.meta.url), "utf8");
const stringNames = (xml) => [...xml.matchAll(/<string name="([^"]+)">/g)].map((match) => match[1]).sort();

assert.doesNotMatch(
  androidGreenTechActivity,
  /ndviStatus\s*=\s*"Une session validée est requise pour calculer le NDVI\."/,
  "the NDVI session requirement shown to users must not be hardcoded in French",
);
assert.match(androidGreenTechActivity, /getString\(R\.string\.ndvi_session_required\)/);
assert.match(androidGreenTechActivity, /getString\(R\.string\.site_position_label,/, "site coordinates use the localized label resource");
assert.match(androidGreenTechActivity, /getString\(R\.string\.site_position_label,/, "site coordinate label is localized with its coordinate values");
assert.doesNotMatch(androidGreenTechActivity, /\$\{preview\.source\}\s*·\s*Acquisition\s*\$\{preview\.acquiredAt\}/, "satellite acquisition metadata must not hardcode an English label");
assert.match(androidGreenTechActivity, /getString\(R\.string\.ndvi_acquisition_label, preview\.acquiredAt\)/, "satellite acquisition metadata uses a localized label");
for (const [locale, strings] of [["fr", androidStringsFr], ["en", androidStringsEn], ["ar", androidStringsAr]]) {
  assert.match(strings, /name="site_position_label"/, `site coordinate label is translated in ${locale}`);
  assert.match(strings, /name="ndvi_acquisition_label"/, `satellite acquisition label is translated in ${locale}`);
  assert.match(strings, /name="ndvi_acquisition_label">%1\$s|name="ndvi_acquisition_label">[^<]*%1\$s/, `satellite acquisition label preserves its date placeholder in ${locale}`);
}
for (const [locale, strings] of [["fr", androidStringsFr], ["en", androidStringsEn], ["ar", androidStringsAr]]) {
  assert.match(strings, /name="ndvi_session_required"/, `NDVI session requirement is translated in ${locale}`);
}

assert.match(androidGreenTechReader, /fun create\(/, "Android GreenTech can create an organization-scoped site");
assert.match(androidGreenTechReader, /fun updateCoordinates\(/, "Android GreenTech can update a site's coordinates");
assert.match(androidGreenTechReader, /latitude != null && longitude != null/, "Android coordinate confirmation requires a complete pair");
assert.match(androidGreenTechReader, /coordinate_source", "user_confirmed"/, "Android coordinate writes record explicit user confirmation");
assert.match(androidGreenTechActivity, /renderSitesSection\(container\)/, "Android home and Sites workspace share the site management flow");
assert.match(androidGreenTechActivity, /ProductSection\("Climat"/, "Android exposes climate as a primary workspace");
assert.match(androidGreenTechActivity, /ProductSection\("Végétation"/, "Android exposes vegetation as a primary workspace");
assert.doesNotMatch(androidGreenTechActivity, /ProductSection\("(?:Capteurs|Veille)"/, "unfinished sensor and watch areas are not primary Android workspaces");
assert.match(androidGreenTechActivity, /"Climat"\s*->\s*renderWeatherSection/, "Android climate workspace opens environmental observations");
assert.match(androidGreenTechActivity, /"Végétation"\s*->\s*renderSatelliteSection/, "Android vegetation workspace opens satellite observations");


assert.equal((androidGreenTechActivity.match(/private fun showAssistantJsonImportDialog\(/g) || []).length, 1, "Android exposes exactly one JSON import dialog");
assert.match(androidGreenTechActivity, /assistant_copy_prompt/, "Android lets users copy the general-purpose LLM prompt");
assert.match(androidGreenTechActivity, /GreenTechAssistantImport\.parse\(/, "Android validates pasted JSON before import");
assert.match(androidGreenTechActivity, /assistant_import_confirm/, "Android requires an explicit confirmation before saving imported sites");
assert.match(androidGreenTechActivity, /JSONObject\(draft\.metadata\)/, "Android passes validated context metadata into the site writer");
assert.match(androidGreenTechReader, /metadata: JSONObject = JSONObject\(\)/, "Android site writer accepts imported metadata");
assert.match(androidGreenTechReader, /latitude == null\) == \(longitude == null\)/, "Android site writer rejects partial imported coordinates");
assert.match(androidAssistantImport, /fun parse\(raw: String\)/, "Android has a dedicated external assistant JSON parser");
assert.match(androidAssistantImport, /private const val FR_PROMPT/, "Android assistant prompt supports French");
assert.match(androidAssistantImport, /private const val EN_PROMPT/, "Android assistant prompt supports English");
assert.match(androidAssistantImport, /private const val AR_PROMPT/, "Android assistant prompt supports Arabic");
assert.match(androidAssistantImportTests, /parsesSiteAndPreservesKnownContext/, "Android parser verifies site and context parsing");
assert.match(androidAssistantImportTests, /rejectsOneSidedCoordinatesAndDuplicateCodes/, "Android parser rejects incomplete coordinates and duplicate codes");
assert.match(androidGreenTechSiteTests, /createsAssistantImportedSiteWithConfirmedCoordinatesAndMetadata/, "Android writer verifies imported coordinate and metadata persistence");

assert.match(androidGreenTechActivity, /siteReader\.create\(/, "Android site form persists new sites");
assert.match(androidGreenTechActivity, /siteReader\.updateCoordinates\(/, "Android site form persists confirmed coordinates");
assert.match(androidGreenTechActivity, /coordinateEditorState\.isExpanded\(site\.id\)/, "coordinate fields are collapsed until the user requests them");
assert.match(androidGreenTechActivity, /coordinateEditorState\.toggle\(site\.id\)/, "site coordinate editor can be expanded and collapsed");
assert.match(androidGreenTechActivity, /if \(coordinateEditorState\.isExpanded\(site\.id\)\)/, "coordinate inputs are rendered only in the expanded editor");
assert.match(androidGreenTechActivity, /getString\(R\.string\.save_farm\)/, "Android site creation uses a localized action");
assert.match(androidGreenTechActivity, /getString\(R\.string\.confirm_position\)/, "Android coordinate entry uses a localized confirmation action");
assert.match(androidGreenTechSiteTests, /createsSiteWithoutCoordinatesAndReturnsSavedSite/, "Android site creation without coordinates has a unit test");
assert.match(androidGreenTechSiteTests, /confirmsCoordinatesOnlyAsAPairAndScopesUpdateToOrganizationAndSite/, "Android coordinate confirmation and organization scoping have a unit test");
assert.match(androidCoordinateEditorState, /fun toggle\(siteId: String\)/, "coordinate editor state toggles independently by site");
assert.match(androidCoordinateEditorTests, /coordinateEditorStartsCollapsedAndTogglesIndependentlyPerSite/, "coordinate editor collapse and independent state have a unit test");
assert.match(androidCoordinateEditorTests, /closingOneEditorDoesNotCloseAnother/, "closing one coordinate editor preserves other open editors");
assert.deepEqual(stringNames(androidStringsEn), stringNames(androidStringsFr), "English Android resources contain every French string key");
assert.deepEqual(stringNames(androidStringsAr), stringNames(androidStringsFr), "Arabic Android resources contain every French string key");
assert.match(androidGreenTechManifest, /android:supportsRtl="true"/, "Android GreenTech opts into native RTL layout support");
assert.match(androidGreenTechManifest, /android:localeConfig="@xml\/locales_config"/, "Android exposes per-app language settings");
assert.match(androidLocaleConfig, /android:name="fr"/, "French is declared as an Android app language");
assert.match(androidLocaleConfig, /android:name="en"/, "English is declared as an Android app language");
assert.match(androidLocaleConfig, /android:name="ar"/, "Arabic is declared as an Android app language");
assert.match(androidGreenTechActivity, /getString\(R\.string\.site_name\)/, "Android farm form reads localized labels from resources");

assert.match(androidGreenTechActivity, /GreenTechAssistantImport\.prompt\(language\)/, "Android copies a language-matched external assistant prompt");
assert.match(androidGreenTechActivity, /GreenTechAssistantImport\.parse\(jsonInput\.text\.toString\(\)\)/, "Android validates pasted assistant JSON before review");
assert.match(androidGreenTechActivity, /siteReader\.create\([\s\S]*?JSONObject\(draft\.metadata\)/, "Android persists imported metadata through the existing site writer");
assert.match(androidAssistantImport, /cultureops\.greentech\.assistant-import/, "Android uses the shared versioned assistant import schema");
assert.match(androidAssistantImport, /import org\.json\.JSONArray/, "Android assistant parser imports the JSON array type used by version-two field notes");
assert.match(androidAssistantImport, /hasLatitude == hasLongitude/, "Android rejects incomplete coordinate pairs");
assert.match(androidAssistantImportTests, /parsesSiteAndPreservesKnownContext/, "Android assistant JSON parser has a context-preservation test");
assert.match(androidAssistantImportTests, /rejectsInvalidCoordinatesAndUnknownTypes/, "Android assistant JSON parser rejects invalid coordinates and types");


const androidResourceKeys = new Set(stringNames(androidStringsFr));

const androidActivityStringRefs = [...androidGreenTechActivity.matchAll(/(?<!android\.)R\.string\.([A-Za-z0-9_]+)/g)].map((match) => match[1]);
assert.deepEqual(
  [...new Set(androidActivityStringRefs.filter((key) => !androidResourceKeys.has(key)))],
  [],
  "every Android GreenTech activity string reference exists in all three locale catalogues",
);
assert.equal(androidResourceKeys.size, stringNames(androidStringsFr).length, "Android locale catalogues contain no duplicate string keys");

for (const [, key] of androidGreenTechActivity.matchAll(/(?<!android\.)R\.string\.([a-zA-Z0-9_]+)/g)) {
  assert.ok(androidResourceKeys.has(key), `Android GreenTech references an existing localized resource: ${key}`);
}
for (const key of ["weather_heading", "timeline_intro", "timeline_load", "timeline_title", "weather_summary", "satellite_heading", "satellite_search_90", "satellite_scene_summary", "ndvi_context", "session_offline"]) {
  assert.match(androidGreenTechActivity, new RegExp(`getString\\(R\.string\.${key}`), `Android GreenTech localizes the ${key} workflow text`);
}
assert.match(androidGreenTechActivity, /sectionTitle\(section\.title\)/, "Android workspace navigation labels are localized at render time");
assert.match(androidGreenTechActivity, /sectionDescription\(section\.title\)/, "Android workspace descriptions are localized at render time");



assert.match(rustBridge, /Java_com_balabs_cultureops_shared_NativeProductBridge_nativeAuthenticateSupabaseSession/, "Android JNI export matches the Kotlin session bridge");
assert.doesNotMatch(html, /batch-tracker|legacy-bridge|espace historique/i, "new GreenTech UI must not depend on or link to the legacy application");
assert.match(html, /application autonome/i, "GreenTech is presented as an independent application");
assert.doesNotMatch(html, /href="\.\.\/\.\.\/\.\.\/\.\.\/batch-tracker/, "no relative route may escape into Batch Tracker");
const pageIds = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((match) => match[1]));
for (const [, target] of html.matchAll(/\bhref="#([^"]+)"/g)) {
  assert.ok(pageIds.has(target), `internal navigation target exists: ${target}`);
}
for (const id of ids) {
  assert.equal((html.match(new RegExp('id="' + id + '"', 'g')) || []).length, 1, `unique target: ${id}`);
  assert.match(html, new RegExp('<section id="' + id + '"[^>]*>[\\s\\S]*?role="status"[\\s\\S]*?</section>'), `workspace status: ${id}`);
  if (id !== "osint" && id !== "devices") {
    assert.ok(html.includes(`href="#${id}"`), `primary workspace navigation target: ${id}`);
  }
}
assert.match(dataAdapter, /\.eq\("data_family", "weather"\)/, "NASA POWER history explicitly excludes satellite-family records");
// Visible section indices stay aligned with the five primary navigation destinations.
for (const [id, index] of [["sites", "02"], ["observations", "03"], ["satellite", "04"], ["history", "05"]]) {
  const section = html.slice(html.indexOf(`<section id="${id}" `), html.indexOf("</section>", html.indexOf(`<section id="${id}" `)));
  assert.match(section, new RegExp(`section-kicker\\">\\s*${index}\\s*/`), `visible section index matches primary navigation: ${id}`);
}
console.log("GreenTech workspace anchors and explicit data states verified.");

assert.match(html, /class="app-frame"/, "GreenTech uses the new instrument-console application frame");
assert.match(html, /aria-label="Navigation GreenTech"/, "GreenTech navigation is explicitly labelled");
assert.match(authApp, /function syncNavigationCurrent\([\s\S]*?setAttribute\("aria-current", "page"\)/, "the current navigation destination is exposed semantically");
assert.match(authApp, /for \(const id of panels\)[\s\S]*?panel\.hidden = currentHash !== `#\$\{id\}`/, "only the selected primary workspace is visible at a time");
assert.match(greenTechCss, /\.workspace-panel\[hidden\]\s*\{\s*display:\s*none !important/, "hidden workspaces do not retain vertical layout space");
assert.match(authApp, /addEventListener\("hashchange", syncNavigationCurrent\)/, "navigation current state follows in-page hash changes");
assert.match(html, /class="skip-link"[^>]*href="#main-content"[^>]*data-i18n="a11y.skipToContent"/, "keyboard users can skip directly to the main content");
assert.match(shellCss, /\.skip-link:focus-visible[\s\S]*?outline:/, "the skip link becomes clearly visible on keyboard focus");
assert.match(shellCss, /\.nav-link:focus-visible[\s\S]*?outline:/, "primary navigation has a visible keyboard focus indicator");
assert.doesNotMatch(shellCss, /\.side-nav > \.nav-link:nth-child\(n \+ 5\)\s*\{\s*display:\s*none/, "all five primary workspaces remain reachable in desktop and mobile navigation");
assert.match(shellCss, /grid-template-columns:\s*repeat\(5,\s*minmax\(0,\s*1fr\)\)/, "mobile navigation allocates a destination for all five workspaces");
assert.match(shellCss, /\.workspace-panel\s+(?:input|select|textarea|button):focus-visible[\s\S]*?outline:/, "workspace form controls expose a visible keyboard focus indicator");
assert.match(shellCss, /\.auth-field input:focus-visible[\s\S]*?outline:/, "authentication fields expose a visible keyboard focus indicator");
assert.match(html, /class="status-banner"/, "the interface clearly states that live data is not connected");
assert.match(html, /class="metric-value">—/, "unavailable live metrics are not fabricated as zero values");
assert.match(html, /id="sites-list" class="site-list"/, "the site register exposes its live list container");
assert.match(html, /id="satellite-scenes"/, "satellite workspace exposes a live scene catalogue");
assert.match(html, /id="ndvi-output"/, "satellite workspace exposes a dedicated NDVI preview surface");
assert.match(html, /data-ui-version="greentech-console-1"/, "the GreenTech console interface version is explicit");
assert.match(html, /id="auth-form"/, "GreenTech exposes a dedicated sign-in form");
assert.match(html, /id="auth-message"[^>]*role="status"/, "authentication feedback is announced accessibly");
assert.match(html, /id="auth-message"[^>]*tabindex="-1"/, "authentication feedback can receive keyboard focus");
assert.match(authApp, /nodes\.message\.setAttribute\("role", "alert"\)[\s\S]*?nodes\.message\.focus\(\)/, "authentication errors are announced assertively and receive focus");
assert.match(authApp, /nodes\.message\.setAttribute\("role", "status"\)[\s\S]*?nodes\.message\.setAttribute\("aria-live", "polite"\)/, "non-error authentication states use polite status announcements");
assert.match(html, /id="assistant-preview"[^>]*role="status"[^>]*aria-live="polite"/, "assistant import validation feedback is announced to assistive technology");
assert.match(authApp, /nodes\.assistantPreview\.focus\(\)/, "assistant validation moves keyboard focus to its result summary");
assert.match(authApp, /nodes\.siteStatus\.setAttribute\("role", "alert"\)[\s\S]*?nodes\.siteStatus\.focus\(\)/, "site save errors are announced assertively and receive focus");
assert.match(authApp, /nodes\.fieldNoteStatus\.setAttribute\("role", "alert"\)[\s\S]*?nodes\.fieldNoteStatus\.focus\(\)/, "field note save errors are announced assertively and receive focus");
assert.match(authApp, /feedback\.setAttribute\("tabindex", "-1"\)/, "coordinate editor feedback can receive keyboard focus");
assert.match(authApp, /feedback\.setAttribute\("role", "alert"\)[\s\S]*?feedback\.focus\(\)/, "coordinate save errors are announced assertively and receive focus");
assert.match(authApp, /nodes\.satelliteStatus\.setAttribute\("role", "alert"\)[\s\S]*?nodes\.satelliteStatus\.focus\(\)/, "satellite search errors are announced assertively and receive focus");
assert.match(authApp, /nodes\.ndviStatus\.setAttribute\("role", "alert"\)[\s\S]*?nodes\.ndviStatus\.focus\(\)/, "NDVI preview errors are announced assertively and receive focus");
assert.match(html, /id="weather-status"[^>]*tabindex="-1"/, "weather status can receive keyboard focus");
assert.match(authApp, /nodes\.weatherStatus\.setAttribute\("role", "alert"\)[\s\S]*?nodes\.weatherStatus\.focus\(\)/, "weather retrieval errors are announced assertively and receive focus");
assert.match(authApp, /catch \{[\s\S]*?if \(request !== weatherRequest \|\| siteId !== selectedSiteId\) return;/, "stale weather failures are ignored after the active site changes");
assert.match(authApp, /if \(locationId === selectedSiteId && weatherResult\.status === "fulfilled"\) \{[\s\S]*?nodes\.weatherStatus\.setAttribute\("role", "status"\)[\s\S]*?nodes\.weatherStatus\.setAttribute\("aria-live", "polite"\)/, "timeline refresh restores the weather status announcement level");
assert.match(html, /id="timeline-status"[^>]*tabindex="-1"/, "environmental timeline status can receive keyboard focus");
assert.match(authApp, /nodes\.timelineStatus\.setAttribute\("role", "alert"\)[\s\S]*?nodes\.timelineStatus\.focus\(\)/, "timeline source failures are announced assertively and receive focus");
assert.match(authApp, /nodes\.satelliteStatus\.setAttribute\("role", "status"\)[\s\S]*?nodes\.satelliteStatus\.setAttribute\("aria-live", "polite"\)/, "a new satellite search restores polite progress announcements");
assert.match(authApp, /nodes\.ndviStatus\.setAttribute\("role", "status"\)[\s\S]*?nodes\.ndviStatus\.setAttribute\("aria-live", "polite"\)/, "a new NDVI preview restores polite progress announcements");
assert.match(authApp, /feedback\.setAttribute\("role", "status"\)[\s\S]*?feedback\.setAttribute\("aria-live", "polite"\)/, "coordinate editor progress remains a polite status");
assert.match(html, /id="site-form"/, "authenticated users can register a site");
assert.match(html, /id="weather-results"/, "the workspace exposes a live weather result surface");
assert.match(html, /<section id="history"[\s\S]*?id="field-journal"/, "the environmental history section contains the site-scoped field journal");
assert.doesNotMatch(html.slice(html.indexOf('<section id="observations"'), html.indexOf('<section id="satellite"')), /id="field-journal"/, "the field journal is not duplicated in the weather workspace");
assert.match(authApp, /fieldNotes\.originExternal/, "field journal identifies imported notes separately from manual declarations");
assert.match(authApp, /fieldNotes\.originManual/, "field journal identifies manually declared observations");
assert.match(authApp, /document\.createElement\("time"\)/, "field journal dates use semantic time elements");
assert.match(authApp, /field-note-origin--manual|field-note-origin--external/, "field journal visually distinguishes manual and external assistant provenance");
assert.match(greenTechCss, /\.field-note-origin--manual[\s\S]*?\.field-note-origin--external/, "field journal styles provenance states separately");
assert.match(authApp, /createGreenTechData\(client/, "the authenticated UI composes the Supabase data adapter");
assert.match(dataAdapter, /from\("locations"\)/, "site register reads the canonical locations table");
assert.match(dataAdapter, /from\("environmental_observations"\)/, "weather reads persisted environmental observations");
assert.match(dataAdapter, /functions\.invoke\("nasa-power-agroclimate"/, "weather refresh uses the existing secured Edge Function");
assert.match(dataAdapter, /functions\.invoke\("copernicus-sentinel-catalogue"/, "scene discovery uses the existing Copernicus catalogue Edge Function");
assert.match(dataAdapter, /earth-search-sentinel2-ndvi-preview/, "NDVI processing uses the existing bounded raster Edge Function");
assert.match(authApp, /searchSatellite\(/, "GreenTech UI exposes an explicit Sentinel-2 catalogue search");
assert.match(authApp, /previewNdvi\(/, "GreenTech UI exposes an explicit NDVI preview action");
assert.match(dataAdapter, /eq\("organization_id", organizationId\)/, "site reads are scoped to the active organization");
assert.match(dataAdapter, /coordinate_source: hasLatitude \? "user_confirmed"/, "site coordinates require explicit user entry");
assert.match(dataAdapter, /async function updateSiteCoordinates/, "existing sites can receive explicitly confirmed coordinates");
assert.match(authApp, /updateSiteCoordinates\(/, "GreenTech UI wires coordinate confirmation to Supabase");
assert.match(authApp, /coordinate-form/, "site cards expose a coordinate confirmation form");
assert.match(html, /Content-Security-Policy/, "the web entrypoint declares a restrictive content policy");
assert.match(authApp, /persistSession:\s*false/, "web session tokens are not persisted in browser storage");
assert.match(authModule, /signInWithPassword/, "the sign-in boundary uses the Supabase Auth client");
assert.doesNotMatch(authModule, /localStorage|sessionStorage/, "the auth boundary does not persist session tokens in browser storage");
assert.doesNotMatch(authApp, /service_role|sb_secret_|localStorage|sessionStorage/, "the web auth client embeds no server secret and persists no session token");
const syntax = spawnSync(process.execPath, ["--check", fileURLToPath(new URL("../apps/web/greentech/app.mjs", import.meta.url))], { encoding: "utf8" });
assert.equal(syntax.status, 0, syntax.stderr || "GreenTech app module must parse");
assert.match(shellCss, /prefers-reduced-motion/, "the shared shell respects reduced motion");
assert.match(shellCss, /grid-template-columns:\s*repeat\(5,\s*minmax\(0,\s*1fr\)\)/, "GreenTech mobile navigation has a dedicated five-destination layout");
assert.match(shellCss, /padding-block-end:\s*calc\(88px\s*\+\s*env\(safe-area-inset-bottom\)\)/, "mobile content clears the fixed navigation and device safe area");
assert.match(shellCss, /scroll-padding-block-end:\s*calc\(88px\s*\+\s*env\(safe-area-inset-bottom\)\)/, "anchor navigation accounts for the fixed bottom bar and device safe area");
assert.match(html, /data-i18n="nav\.overview"/, "the first primary destination is localized");
assert.match(html, /data-i18n="nav\.sites"/, "the farms destination is localized");
assert.match(html, /data-i18n="nav\.weather"/, "the climate destination is localized");
assert.match(html, /data-i18n="nav\.satellite"/, "the vegetation destination is localized");
assert.doesNotMatch(shellCss, /\.side-nav > \.nav-link:nth-child\(n \+ 5\)\s*\{\s*display:\s*none/, "the fifth primary destination is not hidden");
console.log("GreenTech console structure and truthful disconnected-data states verified.");

await import("./check-greentech-i18n.mjs");
await import("./check-greentech-auth.mjs");
await import("./check-greentech-data.mjs");
await import("./check-greentech-assistant-import.mjs");
await import("../../supabase/tests/greentech-field-notes-contract.test.mjs");
for (const modulePath of ["../apps/web/greentech/app.mjs", "../apps/web/greentech/auth.mjs", "../apps/web/greentech/data.mjs", "../apps/web/greentech/i18n.mjs", "../apps/web/greentech/assistant-import.mjs"]) {
  const checked = spawnSync(process.execPath, ["--check", fileURLToPath(new URL(modulePath, import.meta.url))], { encoding: "utf8" });
  assert.equal(checked.status, 0, checked.stderr || `${modulePath} must parse`);
}


assert.match(html, /id="assistant-copy-prompt"/, "GreenTech lets users copy an external LLM prompt");
assert.match(html, /id="assistant-json"/, "GreenTech provides a paste area for assistant JSON");
assert.match(html, /id="assistant-validate"/, "assistant JSON is validated before import");
assert.match(html, /id="assistant-import"/, "assistant data requires an explicit import confirmation");
assert.match(assistantImport, /cultureops\.greentech\.assistant-import/, "assistant import uses a versioned schema identifier");
assert.match(assistantImport, /Never invent data|N’invente jamais|لا تختلق/, "the external LLM prompt forbids invented facts in all supported languages");
assert.match(assistantImport, /latitude and longitude must either both be present|La latitude et la longitude doivent être toutes deux présentes|يجب تقديم الإحداثيين/, "the prompt defines paired coordinate handling");
assert.match(authApp, /parseGreenTechAssistantImport/, "the application validates the external assistant response");
assert.match(authApp, /data\.createSite\(activeOrganizationId, site\)/, "validated assistant site data uses the existing organization-scoped site writer");
assert.match(dataAdapter, /metadataInput\[key\]/, "validated assistant context is preserved in site metadata");

assert.match(html, /id="field-note-form"/, "GreenTech exposes a user field journal form");
assert.match(html, /id="field-note-list"/, "GreenTech displays saved field notes");
assert.match(html, /id="field-note-filter-category"/, "field journal can be filtered by observation category");
assert.match(html, /id="field-note-filter-origin"/, "field journal can be filtered by entry origin");
assert.match(authApp, /currentFieldNotes\.filter\(/, "field journal filters the loaded site notes without losing the source records");
assert.match(authApp, /const request = \+\+fieldNoteRequest/, "field journal ignores stale responses when users switch between sites");
assert.match(authApp, /request !== fieldNoteRequest/, "only the latest selected-site journal request may render");
assert.match(authApp, /fieldNoteFilterCategory\.addEventListener\("change"/, "category filter updates the visible journal");
assert.match(authApp, /fieldNoteFilterOrigin\.addEventListener\("change"/, "origin filter updates the visible journal");
assert.match(i18nModule, /"fieldNotes\.filterExternal"/, "field journal filter labels are localized");

assert.match(assistantImport, /"version": 2/, "external assistant prompt uses the extended JSON contract");
assert.match(assistantImport, /field_notes/, "external assistant contract includes field notes");
assert.match(assistantImport, /version === 2 && !Array\.isArray\(rawNotes\)/, "web rejects version-two payloads that omit the field_notes array");
assert.match(androidAssistantImport, /root\.optJSONArray\("field_notes"\)[\s\S]*?throw IllegalArgumentException/, "Android rejects version-two payloads that omit the field_notes array");
assert.match(authApp, /data\.createFieldNote\(/, "assistant field notes are persisted through the GreenTech data adapter");
assert.match(authApp, /data\.loadFieldNotes\(/, "the field journal reads organization-scoped saved notes");
assert.match(html, /fieldNotes\.intro/, "the web field journal explains that notes are reported observations");
assert.match(html, /field-note-form/, "the web field journal accepts direct user entries");
assert.match(dataAdapter, /from\("greentech_field_notes"\)/, "field journal uses its dedicated persistence table");
assert.match(dataAdapter, /external_llm_user_confirmed/, "external assistant notes retain their confirmed provenance");
assert.doesNotMatch(dataAdapter, /auth\.getUser/, "field note authorship is assigned by the database without an extra client identity request");
assert.match(fieldNotesMigration, /ENABLE ROW LEVEL SECURITY/, "field journal storage is protected by RLS");
assert.match(fieldNotesMigration, /private\.is_org_member\(organization_id\)/, "field journal access is scoped to organization membership");
assert.match(fieldNotesMigration, /input_method IN \('manual', 'external_llm'\)/, "field journal preserves input provenance");
assert.match(fieldNotesMigration, /recorded_by uuid DEFAULT auth\.uid\(\)/, "native field notes are attributed to the authenticated user by the database");
assert.match(fieldNotesContractTest, /GreenTech field-note schema/, "field journal schema and import behavior have a dedicated contract test");

assert.match(androidGreenTechActivity, /showCreateFieldNoteDialog/, "Android users can create field notes without an external assistant");
assert.match(androidGreenTechActivity, /inputMethod = "manual"/, "native field note creation is explicitly attributed to direct user entry");
assert.match(androidGreenTechActivity, /R\.string\.field_notes_add/, "Android field journal exposes a translated add-note action");
assert.match(androidGreenTechActivity, /R\.string\.field_notes_description_hint/, "Android field note entry uses a plain-language description prompt");
assert.match(androidGreenTechActivity, /R\.string\.field_notes_intro/, "Android explains that field notes are reports rather than diagnoses");
assert.match(androidGreenTechActivity, /R\.string\.field_notes_intro[\s\S]*?R\.string\.field_notes_button/, "Android explains the field journal before the per-site journal action");
assert.match(androidGreenTechActivity, /R\.string\.field_notes_date_hint/, "Android supports an optional observation date");

assert.match(androidGreenTechActivity, /DatePickerDialog/, "Android observation dates use a native date picker");
assert.match(androidGreenTechActivity, /filterGreenTechFieldNotes\(/, "Android field journal applies category and origin filters");
const androidJournalDialog = androidGreenTechActivity.slice(androidGreenTechActivity.indexOf("private fun showFieldNotesDialog"), androidGreenTechActivity.indexOf("private fun showCreateFieldNoteDialog"));
assert.match(androidJournalDialog, /ScrollView\(this\)/, "Android journal remains scrollable when many observations are displayed");
assert.match(androidJournalDialog, /LinearLayout\(this\)/, "Android journal renders observations as separate native entries");
assert.match(androidFieldNoteFilters, /category == "all" \|\| note\.category == category/, "Android field-note category filter has an explicit all state");
assert.match(androidFieldNoteFilters, /origin == "all" \|\| note\.inputMethod == origin/, "Android field-note origin filter preserves provenance distinctions");
assert.match(androidFieldNoteFilterTests, /categoryAndOriginFiltersCanBeCombined/, "Android verifies combined journal filters");
assert.match(androidFieldNoteFilterTests, /externalAssistantFilterDoesNotMislabelManualNotes/, "Android verifies assistant-origin filtering");
assert.match(androidFieldNoteRequest, /fun shouldApplyGreenTechFieldNotesResult\(/, "Android centralizes stale field journal response checks");
assert.match(androidFieldNoteRequestTests, /olderRequestCannotReplaceNewerJournalSelection/, "Android tests superseded journal requests");
assert.match(androidFieldNoteRequestTests, /responseFromPreviousOrganizationIsIgnored/, "Android tests journal responses from previous organizations");
assert.match(androidFieldNoteRequestTests, /responseForRemovedSiteIsIgnored/, "Android tests journal responses for removed sites");
assert.match(androidGreenTechActivity, /private var fieldNotesRequestVersion = 0/, "Android versions field journal requests");
assert.match(androidGreenTechActivity, /shouldApplyGreenTechFieldNotesResult\([\s\S]*?sites\.map \{ it\.id \}[\s\S]*?\)\) return@executeAuthenticated/, "Android ignores stale field journal results after site or organization context changes");
assert.match(androidGreenTechActivity, /setPositiveButton\(getString\(R\.string\.common_retry\)\)[\s\S]*?showFieldNotesDialog\(site, organizationId\)/, "Android exposes a localized retry action when field journal loading fails");
assert.match(androidStringsFr, /name="field_notes_filtered_empty"/, "Android localizes the empty filtered-journal state");
assert.match(androidGreenTechActivity, /observedDate,\s*inputMethod = "manual"/, "Android manual observations persist the selected date");
assert.match(androidGreenTechSiteTests, /rejectsImpossibleFieldNoteDateBeforeNetwork/, "Android rejects impossible observation dates before network writes");




assert.match(html, /class="metrics-section"[\s\S]*?class="section-kicker">SYNTHÈSE \/ ÉTAT DU PÉRIMÈTRE/, "dashboard summary is visually distinct from numbered primary workspaces");
assert.doesNotMatch(html, /class="panel site-panel"|class="panel signal-panel"/, "overview does not duplicate the site register or environmental signal workspaces");

assert.match(html, /class="plain-guide"/, "the default workspace explains the first steps in plain language");
assert.match(html, /1\. Ajouter une exploitation/, "the beginner flow starts by adding an agricultural site");
assert.match(html, /2\. Consulter la météo/, "the beginner flow explains the weather step without API terminology");
assert.match(html, /3\. Observer la végétation/, "the beginner flow explains satellite imagery in everyday language");
assert.match(html, /aria-label="Explications techniques"/, "technical details are explicitly separated from the beginner workflow");

assert.match(html, /id="language-select"/, "GreenTech exposes a user-facing language selector");
assert.match(html, /<option value="tzm" disabled>[^<]*Tamazight[^<]*Latin[^<]*<\/option>/i, "GreenTech acknowledges Tamazight in Latin script without exposing an incomplete translation");
assert.doesNotMatch(i18nModule, /"tzm"/, "Tamazight is not selectable as a supported locale before its catalogue is complete");
assert.match(html, /data-i18n="nav.sites"/, "navigation labels are translation-keyed");
assert.match(html, /data-i18n="guide.title"/, "beginner onboarding is translation-keyed");
assert.match(authApp, /createGreenTechI18n\(\)/, "the application initializes the multilingual interface");
assert.match(authApp, /new Option\(i18n\.t\("satellite\.chooseSite"\), ""\)/, "satellite site placeholder is localized at render time");
assert.doesNotMatch(authApp, /new Option\("Choisir un site géoréférencé"/, "satellite site placeholder contains no hardcoded French text");
assert.match(authApp, /new Option\(i18n\.t\("satellite\.noSites"\), ""\)/, "empty satellite site state is localized at render time");
assert.doesNotMatch(authApp, /new Option\("Aucun site disponible"/, "empty satellite site state contains no hardcoded French text");
assert.doesNotMatch(authApp, /error instanceof TypeError\s*\?\s*error\.message/, "validation errors are not displayed in their source language");
assert.doesNotMatch(authApp, /\?\s*error\.message\s*:/, "raw technical errors are not displayed in the interface");
for (const [locale, source] of [["French", i18nModule], ["English", i18nModule], ["Arabic", i18nModule]]) {
  assert.match(source, /"satellite\.chooseSite"/, `${locale} web catalogue includes the satellite site placeholder`);
}
assert.match(i18nModule, /"fr"/, "French is a supported locale");
assert.match(i18nModule, /"en"/, "English is a supported locale");
assert.match(i18nModule, /"ar"/, "Arabic is a supported locale");
assert.match(i18nModule, /documentRef\.documentElement\.dir\s*=\s*locale\s*===\s*"ar"\s*\?\s*"rtl"\s*:\s*"ltr"/, "Arabic switches the document to right-to-left layout");
assert.match(i18nModule, /storage\?\.setItem/, "the chosen language preference is persisted");
assert.match(authApp, /from "\.\/i18n\.mjs"/, "the application imports the locale runtime");

// Environmental provenance must be understandable before users interpret the data.
assert.match(html, /data-i18n="weather\.provenance"/, "weather workspace explicitly explains the limits of gridded estimates");
assert.match(i18nModule, /"weather\.provenance"/, "weather provenance explanation is localized");
assert.match(androidGreenTechActivity, /R\.string\.weather_provenance_hint/, "Android explains the distinction between provider estimates and local measurements");
assert.match(androidStringsFr, /name="weather_provenance_hint"/, "French Android weather provenance is available");
assert.match(androidStringsEn, /name="weather_provenance_hint"/, "English Android weather provenance is available");
assert.match(androidStringsAr, /name="weather_provenance_hint"/, "Arabic Android weather provenance is available");

// The shared chronology preserves the distinct provenance of user reports and gridded estimates.
const environmentalTimeline = readFileSync(new URL("../apps/web/greentech/environmental-timeline.mjs", import.meta.url), "utf8");
const environmentalTimelineTests = readFileSync(new URL("./check-greentech-timeline.mjs", import.meta.url), "utf8");
assert.match(html, /id="timeline-site"/, "the environmental timeline has an explicit site scope");
assert.match(html, /id="timeline-list"/, "the environmental timeline has its own rendered list");
assert.match(authApp, /buildGreenTechEnvironmentalTimeline/, "the GreenTech workspace uses the shared timeline projection");
assert.match(authApp, /Promise\.allSettled\(\[noteTask, weatherTask\]\)/, "timeline sources can fail independently without hiding successful results");
assert.match(environmentalTimeline, /kind: "user_report"/, "field notes retain their user-reported provenance");
assert.match(environmentalTimeline, /kind: "gridded_estimate"/, "NASA POWER values retain their gridded-estimate provenance");
assert.match(environmentalTimeline, /observed \|\| recorded/, "undated field notes use recording time only as a clearly distinct fallback");
assert.match(environmentalTimeline, /if \(!observed\) continue/, "provider observations without an observation timestamp are not assigned invented dates");
assert.match(environmentalTimelineTests, /external_llm/, "timeline tests cover external-assistant provenance");
assert.match(environmentalTimelineTests, /gridded_estimate/, "timeline tests cover external weather provenance");
assert.match(androidGreenTechActivity, /buildGreenTechEnvironmentalTimeline\([\s\S]*?satelliteScenes\.takeIf/, "Android environment screen renders a combined timeline with current-site satellite search results");
assert.match(androidGreenTechActivity, /runCatching \{ siteReader\.listFieldNotes/, "Android loads field notes independently from weather estimates");
assert.match(androidGreenTechActivity, /timeline_partial/, "Android reports partial source failures without discarding the available source");
assert.match(androidTimeline, /USER_REPORT_MANUAL/, "Android timeline retains manual user-report provenance");
assert.match(androidTimeline, /USER_REPORT_EXTERNAL_ASSISTANT/, "Android timeline retains confirmed external-assistant provenance");
assert.match(androidTimeline, /GRIDDED_ESTIMATE/, "Android timeline retains gridded-estimate provenance");
assert.match(androidTimeline, /note\.createdAt/, "Android timeline uses recording time only as an explicit fallback");
assert.match(androidTimelineTests, /mergesFieldReportsAndGridEstimatesNewestFirstWithoutLosingProvenance/, "Android tests mixed-source chronological ordering");
assert.match(androidTimelineTests, /fieldNoteWithoutObservationDateUsesCreatedAtAndMarksDateBasis/, "Android tests recording-date fallback");
assert.match(androidTimelineTests, /invalidOrMissingProviderTimestampsAreExcludedAndWeatherNotesRemainHumanReports/, "Android tests invalid timestamps and human weather reports");
for (const [locale, source] of [["French", androidStringsFr], ["English", androidStringsEn], ["Arabic", androidStringsAr]]) {
  assert.match(source, /name="timeline_title"/, `${locale} Android timeline title is localized`);
  assert.match(source, /name="timeline_weather_source"/, `${locale} Android weather provenance is localized`);
}
assert.match(androidTimeline, /SATELLITE_CATALOGUE_RESULT/, "Android timeline keeps Sentinel-2 catalogue results distinct from measurements and reports");
assert.match(androidTimeline, /catalogue_result_not_persisted/, "Android marks satellite catalogue entries as temporary, not persisted records");
assert.match(androidTimelineTests, /satelliteCatalogueResultsKeepAcquisitionMetadataAndRemainExplicitlyEphemeral/, "Android tests Sentinel-2 catalogue metadata and ephemeral status");
assert.match(androidTimelineTests, /satelliteDateOnlyAcquisitionIsPlacedAtUtcStartOfDayWithoutInventingTime/, "Android tests date-only acquisitions without inventing a time");
assert.match(androidTimelineTests, /malformedSatelliteTimestampIsNotDowngradedToDateOnly/, "Android rejects malformed timestamps instead of treating their date prefix as an acquisition date");
assert.match(androidGreenTechActivity, /timeline_satellite_not_persisted/, "Android tells users catalogue scenes are temporary search results");
assert.match(androidGreenTechActivity, /private var timelineRequestVersion = 0/, "Android versions environmental timeline requests");
assert.match(androidGreenTechActivity, /private var satelliteRequestVersion = 0/, "Android versions satellite catalogue requests");
const androidSessionHandlerForRequests = androidGreenTechActivity.slice(androidGreenTechActivity.indexOf("private fun handleSessionResult"), androidGreenTechActivity.indexOf("private fun showFieldNotesDialog"));
assert.match(androidSessionHandlerForRequests, /timelineRequestVersion\+\+/, "Android invalidates pending timeline responses when the session scope changes");
assert.match(androidSessionHandlerForRequests, /satelliteRequestVersion\+\+/, "Android invalidates pending satellite responses when the session scope changes");
const androidSatelliteSectionForRequests = androidGreenTechActivity.slice(androidGreenTechActivity.indexOf("private fun renderSatelliteSection"), androidGreenTechActivity.indexOf("private fun renderWeatherSection"));
assert.match(androidSatelliteSectionForRequests, /val requestVersion = \+\+satelliteRequestVersion[\s\S]*?if \(requestVersion != satelliteRequestVersion\) return@executeAuthenticated/, "Android ignores satellite responses superseded by a newer site search");
const androidWeatherSectionForRequests = androidGreenTechActivity.slice(androidGreenTechActivity.indexOf("private fun renderWeatherSection"), androidGreenTechActivity.indexOf("private fun sectionTitle"));
assert.match(androidWeatherSectionForRequests, /val requestVersion = \+\+timelineRequestVersion[\s\S]*?if \(requestVersion != timelineRequestVersion\) return@executeAuthenticated/, "Android ignores timeline responses superseded by a newer site selection");

assert.match(androidGreenTechActivity, /timeline_acquisition_date_only/, "Android never displays a fabricated midnight time for date-only satellite acquisitions");
const androidSessionHandler = androidGreenTechActivity.slice(androidGreenTechActivity.indexOf("private fun handleSessionResult"), androidGreenTechActivity.indexOf("private fun showFieldNotesDialog"));
assert.match(androidSessionHandler, /environmentalTimeline = emptyList\(\)/, "Android clears organization-scoped timeline entries when the session scope changes");
assert.match(androidTimeline, /browser\.dataspace\.copernicus\.eu/, "Android retains only the allowlisted Copernicus scene URL");
assert.match(androidTimeline, /isTrustedCopernicusBrowserUrl/, "Android centralizes exact-origin Copernicus URL validation");
assert.match(androidGreenTechActivity, /isTrustedCopernicusBrowserUrl\(scene\.browserUrl\)/, "Android scene-opening action uses the trusted URL validator");
assert.match(androidGreenTechActivity, /private var activeEnvironmentalSiteId: String\? = null/, "Android keeps one active environmental site across weather and satellite views");
assert.match(androidGreenTechActivity, /private var ndviRequestVersion = 0/, "Android versions NDVI requests separately from catalogue searches");
assert.match(androidGreenTechActivity, /private fun selectEnvironmentalSite\(site: GreenTechSite(?:, force: Boolean = false)?\)/, "Android centralizes environmental site selection");
assert.equal(androidGreenTechActivity.split("selector.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener").length - 1, 2, "Android weather and satellite selectors react immediately to selection changes");
assert.equal(androidGreenTechActivity.split("if (initialSelectionPending && position == initialSelectedPosition)").length - 1, 2, "Android ignores initial spinner callbacks so opening a view does not silently change the active site");
assert.match(androidGreenTechActivity, /if \(requestVersion != ndviRequestVersion\) return@executeAuthenticated/, "Android ignores NDVI responses from a superseded site context");
assert.match(androidGreenTechActivity, /val requestVersion = \+\+satelliteRequestVersion[\s\S]*?ndviRequestVersion\+\+[\s\S]*?ndviPreview = null/, "Android satellite refresh invalidates an older NDVI preview for the same site");

assert.match(androidTimelineTests, /trustedCopernicusBrowserLinkRequiresExactHttpsOriginWithoutCredentials/, "Android tests the Copernicus URL allowlist and credential rejection");
assert.match(environmentalTimeline, /satellite_catalogue_result/, "Web timeline keeps Sentinel-2 catalogue results distinct");
assert.match(environmentalTimeline, /catalogue_result_not_persisted/, "Web timeline labels satellite results as non-persisted");
assert.match(environmentalTimelineTests, /satelliteTimeline/, "Web tests Sentinel-2 timeline metadata");
assert.match(environmentalTimelineTests, /invalidCalendarDate/, "Web rejects impossible Sentinel-2 calendar dates");
assert.match(authApp, /currentSatelliteScenes/, "Web retains current satellite search results only in view state");
assert.match(authApp, /let satelliteRequest = 0[\s\S]*?let ndviRequest = 0/, "Web initializes satellite and NDVI request guards");
const clearWorkspaceSource = authApp.slice(authApp.indexOf("function clearWorkspace"), authApp.indexOf("function renderAuth"));
assert.match(clearWorkspaceSource, /currentSatelliteSiteId = ""[\s\S]*?currentSatelliteScenes = \[\]/, "Web clears temporary satellite results when the authenticated workspace closes");
assert.match(clearWorkspaceSource, /timelineRequest\+\+/, "Web invalidates pending timeline responses when the authenticated workspace closes");
assert.match(authApp, /if \(request !== timelineRequest \|\| locationId !== nodes\.timelineSite\.value \|\| !activeOrganizationId\) return/, "Web ignores timeline responses for a superseded site selection");
assert.match(authApp, /function syncSiteSelectors\(locationId\)/, "Web keeps the active GreenTech site aligned across workspace selectors");
assert.match(authApp, /if \(siteChanged \|\| satelliteSiteChanged\) \{[\s\S]*?satelliteRequest\+\+[\s\S]*?if \(siteChanged \|\| currentSatelliteSiteId !== locationId\)[\s\S]*?nodes\.satelliteScenes\.replaceChildren\(\)/, "Web invalidates satellite and NDVI results when site identity or coordinates change");
assert.match(authApp, /const previousSiteId = \[nodes\.timelineSite\.value, nodes\.fieldNoteSite\.value, selectedSiteId\]/, "Web preserves the active site when the site registry refreshes");
assert.match(authApp, /nodes\.satelliteSite\.addEventListener\("change",[\s\S]*?syncSiteSelectors\(siteId\)[\s\S]*?loadEnvironmentalTimeline\(siteId\)/, "Web satellite site changes update the shared environmental context");
assert.match(authApp, /let activeSiteContext = null/, "Web tracks one active site context independently of selector event timing");
assert.match(authApp, /hasGreenTechSiteContextChanged\(activeSiteContext, site\)/, "Web detects coordinate changes even when the selected site ID stays the same");
assert.match(authApp, /if \(siteChanged\) \{[\s\S]*?weatherRequest\+\+[\s\S]*?timelineRequest\+\+[\s\S]*?nodes\.timelineList\.replaceChildren\(\)/, "Web clears stale weather and timeline results and invalidates pending requests after context changes");
assert.match(authApp, /if \(siteChanged\) \{[\s\S]*?weatherRequest\+\+[\s\S]*?nodes\.weatherResults\.replaceChildren\(\)/, "Web clears weather results and invalidates older weather loads when the active site changes");
assert.match(authApp, /nodes\.weatherSite\.addEventListener\("change",[\s\S]*?refreshFieldNotes\(siteId\)/, "Web weather site changes refresh the matching field journal");

assert.match(authApp, /nodes\.fieldNoteSite\.addEventListener\("change",[\s\S]*?syncSiteSelectors\(siteId\)[\s\S]*?loadEnvironmentalTimeline\(siteId\)/, "Web journal site changes update the shared environmental context");


assert.match(authApp, /timeline\.satelliteNotPersisted/, "Web marks satellite catalogue entries as temporary");


const androidSiteContext = readFileSync(new URL("../apps/android/app/greentech/src/main/kotlin/com/balabs/cultureops/greentech/GreenTechSiteContext.kt", import.meta.url), "utf8");
const androidSiteContextTests = readFileSync(new URL("../apps/android/app/greentech/src/test/kotlin/com/balabs/cultureops/greentech/GreenTechSiteContextTest.kt", import.meta.url), "utf8");
assert.match(androidSiteContext, /fun resolveGreenTechActiveSiteId\(/, "Android resolves a stable active site after registry refresh");
assert.match(androidSiteContextTests, /registryRefreshMovesToTheFirstRemainingSiteWhenTheActiveSiteDisappears/, "Android tests fallback when the active site disappears");
assert.match(androidSiteContextTests, /anEmptyRegistryClearsTheActiveSite/, "Android tests clearing an empty site registry");
assert.match(androidGreenTechActivity, /private fun replaceSites\(/, "Android reconciles environmental context whenever the site registry changes");
assert.match(androidGreenTechActivity, /coordinatesChanged[\s\S]*?selectEnvironmentalSite\(nextActiveSite, force = true\)/, "Android invalidates environmental results when active-site coordinates change");
assert.match(androidGreenTechActivity, /private fun loadSitesForOrganization\(organizationId: String\)/, "Android centralizes the organization-scoped site registry load for reuse");
assert.match(androidGreenTechActivity, /is ProtectedOperationResult\.Failure -> \{\s*siteLoadStartedForOrganization = null[\s\S]*?sitesStatus = getString\(R\.string\.sites_unavailable\)/, "Android makes failed site registry reads retryable instead of locking the organization load gate");
assert.match(androidGreenTechActivity, /sitesStatus == getString\(R\.string\.sites_unavailable\)[\s\S]*?nativeButton\(getString\(R\.string\.common_retry\)\)[\s\S]*?loadSitesForOrganization\(organizationId\)/, "Android exposes a localized retry action after a failed registry load");
assert.match(androidGreenTechActivity, /if \(\(sessionState as\? SessionState\.Authenticated\)\?\.organizationId != organizationId \|\|[\s\S]*?siteLoadStartedForOrganization != organizationId\)/, "Android ignores site registry responses after an organization change or sign-out");
const androidRetryStrings = [
  readFileSync(new URL("../apps/android/app/greentech/src/main/res/values/strings.xml", import.meta.url), "utf8"),
  readFileSync(new URL("../apps/android/app/greentech/src/main/res/values-en/strings.xml", import.meta.url), "utf8"),
  readFileSync(new URL("../apps/android/app/greentech/src/main/res/values-ar/strings.xml", import.meta.url), "utf8"),
];
assert.ok(androidRetryStrings.every((strings) => strings.includes('<string name="common_retry">')), "Android retry label is available in French, English and Arabic");
const webSiteRegistry = authApp.slice(authApp.indexOf("function renderSites"), authApp.indexOf("async function refreshSites"));
assert.match(webSiteRegistry, /satelliteRequest\+\+[\s\S]*?ndviRequest\+\+[\s\S]*?currentSatelliteScenes = \[\][\s\S]*?nodes\.ndviOutput\.replaceChildren\(\)/, "Web clears satellite and NDVI results and invalidates pending requests when the registry becomes empty");

// The overview only summarizes values that the application actually loads.
assert.match(html, /id="metric-sites"/, "overview keeps the live site count");
assert.match(html, /id="metric-observations"/, "overview keeps the live observation count");
assert.doesNotMatch(html, /CAPTEURS DÉCLARÉS|SCÈNES SATELLITE|Sentinel-2 \/ MODIS/, "overview does not advertise unimplemented sensor or satellite counters");
assert.doesNotMatch(html, /class="content-grid"|class="panel site-panel"|class="panel signal-panel"/, "overview avoids static site and signal panels duplicated by the workspaces");
