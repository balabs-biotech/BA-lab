import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(path, "utf8");
const ecosystemHtml = read("ecosystem/index.html");
const portalHtml = read("index.html");
const siteBase = read("ecosystem/site-base.css");
const preview3d = read("ecosystem-preview/legacy-3d-preview.html");
const editorial = read("ecosystem/editorial-refinement.css");
const tracker = read("batch-tracker/tracker.js");
const environmental = read("batch-tracker/environmental-data.js");
const activityTimeline = read("batch-tracker/mycology-activity-timeline.js");
const explorerTest = read("scripts/test-explorer-2d.mjs");
const greenTechHtml = read("batch-tracker/green-tech/index.html");
const jsonImportTest = read("scripts/test-bal-json-import-ui.mjs");
const previewIndex = read("ecosystem-preview/index.html");
const previewExplorer = read("ecosystem-preview/explorer-2d.html");
const legacyWorkspace = read("batch-tracker/workspace.html");
assert.doesNotMatch(greenTechHtml, /\\n/, "GreenTech document must not contain literal escaped newline text between head elements");

for (const [file, source] of [["ecosystem/site-base.css", siteBase], ["ecosystem-preview/legacy-3d-preview.html", preview3d]]) {
  assert.match(source, /\.work-media figcaption a\{[^}]*text-decoration:underline;[^}]*text-decoration-thickness:1px;[^}]*text-underline-offset:3px/,
    `${file} must use native text decoration for caption links`);
  assert.doesNotMatch(source, /\.work-media figcaption a\{[^}]*border-bottom/,
    `${file} must not simulate inline underlines with borders`);
}

assert.match(editorial, /@supports \(animation-delay: calc\(sibling-index\(\) \* 1s\)\)/,
  "field-image stagger must use sibling-index when supported");
assert.match(editorial, /@supports not \(animation-delay: calc\(sibling-index\(\) \* 1s\)\)/,
  "field-image stagger must retain a fallback for browsers without sibling-index");
assert.match(ecosystemHtml, /site-base\.css\?v=11/, "updated base stylesheet must have a fresh cache key");
assert.match(ecosystemHtml, /editorial-refinement\.css\?v=39/, "updated editorial animation stylesheet must have a fresh cache key");
assert.match(ecosystemHtml, /visual-editorial-correction\.css\?v=7/, "the research-card readability correction must keep its cache key");
assert.match(portalHtml, /bal-brand-identity\.css\?v=3/, "the portal must invalidate the combined brand stylesheet after app identity updates");

assert.doesNotMatch(tracker, /\.innerHTML\s*=\s*""\s*;/s,
  "empty DOM resets must use replaceChildren instead of the HTML parser");
assert.match(tracker, /event\.isComposing\s*\|\|\s*event\.keyCode\s*===\s*229/,
  "password Enter handling must not interrupt IME composition");
assert.match(environmental, /\[\.\.\.\(byVariable\.get\(key\)\|\|\[\]\)\]\.toSorted\(\)/,
  "date coverage must use a non-mutating sorted copy");
assert.match(environmental, /data\.scenes\.toSorted\(/,
  "satellite ranking must use a non-mutating sorted copy");
assert.match(activityTimeline, /entries\.toReversed\(\)/,
  "timeline ordering must use a non-mutating reverse copy");
assert.match(tracker, /values\.toSorted\(/,
  "measurement quantiles must sort without mutating the source values");
assert.match(tracker, /stages\.toSorted\(/,
  "batch stages must sort without mutating the source array");
assert.match(explorerTest, /\{ cause: error \}/,
  "explorer browser tests must preserve original error causes");
assert.match(jsonImportTest, /structuredClone\(value\)/,
  "JSON schema tests must use native structured cloning");
const nativeProgressBars = [...legacyWorkspace.matchAll(/<progress\\b[^>]*>/g)].map((match) => match[0]);
assert.equal(nativeProgressBars.length, 4,
  "all four determinate progress indicators must use native HTML progress elements");
assert.doesNotMatch(legacyWorkspace, /<div\\b(?=[^>]*\\brole="progressbar")/,
  "the workspace must not retain custom progressbar roles");
for (const progress of nativeProgressBars) {
  assert.match(progress, /\\bmax="\\d+"/);
  assert.match(progress, /\\bvalue="\\d+"/);
}
assert.match(legacyWorkspace, /<progress[^>]+id="overviewCultureMeter"[^>]+aria-label=/);
assert.match(legacyWorkspace, /<progress[^>]+id="overviewBatchMeter"[^>]+aria-label=/);
assert.match(legacyWorkspace, /<progress[^>]+id="overviewObservationMeter"[^>]+aria-label=/);
assert.match(legacyWorkspace, /<progress[^>]+id="stageProgressTrack"[^>]+aria-labelledby="stageProgressLabel"/);

assert.ok(tracker.includes("track.value = Math.min(count, limit)"),
  "overview meters must expose the live loaded count through the native progress value");
assert.ok(tracker.includes("progressTrack.value = percent"),
  "batch-stage progress must expose its current completion percentage through the native progress value");
assert.ok(tracker.includes("new MutationObserver(updateProgress)") && tracker.includes(".observe(stageList, { childList: true })"),
  "batch-stage progress must refresh when its stage list is rebuilt");
assert.match(legacyWorkspace, /id="stageProgressTrack" role="progressbar" aria-labelledby="stageProgressLabel"/,
  "batch-stage progress must have a programmatic label");

for (const [file, source] of [["ecosystem-preview/index.html", previewIndex], ["ecosystem-preview/explorer-2d.html", previewExplorer]]) {
  assert.match(source, /daisyui@5\.8\.1\/daisyui\.css[^>]+integrity="sha256-[^"]+"/,
    `${file} must pin DaisyUI with Subresource Integrity`);
  assert.match(source, /crossorigin="anonymous"/,
    `${file} must use anonymous CORS for SRI verification`);
  assert.match(source, /referrerpolicy="no-referrer"/,
    `${file} must not leak referrer information to the CDN`);
}

console.log("Modern Web Guidance follow-ups: safe DOM resets, IME, immutable array APIs, CSS, SRI and error causes verified.");
