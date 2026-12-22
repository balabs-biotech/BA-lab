import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const html = readFileSync(new URL("../apps/web/greentech/index.html", import.meta.url), "utf8");
const ids = ["sites", "observations", "satellite", "osint", "devices", "history"];
for (const id of ids) {
  assert.equal((html.match(new RegExp('id="' + id + '"', 'g')) || []).length, 1, `unique target: ${id}`);
  assert.match(html, new RegExp('<section id="' + id + '"[^>]*>[\\s\\S]*?role="status"[\\s\\S]*?</section>'), `workspace status: ${id}`);
  assert.ok(html.includes(`href="#${id}"`), `navigation target: ${id}`);
}
console.log("GreenTech workspace anchors and explicit data states verified.");
