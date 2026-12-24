import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";

const read = path => readFileSync(new URL("../" + path, import.meta.url), "utf8");
const portal = read("index.html");
const greentech = read("greentech/index.html");
const workspace = read("batch-tracker/workspace.html");
const mycology = read("batch-tracker/mycology/index.html");
const laboratory = read("batch-tracker/laboratory/index.html");
const deploy = read(".github/workflows/deploy-pages.yml");
const identity = read("shared/bal-brand-identity.css");

for (const asset of [
  "brand-assets/bal-logo-dark.png",
  "brand-assets/favicon.ico",
  "brand-assets/app-32x32.png",
  "brand-assets/apple-touch-icon.png"
]) assert.ok(existsSync(new URL("../" + asset, import.meta.url)), "Missing official BAL asset: " + asset);

assert.match(portal, /data-product="cultureops-portal"/);
assert.match(portal, /src="brand-assets\/bal-logo-dark\.png/);
assert.match(portal, /shared\/bal-brand-identity\.css/);
assert.match(portal, /brand-assets\/favicon\.ico/);

assert.match(greentech, /src="\.\.\/brand-assets\/bal-logo-dark\.png/);
assert.match(greentech, /\.\.\/shared\/bal-brand-identity\.css/);
assert.match(greentech, /brand-assets\/favicon\.ico/);
assert.match(workspace, /src="\.\.\/\.\.\/brand-assets\/bal-logo-dark\.png/);
for (const [name, page] of [["Mycology", mycology], ["Laboratory", laboratory]]) {
  assert.match(page, /\.\.\/\.\.\/shared\/bal-brand-identity\.css/, name + " must load the shared identity layer");
  assert.match(page, /brand-assets\/favicon\.ico/, name + " must use the BAL favicon");
}
assert.match(deploy, /bal-brand-identity\.css/);
for (const token of [
  "--bal-navy:#071b36",
  "--bal-blue-deep:#102b49",
  "--bal-blue:#087eaa",
  "--bal-cyan:#16a6c6",
  "--bal-copper:#c58a3e",
  "--bal-gold-light:#e1b86d",
  "--bal-ivory:#f3eee3"
]) assert.ok(identity.toLowerCase().includes(token), "Missing shared BAL token: " + token);
assert.match(identity, /data-product="greentech"/);
assert.match(identity, /data-product="cultureops-portal"/);
assert.match(identity, /data-domain="mycology"/);
assert.match(identity, /data-domain="laboratory"/);
assert.match(identity, /prefers-reduced-motion/);
assert.match(identity, /:focus-visible/);

console.log("✓ CultureOps applications use the official BAL logo, shared palette and domain accents.");
