import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { chromium } from "playwright";

const baseUrl = process.env.CULTUREOPS_GREENTECH_URL || "http://127.0.0.1:8788/cultureops-next/apps/web/greentech/";
const artifacts = "artifacts/greentech-browser";
await mkdir(artifacts, { recursive: true });

const browser = await chromium.launch({ headless: true });
const page = await browser.newPage({ viewport: { width: 1440, height: 1000 }, deviceScaleFactor: 1, locale: "fr-FR" });
const pageErrors = [];
page.on("pageerror", (error) => pageErrors.push(error.message));

try {
  await page.goto(baseUrl, { waitUntil: "domcontentloaded" });
  await page.locator("#page-title").waitFor({ state: "visible" });
  assert.equal(await page.title(), "CultureOps GreenTech");
  assert.equal(await page.locator('html[data-product="greentech"]').count(), 1);
  assert.match(await page.locator("#page-title").innerText(), /Observer le vivant/);
  assert.equal(await page.locator(".side-nav > .nav-link:visible").count(), 4,
    "desktop navigation exposes exactly four primary destinations");
  assert.equal(await page.locator("#language-select").count(), 1);
  assert.equal(await page.locator("#language-select").inputValue(), "fr",
    "the French screenshot starts with the French locale selected");
  assert.match(await page.locator(".side-nav").innerText(), /Vue d’ensemble|Vue d'ensemble/,
    "the French screenshot navigation is fully localized");
  assert.equal(await page.locator("#auth-form").isVisible(), true,
    "the signed-out entry state remains available without a preconfigured account");
  await page.screenshot({ path: `${artifacts}/greentech-desktop-fr.png`, fullPage: true });

  await page.locator("#language-select").selectOption("en");
  await page.waitForFunction(() => document.documentElement.lang === "en");
  assert.equal(await page.locator(".side-nav > .nav-link:visible").count(), 4);
  assert.match(await page.locator(".side-nav").innerText(), /Home/);

  await page.locator("#language-select").selectOption("ar");
  await page.waitForFunction(() => document.documentElement.lang === "ar" && document.documentElement.dir === "rtl");
  assert.equal(await page.locator(".side-nav > .nav-link:visible").count(), 4);

  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForTimeout(150);
  const mobileLayout = await page.evaluate(() => ({
    viewportWidth: window.innerWidth,
    documentWidth: document.documentElement.scrollWidth,
    navPosition: getComputedStyle(document.querySelector(".sidebar")).position,
    navBottom: getComputedStyle(document.querySelector(".sidebar")).bottom,
  }));
  assert.ok(mobileLayout.documentWidth <= mobileLayout.viewportWidth,
    `mobile layout must not scroll horizontally: ${JSON.stringify(mobileLayout)}`);
  assert.equal(mobileLayout.navPosition, "fixed");
  assert.equal(await page.locator(".side-nav > .nav-link:visible").count(), 4,
    "mobile navigation exposes exactly four primary destinations");
  await page.screenshot({ path: `${artifacts}/greentech-mobile-ar.png`, fullPage: true });

  assert.deepEqual(pageErrors, [], "the GreenTech page must not raise uncaught browser exceptions");
  console.log("GreenTech browser smoke passed: desktop, EN/AR language switching, RTL and mobile layout.");
} finally {
  await browser.close();
}
