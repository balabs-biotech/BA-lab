import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const html = readFileSync(new URL("../apps/web/greentech/index.html", import.meta.url), "utf8");
const ids = ["sites", "observations", "satellite", "osint", "devices", "history"];
const legacyWorkspace = "../../../../batch-tracker/green-tech/";
assert.ok(html.includes(`href="${legacyWorkspace}"`), "legacy GreenTech workspace remains reachable during migration");
assert.match(html, /Accès aux outils environnementaux existants/, "migration bridge is visible");
for (const id of ids) {
  assert.equal((html.match(new RegExp('id="' + id + '"', 'g')) || []).length, 1, `unique target: ${id}`);
  assert.match(html, new RegExp('<section id="' + id + '"[^>]*>[\\s\\S]*?role="status"[\\s\\S]*?</section>'), `workspace status: ${id}`);
  assert.ok(html.includes(`href="#${id}"`), `navigation target: ${id}`);
}
console.log("GreenTech workspace anchors and explicit data states verified.");
