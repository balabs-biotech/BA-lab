import { chromium } from "playwright";
import fs from "node:fs";
import path from "node:path";

const baseUrl = (process.env.PUBLIC_EXPLORER_BASE_URL || "http://127.0.0.1:8787").replace(/\/$/, "");
const artifactDir = process.env.PUBLIC_EXPLORER_ARTIFACT_DIR || "artifacts/public-explorer-browser";
fs.mkdirSync(artifactDir, { recursive: true });

const viewports = [
  { name: "desktop", width: 1440, height: 1000 },
  { name: "tablet", width: 834, height: 1112 },
  { name: "mobile", width: 390, height: 844 },
  { name: "compact-mobile", width: 360, height: 800 },
];
const failures = [];
const browser = await chromium.launch({
  headless: true,
  args: ["--enable-webgl", "--use-gl=swiftshader", "--enable-unsafe-swiftshader"],
});

try {
  for (const viewport of viewports) {
    const context = await browser.newContext({
      viewport: { width: viewport.width, height: viewport.height },
      deviceScaleFactor: 1,
      reducedMotion: "reduce",
      isMobile: viewport.width < 600,
      hasTouch: viewport.width < 600,
    });
    const page = await context.newPage();
    const pageErrors = [];
    const failedRequests = [];
    page.on("pageerror", error => pageErrors.push(error.message));
    page.on("requestfailed", request => failedRequests.push({ url: request.url(), error: request.failure()?.errorText }));
    const response = await page.goto(baseUrl + "/ecosystem/explorer-2d.html?lang=fr", {
      waitUntil: "networkidle",
      timeout: 45000,
    });
    if (!response?.ok()) failures.push(`${viewport.name}: page HTTP ${response?.status() ?? "no response"}`);

    try {
      await page.waitForFunction(() => {
        const canvas = document.querySelector("#field");
        return canvas?.dataset.geometryEngine === "public-petri-sphere-vern-pixi" &&
          canvas?.dataset.universeCount === "8" &&
          canvas?.dataset.renderer === "pixijs-webgl" &&
          Number(canvas?.dataset.labelLiveCount || 0) >= 9;
      }, { timeout: 20000 });
    } catch {
      failures.push(`${viewport.name}: the public PixiJS explorer did not render the nine canonical universe labels`);
    }

    await page.screenshot({ path: path.join(artifactDir, `public-explorer-${viewport.name}-overview.png`), fullPage: false });
    const metrics = await page.evaluate(() => {
      const canvas = document.querySelector("#field");
      const stage = canvas?.parentElement;
      const rect = stage?.getBoundingClientRect();
      const visibleLabels = JSON.parse(canvas?.dataset.visibleNodeLabels || "{}");
      const expectedLabels = innerWidth >= 1100
        ? ["MYCOLOGIE", "MICROBIOLOGIE", "PLANTES", "ÉCOLOGIE", "PROCÉDÉS", "BIOMATÉRIAUX", "INSTRUMENTATION", "NUMÉRIQUE", "PHYSIQUE"]
        : ["MYCOLOGIE", "MICROBIO", "PLANTES", "ÉCO", "PROCÉDÉS", "MATIÈRES", "INGÉ", "NUMÉRIQUE", "PHYSIQUE"];
      return {
        viewport: { width: innerWidth, height: innerHeight },
        document: {
          width: document.documentElement.scrollWidth,
          height: document.documentElement.scrollHeight,
          bodyHeight: document.body.getBoundingClientRect().height,
        },
        stage: rect ? { width: rect.width, height: rect.height, top: rect.top, bottom: rect.bottom } : null,
        canvas: canvas ? { width: canvas.width, height: canvas.height, styleHeight: canvas.style.height } : null,
        geometry: {
          engine: canvas?.dataset.geometryEngine,
          layout: canvas?.dataset.layout,
          universes: Number(canvas?.dataset.universeCount || 0),
          inoculationPoints: Number(canvas?.dataset.inoculationPoints || 0),
          interterritoryAnastomoses: Number(canvas?.dataset.interterritoryAnastomoses || 0),
          visibleEdgeDepths: JSON.parse(canvas?.dataset.visibleEdgeDepths || "[]"),
          connected: canvas?.dataset.interterritoryConnected,
          labels: Object.values(visibleLabels),
        },
        allOverviewLabelsVisible: expectedLabels.every(label => Object.values(visibleLabels).includes(label)),
      };
    });

    if (!metrics.stage || metrics.stage.height < viewport.height - 120 || metrics.stage.height > viewport.height) {
      failures.push(`${viewport.name}: explorer stage must fit the viewport instead of expanding the document ${JSON.stringify(metrics.stage)}`);
    }
    if (metrics.document.width > viewport.width + 1) {
      failures.push(`${viewport.name}: horizontal page overflow ${JSON.stringify(metrics.document)}`);
    }
    if (metrics.document.height > viewport.height + 2) {
      failures.push(`${viewport.name}: explorer must not create vertical page scrolling ${JSON.stringify(metrics.document)}`);
    }
    const typography = await page.evaluate(() => {
      const px = selector => Number.parseFloat(getComputedStyle(document.querySelector(selector)).fontSize);
      return {
        heading: px("#heading"),
        description: px("#description"),
        eyebrow: px("#kicker"),
        breadcrumb: px(".breadcrumbs"),
        pageIndexHeading: px("#pageIndexTitle"),
      };
    });
    const mobileScale = viewport.width <= 700;
    if (typography.heading < (mobileScale ? 22 : 24) || typography.description < (mobileScale ? 12.5 : 14) || typography.eyebrow < (mobileScale ? 10 : 11) ||
        typography.breadcrumb < 13 || typography.pageIndexHeading < 19) {
      failures.push(`${viewport.name}: explorer typography hierarchy is below the required readable scale ${JSON.stringify(typography)}`);
    }

    if (!metrics.allOverviewLabelsVisible || metrics.geometry.visibleEdgeDepths.some(depth => depth !== 0) || metrics.geometry.universes !== 8 ||
        metrics.geometry.inoculationPoints !== 8 || metrics.geometry.interterritoryAnastomoses !== 0 ||
        metrics.geometry.connected !== "false") {
      failures.push(`${viewport.name}: the overview must show the MYCOLOGIE hub and eight universes without invented lateral bridges or prematurely exposed descendants ${JSON.stringify(metrics.geometry)}`);
    }

    // Verify that descendant generations appear progressively, not all at once.
    await page.locator("#zoomIn").click();
    try {
      await page.waitForFunction(() => JSON.parse(document.querySelector("#field")?.dataset.visibleEdgeDepths || "[]").includes(1), { timeout: 5000 });
    } catch {
      failures.push(`${viewport.name}: the first zoom step must reveal the first child generation`);
    }
    const firstZoomDepths = await page.evaluate(() => JSON.parse(document.querySelector("#field")?.dataset.visibleEdgeDepths || "[]"));
    if (firstZoomDepths.includes(2)) failures.push(`${viewport.name}: the first zoom step must not reveal deeper page generations at the same time ${JSON.stringify(firstZoomDepths)}`);
    await page.locator("#zoomIn").click();
    try {
      await page.waitForFunction(() => JSON.parse(document.querySelector("#field")?.dataset.visibleEdgeDepths || "[]").includes(2), { timeout: 5000 });
    } catch {
      failures.push(`${viewport.name}: the second zoom step must reveal pages connected to their sub-universe generation`);
    }
    const secondZoomDepths = await page.evaluate(() => JSON.parse(document.querySelector("#field")?.dataset.visibleEdgeDepths || "[]"));
    if (secondZoomDepths.includes(3)) failures.push(`${viewport.name}: the second zoom step must not reveal organism/resource descendants prematurely ${JSON.stringify(secondZoomDepths)}`);
    await page.locator("#zoomIn").click();
    try {
      await page.waitForFunction(() => JSON.parse(document.querySelector("#field")?.dataset.visibleEdgeDepths || "[]").includes(3), { timeout: 5000 });
    } catch {
      failures.push(`${viewport.name}: the third zoom step must reveal the next nested generation under its exact parent page`);
    }
    const thirdZoomDepths = await page.evaluate(() => JSON.parse(document.querySelector("#field")?.dataset.visibleEdgeDepths || "[]"));
    if (thirdZoomDepths.includes(4)) failures.push(`${viewport.name}: the third zoom step must not expose any deeper generation ${JSON.stringify(thirdZoomDepths)}`);

    // Deep exploration must not stop at the old overview-only 3.2x ceiling.
    for (let step = 0; step < 32; step++) await page.locator("#zoomIn").click();
    const deepZoomScale = await page.locator("#field").evaluate(el => Number(el.dataset.targetScale || 0));
    if (deepZoomScale <= 12) failures.push(`${viewport.name}: repeated zoom-in must reach deep Notion levels beyond 12x, got ${deepZoomScale}`);
    const deepZoomDepths = await page.locator("#field").evaluate(el => JSON.parse(el.dataset.visibleEdgeDepths || "[]"));
    if (!deepZoomDepths.includes(4)) failures.push(`${viewport.name}: deep zoom must expose the fourth documented generation instead of stopping at shallow levels ${JSON.stringify(deepZoomDepths)}`);

    // Return to the overview before asserting that a peripheral root label is clickable.
    // Deep zoom may legitimately move that root outside the current camera viewport.
    await page.locator("#reset").click();
    const clicked = await page.evaluate(() => {
      const canvas = document.querySelector("#field");
      const boxes = JSON.parse(canvas?.dataset.visibleNodeHitBoxes || "{}");
      const box = boxes.microbiology;
      if (!box) return false;
      const rect = canvas.getBoundingClientRect();
      return { x: rect.left + (box.left + box.right) / 2, y: rect.top + (box.top + box.bottom) / 2 };
    });
    if (!clicked) {
      failures.push(`${viewport.name}: the MICROBIO universe has no clickable overview label`);
    } else {
      await page.mouse.click(clicked.x, clicked.y);
      try {
        await page.waitForFunction(() => {
          const panel = document.querySelector("#selection");
          return !panel?.hidden && panel?.textContent?.includes("Microbiologie");
        }, { timeout: 5000 });
      const selectionTitleSize = await page.locator("#selection .selection-title").evaluate(el => Number.parseFloat(getComputedStyle(el).fontSize));
      if (selectionTitleSize < (viewport.width <= 700 ? 17 : 19)) {
        failures.push(`${viewport.name}: selected node title is too small (${selectionTitleSize}px)`);
      }
      } catch {
        failures.push(`${viewport.name}: clicking the MICROBIO label did not open its Notion selection panel`);
      }
    }

    await page.locator("#indexToggle").click();
    await page.locator("#pageSearch").fill("Microscopie");
    await page.waitForFunction(() => document.querySelectorAll("#pageIndexResults [data-node-id]").length > 0);
    const indexTypography = await page.locator("#pageIndexResults [data-node-id] strong").first().evaluate(el => Number.parseFloat(getComputedStyle(el).fontSize));
    if (indexTypography < (viewport.width <= 700 ? 13 : 14)) {
      failures.push(`${viewport.name}: searchable page titles must remain comfortably readable (font-size=${indexTypography}px)`);
    }
    const indexedTitle = await page.locator("#pageIndexResults [data-node-id] strong").first().textContent();
    await page.locator("#pageIndexResults [data-node-id]").first().click();
    await page.waitForFunction(title => document.querySelector("#selection")?.textContent?.includes(title), indexedTitle);
    await page.waitForFunction(() => document.querySelector("#pageIndex")?.hidden === true);
    await page.locator("#indexToggle").click();
    await page.locator("#pageSearch").fill("Applications mycologiques");
    await page.waitForFunction(() => document.querySelectorAll("#pageIndexResults [data-node-id]").length > 0);
    const mycologyBranchTitle = await page.locator("#pageIndexResults [data-node-id] strong").first().textContent();
    await page.locator("#pageIndexResults [data-node-id]").first().click();
    await page.waitForFunction(title => document.querySelector("#selection")?.textContent?.includes(title), mycologyBranchTitle);
    await page.waitForFunction(() => document.querySelector("#pageIndex")?.hidden === true);

    await page.screenshot({
      path: path.join(artifactDir, `public-explorer-${viewport.name}.png`),
      fullPage: false,
    });
    if (pageErrors.length) failures.push(`${viewport.name}: browser errors ${JSON.stringify(pageErrors)}`);
    if (failedRequests.some(request => request.url.startsWith(baseUrl))) {
      failures.push(`${viewport.name}: failed same-origin requests ${JSON.stringify(failedRequests)}`);
    }
    console.log(`✓ ${viewport.name}: ${JSON.stringify(metrics)}`);
    await context.close();
  }
} finally {
  await browser.close();
}

if (failures.length) {
  console.error("\nPublic explorer browser QA failed:");
  for (const failure of failures) console.error(" - " + failure);
  process.exitCode = 1;
} else {
  console.log("\nAll public explorer browser viewports passed.");
}
