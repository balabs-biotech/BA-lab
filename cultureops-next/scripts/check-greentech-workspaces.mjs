import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const html = readFileSync(new URL("../apps/web/greentech/index.html", import.meta.url), "utf8");
const shellCss = readFileSync(new URL("../apps/web/shared/product-shell.css", import.meta.url), "utf8");
const authApp = readFileSync(new URL("../apps/web/greentech/app.mjs", import.meta.url), "utf8");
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
assert.match(html, /id="auth-form"/, "GreenTech exposes a dedicated sign-in form");
assert.match(html, /id="auth-message"[^>]*role="status"/, "authentication feedback is announced accessibly");
assert.match(html, /Content-Security-Policy/, "the web entrypoint declares a restrictive content policy");
assert.match(authApp, /persistSession:\s*false/, "web session tokens are not persisted in browser storage");
assert.match(authApp, /signInWithPassword/, "the sign-in form uses the Supabase Auth client");
assert.doesNotMatch(authApp, /service_role|sb_secret_|localStorage|sessionStorage/, "the web auth client embeds no server secret and persists no session token");
const syntax = spawnSync(process.execPath, ["--check", fileURLToPath(new URL("../apps/web/greentech/app.mjs", import.meta.url))], { encoding: "utf8" });
assert.equal(syntax.status, 0, syntax.stderr || "GreenTech app module must parse");
assert.match(shellCss, /prefers-reduced-motion/, "the shared shell respects reduced motion");
console.log("GreenTech console structure and truthful disconnected-data states verified.");

await import("./check-greentech-auth.mjs");
