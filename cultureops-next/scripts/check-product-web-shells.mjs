import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";

const root = new URL("../apps/", import.meta.url);
const products = [
  { id: "mycology", title: "CultureOps Mycology", domain: "mycology" },
  { id: "laboratory", title: "CultureOps Laboratory", domain: "laboratory" },
  { id: "greentech", title: "CultureOps GreenTech", domain: "greentech" },
];

const identities = new Set();
for (const product of products) {
  const directory = new URL(`web/${product.id}/`, root);
  const htmlPath = new URL("index.html", directory);
  const iconPath = new URL("icon.svg", directory);
  assert.ok(existsSync(htmlPath), `missing independent Web entrypoint for ${product.id}`);
  assert.ok(existsSync(iconPath), `missing product icon for ${product.id}`);
  const html = readFileSync(htmlPath, "utf8");
  assert.ok(html.includes(`<title>${product.title}</title>`), `wrong title for ${product.id}`);
  assert.ok(html.includes(`data-product="${product.id}"`), `wrong product identity for ${product.id}`);
  assert.ok(html.includes(`data-domain="${product.domain}"`), `wrong domain for ${product.id}`);
  assert.match(html, /href="icon\.svg"/);
  assert.match(html, /<main[ >]/);
  assert.match(html, /lang="fr"/);
  identities.add(product.id);
}
assert.equal(identities.size, 3, "the three Web products must have distinct identities");

const sharedStyle = new URL("web/shared/product-shell.css", root);
assert.ok(existsSync(sharedStyle), "shared visual foundation must exist");
const css = readFileSync(sharedStyle, "utf8");
for (const token of ["--ink:", "--graphite:", "--copper:", "--patinated-gold:", "--ivory:"]) {
  assert.ok(css.includes(token), `missing brand token ${token}`);
}
console.log("CultureOps: three independent Web shells and shared visual foundation verified.");

// GreenTech workspace navigation contract.
await import("./check-greentech-workspaces.mjs");
