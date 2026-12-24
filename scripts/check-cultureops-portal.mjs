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
assert.match(html, /<script type="module" src="cultureops-portal\.mjs"><\/script>/);
assert.doesNotMatch(html, /<style(?:\s|>)/i, "no inline stylesheet may remain");
assert.doesNotMatch(html, /<script\b(?![^>]*\bsrc=)[^>]*>[\s\S]*?<\/script>/i,
  "no inline executable script may remain");
assert.doesNotMatch(html, /\sstyle\s*=/i, "no inline style attributes may remain");
assert.match(html, /Content-Security-Policy/);
assert.match(html, /style-src 'self'/);
assert.doesNotMatch(html, /style-src[^;]*'unsafe-inline'/);
assert.match(html, /script-src 'self' https:\/\/cdn\.jsdelivr\.net/);
assert.doesNotMatch(html, /script-src[^;]*'unsafe-inline'/);

for (const route of ["greentech/", "mycology/", "laboratory/"]) {
  assert.ok(html.includes(`href="${route}"`), `portal must route to ${route}`);
}
assert.doesNotMatch(html, /https?:\/\/[^"'\s]+\.(?:png|jpe?g|webp|avif)/i,
  "portal images must be served locally");
assert.match(html, /title-prefix/);
assert.match(html, /title-accent/);

const css = readFileSync(cssPath, "utf8");
assert.match(css, /min-height:\s*100vh;[\s\S]*min-height:\s*100dvh/);
assert.match(css, /:focus-visible[^{]*\{[^}]*outline:\s*2px/i);
assert.match(css, /min-height:\s*48px/);
assert.match(css, /font-size:\s*max\(1rem,\s*1em\)/);
assert.match(css, /prefers-reduced-motion/);

const script = readFileSync(scriptPath, "utf8");
assert.doesNotMatch(script, /\.innerHTML\s*=/);
assert.doesNotMatch(script, /soon1/);
assert.match(script, /localStorage\.getItem/);
assert.match(script, /localStorage\.setItem/);
assert.match(script, /document\.documentElement\.dir/);
console.log("CultureOps portal: modern HTML, CSP, routing, i18n, and responsive controls verified.");
