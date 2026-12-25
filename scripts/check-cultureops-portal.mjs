import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";

const root = new URL("../", import.meta.url);
const htmlPath = new URL("index.html", root);
const cssPath = new URL("cultureops-portal.css", root);
const scriptPath = new URL("cultureops-portal.mjs", root);
const html = readFileSync(htmlPath, "utf8");

assert.ok(existsSync(cssPath), "the portal must use an external, cacheable stylesheet");
assert.ok(existsSync(scriptPath), "the portal behavior must live in an external module");
assert.match(html, /data-product="cultureops-portal"/);
assert.match(html, /href="cultureops-portal\.css(?:\?[^"]*)?"/);
assert.match(html, /href="shared\/bal-brand-identity\.css\?v=3"/, "portal must load the current BA Labs identity stylesheet");
assert.match(html, /<script type="module" src="cultureops-portal\.mjs"><\/script>/);
assert.doesNotMatch(html, /<style(?:\s|>)/i, "no inline stylesheet may remain");
assert.doesNotMatch(html, /<script\b(?![^>]*\bsrc=)[^>]*>[\s\S]*?<\/script>/i,
  "no inline executable script may remain");
assert.doesNotMatch(html, /\sstyle\s*=/i, "no inline style attributes may remain");
assert.match(html, /Content-Security-Policy/);
assert.match(html, /style-src 'self'/);
assert.doesNotMatch(html, /style-src[^;]*'unsafe-inline'/);
assert.match(html, /script-src 'self'/);
assert.doesNotMatch(html, /script-src[^;]*'unsafe-inline'/);

for (const route of ["greentech/", "mycology/", "laboratory/"]) {
  assert.ok(html.includes(`href="${route}"`), `portal must route to ${route}`);
}
assert.doesNotMatch(html, /href="batch-tracker\//, "the portal must not route users into the legacy application");
assert.match(html, /data-product="cultureops-portal"/, "the portal must declare its product identity");
assert.doesNotMatch(html, /https?:\/\/[^"'\s]+\.(?:png|jpe?g|webp|avif)/i,
  "portal images must be served locally");
assert.match(html, /title-prefix/);
assert.match(html, /title-accent/);
assert.match(html, /id="lab-status">Ouvrir l’espace<\\/span>/, "Laboratory portal CTA must not contain an escaped apostrophe");

const css = readFileSync(cssPath, "utf8");
assert.match(css, /min-height:\s*100vh;[\s\S]*min-height:\s*100dvh/);
assert.match(css, /:focus-visible[^{]*\{[^}]*outline:\s*2px/i);
assert.match(css, /min-height:\s*48px/);
assert.match(css, /font-size:\s*max\(1rem,\s*1em\)/);
assert.match(css, /prefers-reduced-motion/);

const brandPath = new URL("shared/bal-brand-identity.css", root);
const brand = readFileSync(brandPath, "utf8");
const portalBrandStart = brand.indexOf("/* CultureOps Next portal */");
const portalBrandEnd = brand.indexOf("/* GreenTech", portalBrandStart);
assert.ok(portalBrandStart >= 0 && portalBrandEnd > portalBrandStart, "portal brand override block must exist");
const portalBrand = brand.slice(portalBrandStart, portalBrandEnd);
assert.doesNotMatch(portalBrand, /!important/, "portal identity overrides must use the normal cascade");
assert.match(portalBrand, /:focus-visible[\s\S]*outline: 2px/,
  "portal links and controls must retain a visible keyboard focus ring");
assert.match(brand, /--bal-blue-light:#9cc5d9/,
  "the laboratory accent must use a contrast-safe light blue");

const script = readFileSync(scriptPath, "utf8");
assert.doesNotMatch(script, /\.innerHTML\s*=/);
assert.doesNotMatch(script, /soon1/);
const bindingBlock = script.match(/const textBindings = Object\.freeze\(\{([\s\S]*?)\}\);/)?.[1];
assert.ok(bindingBlock, "portal locale bindings must be explicit");
const bindingIds = [...bindingBlock.matchAll(/^\s*(?:"([^"]+)"|([a-zA-Z][\w-]*))\s*:/gm)]
  .map((match) => match[1] || match[2]);
for (const id of bindingIds) {
  assert.match(html, new RegExp(`id="${id}"`), `locale binding ${id} must exist in the portal markup`);
}
assert.match(html, /class="skip-link" href="#main"/);
assert.match(html, /brand-logo[^>]+width="1024" height="369"/);
assert.match(css, /\.module:focus-visible\{outline:2px/);
assert.doesNotMatch(css, /outline:\s*none/i);

assert.match(script, /localStorage\.getItem/);
assert.match(script, /localStorage\.setItem/);
assert.match(script, /document\.documentElement\.dir/);
console.log("CultureOps portal: modern HTML, CSP, routing, i18n, and responsive controls verified.");
