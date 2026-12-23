import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const html = readFileSync(new URL("../apps/web/greentech/index.html", import.meta.url), "utf8");
const shellCss = readFileSync(new URL("../apps/web/shared/product-shell.css", import.meta.url), "utf8");
const ids = ["sites", "observations", "satellite", "osint", "devices", "history"];
const nativeBridge = readFileSync(new URL("../apps/android/shared-shell/src/main/kotlin/com/balabs/cultureops/shared/NativeProductBridge.kt", import.meta.url), "utf8");
assert.match(nativeBridge, /external fun nativeAuthenticateSupabaseSession\(\s*projectUrl: String,\s*publishableKey: String,\s*accessToken: String,\s*\): String\?/, "Android shell exposes the verified Supabase session bridge");
assert.match(nativeBridge, /fun validateSupabaseSession\(/, "Android shell provides a typed validation result to product screens");
const rustBridge = readFileSync(new URL("../crates/cultureops-product-bridge/src/lib.rs", import.meta.url), "utf8");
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
  assert.ok(html.includes(`href="#${id}"`), `navigation target: ${id}`);
}
console.log("GreenTech workspace anchors and explicit data states verified.");

assert.match(html, /class="app-frame"/, "GreenTech uses the new instrument-console application frame");
assert.match(html, /aria-label="Navigation GreenTech"/, "GreenTech navigation is explicitly labelled");
assert.match(html, /class="status-banner"/, "the interface clearly states that live data is not connected");
assert.match(html, /class="metric-value">—/, "unavailable live metrics are not fabricated as zero values");
assert.match(html, /class="site-empty-state"/, "the site register has a useful empty state");
assert.match(html, /class="satellite-preview"/, "satellite workspace has a dedicated visual preview state");
assert.match(html, /data-ui-version="greentech-console-1"/, "the GreenTech console interface version is explicit");
assert.match(shellCss, /prefers-reduced-motion/, "the shared shell respects reduced motion");
console.log("GreenTech console structure and truthful disconnected-data states verified.");

await import("./check-greentech-auth.mjs");
