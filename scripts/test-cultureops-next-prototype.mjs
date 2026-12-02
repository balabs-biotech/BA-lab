import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { Script } from "node:vm";

const prototypePath = new URL("../cultureops-next/prototypes/record-directions.html", import.meta.url);
const html = await readFile(prototypePath, "utf8");

const variantIds = [...html.matchAll(/<template id="(variant-[^"]+)"/g)].map((match) => match[1]);
assert.deepEqual(variantIds, [
  "variant-workbench",
  "variant-notebook",
  "variant-atlas",
], "The prototype must contain exactly the three distinct directions.");

assert.match(html, /<nav class="proto-picker" aria-label="Prototype variants">/);
assert.match(html, /data-view="record"/);
assert.match(html, /data-view="journal"/);
assert.match(html, /data-view="network"/);
assert.match(html, /data-add-observation/);
assert.match(html, /id="observation-form"/);
assert.match(html, /data-culture="MYC-024"/);
assert.match(html, /prefers-reduced-motion/);
assert.match(html, /aria-current="true"/);

const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)];
assert.equal(scripts.length, 1, "The prototype should have one self-contained application script.");
new Script(scripts[0][1], { filename: "record-directions.inline.js" });

assert.doesNotMatch(html, /createClient\s*\(|supabase\.co|functions\.invoke\s*\(|fetch\s*\(/i,
  "The prototype must remain offline and must not call the production backend.");

console.log("CultureOps Next: 3 directions, view controls, local observation flow and script syntax verified.");
