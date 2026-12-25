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
  assert.match(html, /href="\.\.\/brand-assets\/favicon\.ico\?v=3"/, `${product.id} must load the shared BA Labs favicon`);
  assert.match(html, /<main[ >]/);
  assert.match(html, /lang="fr"/);
  if (product.id === "greentech") {
    assert.match(html, /href="\.\.\/shared\/product-shell\.css\?v=2"/,
      "GreenTech must load its authenticated workspace shell");
  } else {
    assert.match(html, /href="\.\.\/shared\/product-overview\.css\?v=1"/,
      `${product.id} must load the lightweight overview shell, not the GreenTech workspace shell`);
    assert.doesNotMatch(html, /product-shell\.css/,
      `${product.id} must not download unused GreenTech workspace CSS`);
  }
  assert.match(html, /href="\.\.\/shared\/bal-brand-identity\.css\?v=3"/,
    `official BA Labs identity stylesheet must be loaded for ${product.id}`);
  assert.match(html, /brand-lockup[^>]+width="1024" height="369"/,
    `official BA Labs lockup must reserve its intrinsic ratio for ${product.id}`);
  assert.doesNotMatch(html, /\sstyle\s*=/i, `inline style attributes are not allowed in ${product.id}`);
  assert.match(html, /class="skip-link"[^>]*href="#(?:main|main-content)"/,
    `keyboard users must be able to skip to main content in ${product.id}`);
  const pageIds = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((match) => match[1]));
  const missingAnchors = [...html.matchAll(/href="#([^"]+)"/g)].map((match) => match[1]).filter((id) => !pageIds.has(id));
  assert.deepEqual([...new Set(missingAnchors)], [], `all in-page links must resolve in ${product.id}`);
  if (product.id === "mycology" || product.id === "laboratory") {
    assert.equal((html.match(/<a class="workspace-item"/g) ?? []).length, 0,
      `${product.id} information cards must not be dead self-links`);
    assert.equal((html.match(/<article class="workspace-item"/g) ?? []).length, 6,
      `${product.id} information cards must use article semantics`);
  }
  identities.add(product.id);
}
assert.equal(identities.size, 3, "the three Web products must have distinct identities");

const sharedStyle = new URL("web/shared/product-shell.css", root);
assert.ok(existsSync(sharedStyle), "shared visual foundation must exist");
const css = readFileSync(sharedStyle, "utf8");
for (const token of ["--ink:", "--graphite:", "--copper:", "--patinated-gold:", "--ivory:"]) {
  assert.ok(css.includes(token), `missing brand token ${token}`);
}
const brandStylePath = new URL("web/shared/bal-brand-identity.css", root);
const brandCss = readFileSync(brandStylePath, "utf8");
const productOverviewCss = readFileSync(new URL("web/shared/product-overview.css", root), "utf8");
assert.match(brandCss, /--bal-blue-light:\s*#9cc5d9/i,
  "the shared brand must provide a readable blue accent for small text");
assert.match(productOverviewCss, /\.workspace-grid\s*\{/,
  "the overview stylesheet must provide the static workspace grid layout");
assert.match(productOverviewCss, /\.workspace-item\s*\{/,
  "the overview stylesheet must provide the static information-card layout");
assert.match(productOverviewCss, /@media \(max-width: 680px\)/, "overview shell must have a mobile layout");
assert.match(productOverviewCss, /@media \(prefers-reduced-motion: reduce\)/, "overview shell must respect reduced-motion preferences");
assert.match(productOverviewCss, /font-size: 16px;/, "overview card copy must remain readable");
assert.match(brandCss, /--workspace-accent:\s*var\(--bal-blue-light\)/,
  "Laboratory must use the contrast-safe blue accent");
assert.match(brandCss, /html\[data-product="laboratory"\][\s\S]*?--product-accent:var\(--bal-blue-light\)/,
  "the standalone Laboratory shell must use the shared blue identity accent");
const brandColor = (token) => brandCss.match(new RegExp(`${token}:\\s*(#[0-9a-f]{6})`, "i"))?.[1];
const luminance = (hex) => {
  const channels = [1, 3, 5].map((offset) => Number.parseInt(hex.slice(offset, offset + 2), 16) / 255);
  const linear = channels.map((value) => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
};
const contrast = (foreground, background) => {
  const [lighter, darker] = [luminance(foreground), luminance(background)].sort((a, b) => b - a);
  return (lighter + 0.05) / (darker + 0.05);
};
const blueLight = brandColor("--bal-blue-light");
const navy = brandColor("--bal-navy");
const deepBlue = brandColor("--bal-blue-deep");
assert.ok(blueLight && navy && deepBlue, "brand contrast tokens must be valid six-digit hex colors");
assert.ok(contrast(blueLight, navy) >= 4.5 && contrast(blueLight, deepBlue) >= 4.5,
  "Laboratory blue text must meet WCAG AA normal-text contrast on both dark surfaces");

const greenTechHtmlPath = new URL("web/greentech/index.html", root);
const greenTechCssPath = new URL("web/greentech/greentech.css", root);
assert.ok(existsSync(greenTechCssPath), "GreenTech page styles must be served from a cacheable external stylesheet");
const greenTechHtml = readFileSync(greenTechHtmlPath, "utf8");
const mycologyHtml = readFileSync(new URL("web/mycology/index.html", root), "utf8");
assert.match(greenTechHtml, /href="greentech\.css(?:\?[^"]*)?"/, "GreenTech must load its external page stylesheet");
assert.match(greenTechHtml, /brand-lockup[^>]+width="1024" height="369"/,
  "GreenTech brand imagery must reserve its intrinsic aspect ratio");
assert.match(mycologyHtml, /brand-lockup[^>]+width="1024" height="369"/,
  "Mycology brand imagery must reserve its intrinsic aspect ratio");
assert.doesNotMatch(greenTechHtml, /<style(?:\s|>)/i, "GreenTech must not keep a large inline style block");
assert.doesNotMatch(greenTechHtml, /\sstyle\s*=/i, "GreenTech must not require inline style attributes");
assert.match(greenTechHtml, /style-src 'self'; style-src-attr 'none'/, "GreenTech CSP must reject inline styles");

assert.match(css, /body\s*\{[^}]*min-height:\s*100vh;[^}]*min-height:\s*100dvh;/s,
  "the document must use dynamic viewport height with a legacy fallback");
assert.match(css, /\.app-frame\s*\{\s*min-height:\s*100vh;\s*min-height:\s*100dvh;/,
  "the app frame must use dynamic viewport height with a legacy fallback");
assert.match(css, /\.app-main\s*\{\s*min-height:\s*100vh;\s*min-height:\s*100dvh;/,
  "the main shell must use dynamic viewport height with a legacy fallback");

const greenTechAppPath = new URL("web/greentech/app.mjs", root);
const greenTechApp = readFileSync(greenTechAppPath, "utf8");
for (const formId of ["auth-form", "site-form", "field-note-form"]) {
  const formTag = greenTechHtml.match(new RegExp(`<form\\b(?=[^>]*\\bid="${formId}")[^>]*>`))?.[0];
  assert.ok(formTag, `missing ${formId}`);
  assert.match(formTag, /method="post"/, `${formId} must never fall back to GET`);
  assert.match(formTag, /action="\.\//, `${formId} must have an explicit safe POST destination`);
  assert.match(formTag, /aria-labelledby="/, `${formId} must have an accessible name`);
}
assert.match(greenTechApp, /coordinateForm\.method = "post"/,
  "the dynamically created coordinate form must never fall back to GET");
assert.match(greenTechApp, /coordinateForm\.action = "\.\//,
  "the dynamically created coordinate form must have an explicit POST destination");
const greenTechCss = readFileSync(greenTechCssPath, "utf8");
assert.match(greenTechCss, /--product-accent:\s*#16a6c6/i,
  "GreenTech must use the BAL petroleum-cyan accent instead of the retired sage green");
assert.match(greenTechCss, /--product-accent-strong:\s*#8bd9e8/i,
  "GreenTech supporting accent must remain readable on the navy surface");
assert.doesNotMatch(greenTechCss, /#b0c891|#91ad79/i,
  "GreenTech must not reintroduce the retired sage-green palette");
const compactFirstUseLayout = greenTechCss.slice(greenTechCss.indexOf("/* First-use hierarchy"));
assert.ok(compactFirstUseLayout.includes("grid-template-areas:"),
  "compact GreenTech layout must declare an explicit content order");
assert.ok(compactFirstUseLayout.indexOf('"overview"') < compactFirstUseLayout.indexOf('"auth"')
  && compactFirstUseLayout.indexOf('"auth"') < compactFirstUseLayout.indexOf('"guide"'),
  "mobile and tablet GreenTech must place sign-in immediately after the overview, before the guide");
assert.match(greenTechCss, /font-size: max\(1rem, 1em\)/,
  "GreenTech form controls must stay at least 16px to avoid mobile input zoom");
assert.match(greenTechCss, /min-height: 48px/,
  "GreenTech form controls must meet the minimum touch target size");
assert.match(greenTechCss, /@media \(pointer: coarse\)[\s\S]*min-height: 52px/,
  "GreenTech touch controls must expand on coarse pointer devices");
assert.doesNotMatch(greenTechCss, /outline:\s*none/i,
  "GreenTech must not suppress focus outlines");
assert.match(greenTechCss, /\.assistant-import p,[\s\S]*font-size:\s*\.875rem/,
  "GreenTech assistant guidance must remain readable");
assert.match(greenTechCss, /\.scene-actions :is\(a, button\)[\s\S]*min-height:\s*48px/,
  "satellite scene actions must remain usable on touch screens");

console.log("CultureOps: three independent Web shells and shared visual foundation verified.");

// GreenTech workspace navigation contract.
await import("./check-greentech-workspaces.mjs");
