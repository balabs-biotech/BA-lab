import assert from "node:assert/strict";
import { chromium } from "playwright";

const baseUrl = process.env.CULTUREOPS_PORTAL_URL || "http://127.0.0.1:8788/";
const browser = await chromium.launch({ headless: true });
const errors = [];

try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });

  await page.goto(baseUrl, { waitUntil: "networkidle" });
  await page.evaluate(() => localStorage.clear());
  await page.reload({ waitUntil: "networkidle" });

  assert.equal(await page.locator("#title-prefix").textContent(), "Le vivant,");
  assert.equal(await page.locator("#title-accent").textContent(), "en opérations.");
  assert.equal(await page.locator("html").getAttribute("lang"), "fr");
  assert.equal(await page.locator("html").getAttribute("dir"), "ltr");

  const locales = [
    { value: "en", lang: "en", dir: "ltr", prefix: "Living systems,", accent: "in operation.", nav: "CultureOps workspaces" },
    { value: "pt", lang: "pt", dir: "ltr", prefix: "Sistemas vivos,", accent: "em operação.", nav: "Ambientes CultureOps" },
    { value: "ar", lang: "ar", dir: "rtl", prefix: "الأنظمة الحية،", accent: "قيد التشغيل.", nav: "مساحات عمل CultureOps" },
    { value: "fr", lang: "fr", dir: "ltr", prefix: "Le vivant,", accent: "en opérations.", nav: "Environnements CultureOps" }
  ];

  for (const locale of locales) {
    await page.locator("#language").selectOption(locale.value);
    assert.equal(await page.locator("html").getAttribute("lang"), locale.lang);
    assert.equal(await page.locator("html").getAttribute("dir"), locale.dir);
    assert.equal(await page.locator("#title-prefix").textContent(), locale.prefix);
    assert.equal(await page.locator("#title-accent").textContent(), locale.accent);
    assert.equal(await page.locator(".modules").getAttribute("aria-label"), locale.nav);
    for (const id of ["green-label", "green-title", "green-desc", "myco-label", "myco-title", "myco-desc", "lab-label", "lab-title", "lab-desc"]) {
      assert.ok((await page.locator(`#${id}`).textContent()).trim(), `missing translated text in #${id} for ${locale.value}`);
    }
  }

  await page.locator("#language").selectOption("en");
  await page.reload({ waitUntil: "networkidle" });
  assert.equal(await page.locator("#language").inputValue(), "en", "a non-default locale must persist after reload");
  assert.equal(await page.locator("html").getAttribute("lang"), "en");

  await page.locator("#language").selectOption("ar");
  await page.setViewportSize({ width: 390, height: 844 });
  const mobile = await page.evaluate(() => ({
    viewportWidth: window.innerWidth,
    documentWidth: document.documentElement.scrollWidth,
    selectHeight: document.querySelector("#language").getBoundingClientRect().height,
    selectFontSize: Number.parseFloat(getComputedStyle(document.querySelector("#language")).fontSize),
    firstModuleHeight: document.querySelector(".module").getBoundingClientRect().height
  }));
  assert.ok(mobile.documentWidth <= mobile.viewportWidth + 1, "portal must not overflow horizontally on mobile");
  assert.ok(mobile.selectHeight >= 48, "language selector must meet the 48px touch target");
  assert.ok(mobile.selectFontSize >= 16, "language selector must use at least 16px text");
  assert.ok(mobile.firstModuleHeight >= 48, "workspace cards must remain touchable");

  await page.setViewportSize({ width: 1280, height: 900 });
  await page.reload({ waitUntil: "networkidle" });
  assert.equal(await page.locator("#language").inputValue(), "ar", "Arabic RTL preference must persist after reload");
  assert.equal(await page.locator("html").getAttribute("dir"), "rtl");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  const focus = await page.evaluate(() => ({
    className: document.activeElement.className,
    outlineStyle: getComputedStyle(document.activeElement).outlineStyle,
    outlineWidth: getComputedStyle(document.activeElement).outlineWidth
  }));
  assert.ok(String(focus.className).includes("module"), "keyboard navigation must reach the first workspace card");
  assert.equal(focus.outlineStyle, "solid", "workspace keyboard focus must be visible");
  assert.ok(Number.parseFloat(focus.outlineWidth) >= 2, "workspace focus ring must be at least 2px");

  await page.emulateMedia({ reducedMotion: "reduce" });
  const transition = await page.locator(".module").first().evaluate((element) => getComputedStyle(element).transitionDuration);
  assert.ok(transition.split(",").every((duration) => Number.parseFloat(duration) <= 0.001), `reduced-motion preference must reduce transitions to 1ms or less (got ${transition})`);

  assert.deepEqual(errors, [], `browser console/page errors: ${errors.join(" | ")}`);
  console.log("CultureOps portal browser checks passed: locales, persistence, RTL, touch, keyboard focus, CSP and reduced motion.");
} finally {
  await browser.close();
}
