import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const html = readFileSync(new URL("../apps/web/greentech/index.html", import.meta.url), "utf8");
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
