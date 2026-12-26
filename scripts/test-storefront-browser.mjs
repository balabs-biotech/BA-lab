import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = process.env.BALABS_STORE_URL || "http://127.0.0.1:8767/store/index.html";
const browser = await chromium.launch({ headless: true });
const page = await browser.newPage({ viewport: { width: 1440, height: 1000 }, reducedMotion: "no-preference" });
const pageErrors = [];
page.on("pageerror", error => pageErrors.push(error.message));

try {
  await page.addInitScript(() => localStorage.setItem("balabs-privacy-notice-v1", "acknowledged"));
  await page.addInitScript(() => { HTMLMediaElement.prototype.play = () => Promise.resolve(); });
  await page.goto(base, { waitUntil: "networkidle" });
  const assetVersions = await page.locator('link[rel="stylesheet"][href*="store.css"],script[src*="store.js"]').evaluateAll(nodes =>
    Object.fromEntries(nodes.map(node => {
      const url = new URL(node.href || node.src);
      return [node.tagName.toLowerCase(), url.searchParams.get("v")];
    }))
  );
  assert.ok(assetVersions.link && assetVersions.script, "Store CSS and JavaScript must both be versioned");
  assert.equal(assetVersions.script, assetVersions.link, "Store CSS and JavaScript cache versions must stay synchronized");
  assert.equal(await page.locator("#biologicalIntro").count(), 0, "The obsolete biological intro must be removed");
  assert.equal(await page.locator(".orbit-core").count(), 0, "The obsolete BA-in-a-sphere motif must be removed");
  assert.equal(await page.locator(".brand-mark-tile").count(), 0, "The ivory-backed logo tile must not appear in the Store");
  assert.equal(await page.locator(".store-header .store-brand-logo").getAttribute("src"), "../brand-assets/bal-logo-dark.png?v=6", "Store header must use the official wordmark on navy");
  const transitionLink = page.locator('.store-nav a[data-bal-transition="explorer"]').first();
  await transitionLink.evaluate(el => { el.href = "#catalogue"; });
  await transitionLink.click();
  await page.locator("#balSpaceTransition").waitFor({ state: "visible" });
  assert.ok(await page.locator(".bal-space-transition__video").count(), "Store navigation must use the official BAL transition video");
  assert.equal(await page.locator(".bal-space-transition__video").getAttribute("src"), "../brand-assets/Animation%20BAL%20v2/BAL-intro-motion-v2-1080p.mp4", "The transition must play the uploaded BAL animation, not the obsolete intro");
  const transitionVideoWidth = await page.locator(".bal-space-transition__video").evaluate(el => el.getBoundingClientRect().width);
  assert.ok(transitionVideoWidth <= 920 && transitionVideoWidth < 1440 * .8, "The transition video must be visually restrained, not full-screen zoomed");
  await page.locator(".bal-space-transition__skip").click();
  await page.waitForURL("**/store/index.html#catalogue");
  const galleryCards = page.locator("#productGrid .product-card");
  assert.equal(await page.locator("#productGrid").getAttribute("data-spatial-gallery"), "true", "Catalogue must expose the spatial 3D gallery");
  assert.equal(await page.locator("#productGrid").evaluate(el => ["auto", "scroll"].includes(getComputedStyle(el).overflowX)), true, "Gallery must scroll horizontally");
  const metrics=await page.locator("#productGrid").evaluate(el=>({sw:el.scrollWidth,cw:el.clientWidth,first:el.firstElementChild.getBoundingClientRect(),track:el.getBoundingClientRect()}));
  assert.ok(metrics.sw>metrics.cw*2,"The complete gallery must remain horizontally reachable");
  assert.ok(Math.abs((metrics.first.left+metrics.first.width/2)-(metrics.track.left+metrics.track.width/2))<3,"The first specimen card must be centered in the viewport");
  await page.locator("#productGrid").evaluate(el=>{el.scrollLeft=el.scrollWidth});
  await page.waitForTimeout(100);
  const end=await page.locator("#productGrid .product-card").last().evaluate(el=>({r:el.getBoundingClientRect(),t:el.parentElement.getBoundingClientRect()}));
  assert.ok(end.r.right<=end.t.right+2&&end.r.left>=end.t.left-2,"The final specimen card must be reachable without clipping");
  await page.locator("#productGrid").evaluate(el=>{el.scrollLeft=0});
  const galleryRuntime = await page.locator("#productGrid").evaluate(async track => {
    const cards = [...track.querySelectorAll(".product-card")];
    const activeCount = () => cards.filter(card => card.classList.contains("is-gallery-active")).length;
    let maxActive = activeCount();
    for (let cycle = 0; cycle < 4; cycle++) {
      track.scrollLeft = 0;
      await new Promise(requestAnimationFrame);
      for (let left = 0; left <= track.scrollWidth - track.clientWidth; left += Math.max(160, track.clientWidth * .65)) {
        track.scrollLeft = Math.min(left, track.scrollWidth - track.clientWidth);
        track.dispatchEvent(new Event("scroll"));
        await new Promise(requestAnimationFrame);
        maxActive = Math.max(maxActive, activeCount());
      }
    }
    const offscreenWillChange = cards.filter(card =>
      !card.classList.contains("is-gallery-active") && getComputedStyle(card).willChange !== "auto"
    ).length;
    track.scrollLeft = 0;
    return { cards: cards.length, maxActive, offscreenWillChange };
  });
  assert.equal(galleryRuntime.cards, await galleryCards.count(), "Gallery stress test must cover every product card");
  assert.ok(galleryRuntime.maxActive <= 9, "Only nearby gallery cards may be promoted during scroll; promoting the full catalogue overloads mobile compositing");
  assert.equal(galleryRuntime.offscreenWillChange, 0, "Offscreen gallery cards must not reserve GPU layers with will-change");
  const activeLayerMismatch = await page.locator("#productGrid .product-card.is-gallery-active").evaluateAll(cards =>
    cards.filter(card => getComputedStyle(card).willChange !== "transform, opacity").length
  );
  assert.equal(activeLayerMismatch, 0, "Only nearby active cards should receive compositor promotion");
  const wheelBoundary = await page.locator("#productGrid").evaluate(track => {
    track.scrollLeft = track.scrollWidth;
    const event = new WheelEvent("wheel", { deltaY: 420, bubbles: true, cancelable: true });
    track.dispatchEvent(event);
    return { prevented: event.defaultPrevented, atEnd: track.scrollLeft >= track.scrollWidth - track.clientWidth - 1 };
  });
  assert.equal(wheelBoundary.atEnd, true, "Boundary regression must start at the final gallery position");
  assert.equal(wheelBoundary.prevented, false, "A vertical wheel gesture at the horizontal gallery boundary must scroll the page instead of being trapped");
  await page.setViewportSize({ width: 390, height: 844 });
  const mobileGallery = await page.locator("#productGrid").evaluate(async track => {
    track.scrollLeft = 0;
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    const first = track.firstElementChild;
    return {
      scrollWidth: track.scrollWidth,
      clientWidth: track.clientWidth,
      centerOffset: Math.abs(first.offsetLeft + first.offsetWidth / 2 - track.clientWidth / 2)
    };
  });
  assert.ok(mobileGallery.scrollWidth > mobileGallery.clientWidth * 2, "Mobile gallery must remain horizontally scrollable");
  assert.ok(mobileGallery.centerOffset < 3, "The first product must be optically centered on mobile");
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.locator("#productGrid").evaluate(el => { el.scrollLeft = 0; });
  for(const [family,selector] of [["organism",".petri-dish"],["liquid",".culture-bottle"],["agar",".petri-stack"]]){
   const m=await page.locator('#productGrid .product-card[data-gallery-family="'+family+'"]').first().locator(selector).evaluate(el=>{const r=el.getBoundingClientRect(),v=el.closest(".specimen-view").getBoundingClientRect();return{dx:Math.abs(r.left+r.width/2-v.left-v.width/2),ratio:r.width/v.width}});
   assert.ok(m.dx<5,family+" specimen must be centered (offset "+m.dx.toFixed(2)+"px)");assert.ok(m.ratio>.34,family+" specimen must have sufficient viewport scale");
  }

  assert.ok(await page.locator("#productGrid .organism-sculpture").count() > 0, "Organisms must use illustrated 3D sculptures rather than photos");
  assert.ok(await galleryCards.count() > 0, "The public catalogue must render product cards");
  const organismCards = page.locator('#productGrid .product-card[data-gallery-family="organism"]');
  const liquidCards = page.locator('#productGrid .product-card[data-gallery-family="liquid"]');
  const agarCards = page.locator('#productGrid .product-card[data-gallery-family="agar"]');
  assert.ok(await organismCards.count() > 0 && await liquidCards.count() > 0 && await agarCards.count() > 0, "All three specimen families must be represented");
  assert.equal(await organismCards.first().locator(".petri-dish").count(), 1, "Organisms must be displayed inside one 3D Petri dish");
  assert.equal(await organismCards.first().locator(".organism-sculpture").count(), 1, "Organism Petri dishes must contain a sculpted organism");
  assert.equal(await liquidCards.first().locator(".culture-bottle").count(), 1, "Liquid cultures must use a 3D bottle");
  assert.equal(await liquidCards.first().locator(".petri-dish").count(), 0, "Liquid cultures must not be shown in Petri dishes");
  assert.equal(await agarCards.first().locator(".petri-stack").count(), 1, "Agar must be displayed as a stack of Petri dishes");
  assert.equal(await agarCards.first().locator(".petri-layer").count(), 3, "Agar stack must visibly contain three Petri dishes");
  const rendererAsset = await page.request.get(new URL("./specimen-renderer.js", page.url()).href);
  assert.equal(rendererAsset.status(), 200, "The shared WebGL specimen renderer must be served with the Store");
  const rendererSource = await rendererAsset.text();
  for (const token of ["WebGLRenderer", "MeshPhysicalMaterial", "LatheGeometry", "TubeGeometry"]) {
    assert.ok(rendererSource.includes(token), "The specimen renderer must implement physical 3D geometry: " + token);
  }
  await page.waitForTimeout(700);
  const specimenCanvasCount = await page.locator("#productGrid canvas.specimen-webgl").count();
  assert.ok(specimenCanvasCount <= 1, "The catalogue must reuse one WebGL canvas instead of creating one context per product");
  if (specimenCanvasCount === 1) {
    assert.equal(await page.locator("#productGrid .specimen-view.has-webgl").count(), 1, "Only the focused specimen view may hide its static fallback");
    await page.locator("#productGrid").evaluate(track => { track.scrollLeft = track.scrollWidth; track.dispatchEvent(new Event("scroll")); });
    await page.waitForTimeout(180);
    assert.equal(await page.locator("#productGrid canvas.specimen-webgl").count(), 1, "The shared WebGL canvas must survive a full gallery traversal");
    assert.equal(await page.locator("#productGrid .specimen-view.has-webgl").count(), 1, "The WebGL canvas must leave the previous card's fallback visible");
  }

  for (const family of ["agar", "organism", "liquid"]) {
    assert.equal(await page.locator('.filter-button[data-filter="' + family + '"]').count(), 1, "The museum gallery must expose the " + family + " collection");
  }
  await page.locator('.filter-button[data-filter="organism"]').click();
  assert.ok(await galleryCards.count() > 0, "The organism collection must contain catalogue entries");
  assert.equal(await galleryCards.evaluateAll(cards => cards.every(card => card.dataset.galleryFamily === "organism")), true, "The organism collection must not mix in agar or liquid products");
  await page.waitForFunction(() => document.querySelectorAll("#productGrid .product-card.is-gallery-active").length > 0);
  assert.ok(await page.locator("#productGrid .product-card.is-gallery-active").count() <= 9, "Filtered catalogue cards must rejoin the bounded active rendering set");
  await page.locator('.filter-button[data-filter="all"]').click();
  const firstProductCard = page.locator("#productGrid .product-card").first();
  await firstProductCard.locator("[data-details]").click();
  await page.locator("#productDetailModal.is-open").waitFor();
  assert.equal(await page.locator("#productDetailModal").getAttribute("aria-hidden"), "false", "Product details must be exposed as an accessible dialog");
  assert.ok((await page.locator("#productDetailTitle").textContent()).trim(), "Product detail dialog must show the product title");
  assert.ok((await page.locator("#productDetailCode").textContent()).trim(), "Product detail dialog must show its catalogue reference");
  await page.locator("#productDetailAdd").click();
  assert.equal(await page.locator("#cartCount").textContent(), "1", "Adding from product details must update the cart");
  await page.keyboard.press("Escape");
  assert.equal(await page.locator("#productDetailModal").getAttribute("aria-hidden"), "true", "Escape must close product details");
  assert.equal(await page.evaluate(() => document.activeElement?.hasAttribute("data-details")), true, "Closing product details must restore focus to its opener");
  await page.locator("#productGrid .product-card").filter({ hasText: "LC GRAIN" }).locator("[data-details]").evaluate(button => button.click());
  await page.locator("#productDetailModal.is-open").waitFor();
  assert.equal(await page.locator("#productDetailAdd").isDisabled(), true, "Unavailable products must not be addable from their details");
  await page.locator("#productDetailClose").click();
  assert.equal(await page.locator("#productDetailModal").getAttribute("aria-hidden"), "true", "Close control must dismiss product details");
  await page.locator("#productGrid .add-product").first().evaluate(button => button.click());
  await page.waitForFunction(() => document.querySelector("#cartCount")?.textContent?.trim() === "2");
  await page.locator("#cartOpen").click();
  await page.locator("#cartItems .cart-line").first().waitFor();
  assert.equal(await page.locator("#cartDrawer").getAttribute("aria-hidden"), "false", "Opening the cart must expose its dialog to assistive technology");
  assert.equal(await page.locator("#cartDrawer").getAttribute("aria-modal"), "true", "Open cart must be modal");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "cartClose", "Opening the cart must move keyboard focus into the drawer");
  await page.keyboard.press("Shift+Tab");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "requestQuote", "Shift+Tab from the first cart control must wrap to the last");
  await page.keyboard.press("Tab");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "cartClose", "Tab from the last cart control must wrap to the first");
  await page.keyboard.press("Escape");
  assert.equal(await page.locator("#cartDrawer").getAttribute("aria-hidden"), "true", "Escape must close the cart dialog");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "cartOpen", "Closing the cart must restore focus to its opener");
  await page.locator("#cartOpen").click();
  await page.locator("#cartItems .cart-line").first().waitFor();
  await page.locator("#requestQuote").click();
  await page.locator("#requestModal.is-open").waitFor();
  assert.equal(await page.locator("#requestModal").getAttribute("aria-hidden"), "false", "Opening the request dialog must expose it to assistive technology");
  await page.waitForFunction(() => document.activeElement?.id === "requestClose");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "requestClose", "Opening the request dialog must move focus to its close control");
  await page.keyboard.press("Shift+Tab");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "copyRequest", "Shift+Tab from the first request control must wrap to the last");
  await page.keyboard.press("Tab");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "requestClose", "Tab from the last request control must wrap to the first");
  await page.keyboard.press("Escape");
  assert.equal(await page.locator("#requestModal").getAttribute("aria-hidden"), "true", "Escape must close the request dialog");
  assert.equal(await page.evaluate(() => document.activeElement?.id), "cartOpen", "Closing the request dialog must restore focus to a visible opener");
  await page.locator("#cartOpen").click();
  await page.locator("#cartItems .cart-line").first().waitFor();
  await page.locator("#requestQuote").click();
  await page.locator("#requestModal.is-open").waitFor();
  await page.waitForFunction(() => {
    const panel = document.querySelector("#requestModal .request-panel");
    return panel && Number.parseFloat(getComputedStyle(panel).opacity) >= 0.99;
  });
  await page.waitForFunction(() => Boolean(document.querySelector("#requestSummary")?.textContent?.trim()));
  const summaryState = await page.locator("#requestSummary").evaluate(el => ({ text: el.textContent.trim(), display: getComputedStyle(el).display, visibility: getComputedStyle(el).visibility, rect: el.getBoundingClientRect().toJSON() }));
  assert.ok(summaryState.text, "Selected product must appear in the request summary");
  assert.notEqual(summaryState.display, "none", "Request summary must not be display-hidden");
  assert.notEqual(summaryState.visibility, "hidden", "Request summary must be visible");
  assert.ok(summaryState.rect.width > 0 && summaryState.rect.height > 0, "Request summary must occupy visible space");

  const desktopColumns = await page.locator(".request-layout").evaluate(el =>
    getComputedStyle(el).gridTemplateColumns.trim().split(/\s+/).length
  );
  assert.equal(desktopColumns, 2, "Desktop request workspace must use two columns");

  assert.equal(await page.locator("#submitOrder").isDisabled(), true, "Public submission must remain disabled");
  await page.locator("#languageSelect").selectOption("en");
  const selectionHeading = page.locator('[data-i18n="selectionHeading"]');
  assert.equal(await selectionHeading.isVisible(), true, "Selection heading must remain visible after language change");
  assert.match(await selectionHeading.textContent(), /YOUR SELECTION/);

  await page.setViewportSize({ width: 390, height: 844 });
  const mobileColumns = await page.locator(".request-layout").evaluate(el =>
    getComputedStyle(el).gridTemplateColumns.trim().split(/\s+/).length
  );
  assert.equal(mobileColumns, 1, "Mobile request workspace must stack into one column");

  await page.locator("#languageSelect").selectOption("ar");
  assert.equal(await page.locator("html").getAttribute("dir"), "rtl", "Arabic locale must enable RTL direction");
  const rtlGallery = await page.locator("#productGrid").evaluate(track => {
    track.scrollLeft = 0;
    const trackDirection = getComputedStyle(track).direction;
    const cardDirection = getComputedStyle(track.firstElementChild).direction;
    track.scrollLeft = track.clientWidth;
    return { trackDirection, cardDirection, scrollLeft: track.scrollLeft };
  });
  assert.equal(rtlGallery.trackDirection, "ltr", "RTL gallery must keep a stable left-to-right scroll coordinate system");
  assert.equal(rtlGallery.cardDirection, "rtl", "Arabic product cards must retain right-to-left content flow");
  assert.ok(rtlGallery.scrollLeft > 0, "Arabic gallery must remain horizontally scrollable");
  await page.locator("#productGrid").evaluate(track => { track.scrollLeft = 0; });
  const validCode = await page.locator("#productGrid .add-product").first().getAttribute("data-add");
  const secondCode = await page.locator("#productGrid .add-product").nth(1).getAttribute("data-add");
  await page.evaluate(({ validCode, secondCode }) => {
    localStorage.setItem("balabs-store-cart", JSON.stringify({ [validCode]: "2", [secondCode]: 101, "UNLISTED-CODE": 7 }));
  }, { validCode, secondCode });
  await page.reload({ waitUntil: "networkidle" });
  assert.equal(await page.locator("#cartCount").textContent(), "2", "Reload must retain only valid cart entries with quantities from 1 to 100");
  assert.equal(await page.locator("#cartItems .quantity-control span").count(), 1, "Only the sanitized cart entry must render");
  await page.locator("#cartOpen").click();
  assert.equal(await page.locator("#cartItems .quantity-control span").first().textContent(), "2", "Persisted numeric-string quantities must be normalized to integers");
  assert.deepEqual(pageErrors, [], "Storefront must not raise uncaught browser errors");
  const reducedMotionPage = await browser.newPage({ reducedMotion: "reduce" });
  await reducedMotionPage.addInitScript(() => localStorage.setItem("balabs-privacy-notice-v1", "acknowledged"));
  await reducedMotionPage.goto(base, { waitUntil: "networkidle" });
  assert.equal(await reducedMotionPage.locator("#biologicalIntro").count(), 0, "The obsolete intro must not exist even when reduced motion is preferred");
  await reducedMotionPage.close();
  const unconfiguredPage = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  await unconfiguredPage.addInitScript(() => localStorage.setItem("balabs-privacy-notice-v1", "acknowledged"));
  await unconfiguredPage.route("**/store.js**", async route => {
    const response = await route.fetch();
    const source = (await response.text()).replace("const STORE_ORDER_ENABLED=false;", "const STORE_ORDER_ENABLED=true;");
    await route.fulfill({ response, body: source });
  });
  await unconfiguredPage.goto(base, { waitUntil: "networkidle" });
  assert.equal(await unconfiguredPage.locator("#submitOrder").isDisabled(), true, "Order submission must remain disabled when the Turnstile site key is missing");
  await unconfiguredPage.locator("#productGrid .add-product").first().evaluate(button => button.click());
  await unconfiguredPage.locator("#cartOpen").click();
  await unconfiguredPage.locator("#requestQuote").click();
  await unconfiguredPage.locator("#requestModal.is-open").waitFor();
  assert.match(await unconfiguredPage.locator(".request-description").textContent(), /pas encore activé/i, "Missing Turnstile configuration must not display active-intake privacy copy");
  assert.match(await unconfiguredPage.locator("[data-i18n=integrationNote]").textContent(), /coordonnées personnelles.*ni envoyées ni enregistrées/i, "Missing Turnstile configuration must preserve the no-transmission disclosure");
  assert.match(await unconfiguredPage.locator("#orderStatus").textContent(), /non activé/i, "Missing Turnstile configuration must display the inactive status");
  assert.equal(await unconfiguredPage.locator("#turnstileWidget").isVisible(), false, "Turnstile must not render without its public site key");
  await unconfiguredPage.close();
  const turnstilePage = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  await turnstilePage.addInitScript(() => {
    window.turnstile = {
      render(mount, options) {
        window.__turnstileState = {
          visibleAtRender: mount.closest("#requestModal")?.classList.contains("is-open") === true,
          options
        };
        return "mock-turnstile-widget";
      },
      reset() { window.__turnstileReset = true; }
    };
  });
  await turnstilePage.addInitScript(() => localStorage.setItem("balabs-privacy-notice-v1", "acknowledged"));
  await turnstilePage.route("**/store.js**", async route => {
    const response = await route.fetch();
    let source = await response.text();
    source = source.replace("const STORE_ORDER_ENABLED=false;", "const STORE_ORDER_ENABLED=true;");
    source = source.replace("const TURNSTILE_SITE_KEY='';", "const TURNSTILE_SITE_KEY='test-site-key';");
    await route.fulfill({ response, body: source });
  });
  await turnstilePage.goto(base, { waitUntil: "networkidle" });
  if (await turnstilePage.locator("#consentNotice").isVisible()) await turnstilePage.locator("#consentAcknowledge").click();
  assert.equal(await turnstilePage.locator("#submitOrder").isDisabled(), true, "Order submission must start disabled until Turnstile validates");
  await turnstilePage.locator("#productGrid .add-product").first().evaluate(button => button.click());
  await turnstilePage.waitForFunction(() => document.querySelector("#cartCount")?.textContent?.trim() === "1");
  await turnstilePage.locator("#cartOpen").click();
  await turnstilePage.locator("#cartItems .cart-line").first().waitFor();
  await turnstilePage.locator("#drawerBottom").waitFor({ state: "visible" });
  await turnstilePage.locator("#requestQuote").click();
  await turnstilePage.locator("#requestModal.is-open").waitFor();
  assert.match(await turnstilePage.locator(".request-description").textContent(), /connexion sécurisée/i, "Enabled intake must explain that submitted contact details are transmitted securely");
  assert.match(await turnstilePage.locator("[data-i18n=integrationNote]").textContent(), /transmises de façon sécurisée/i, "Enabled intake must not claim contact details are never sent");
  assert.match(await turnstilePage.locator("#orderStatus").textContent(), /contrôle anti-robot/i, "Enabled intake must not display the inactive-submission status");
  await turnstilePage.waitForFunction(() => Boolean(window.__turnstileState));
  assert.equal(await turnstilePage.evaluate(() => window.__turnstileState.visibleAtRender), true, "Turnstile must render only after the request dialog is visible");
  await turnstilePage.evaluate(() => window.__turnstileState.options.callback("mock-valid-token"));
  assert.equal(await turnstilePage.locator("#submitOrder").isDisabled(), false, "A valid Turnstile token must enable submission");
  await turnstilePage.locator("#requestClose").click();
  assert.equal(await turnstilePage.evaluate(() => window.__turnstileReset === true), true, "Closing the request dialog must reset the Turnstile widget");
  await turnstilePage.locator("#cartOpen").click();
  await turnstilePage.locator("#requestQuote").click();
  await turnstilePage.locator("#requestModal.is-open").waitFor();
  assert.equal(await turnstilePage.locator("#submitOrder").isDisabled(), true, "Reopening the request dialog must require a fresh Turnstile token");
  await turnstilePage.evaluate(() => window.__turnstileState.options["expired-callback"]());
  assert.equal(await turnstilePage.locator("#submitOrder").isDisabled(), true, "An expired Turnstile token must disable submission");
  await turnstilePage.evaluate(() => window.__turnstileState.options.callback("mock-valid-token"));
  await turnstilePage.evaluate(() => window.__turnstileState.options["error-callback"]());
  assert.equal(await turnstilePage.locator("#submitOrder").isDisabled(), true, "A Turnstile error must disable submission");
  assert.equal(await turnstilePage.locator("#orderStatus").textContent(), "Le contrôle anti-robot est indisponible. Réessayez plus tard.", "Turnstile errors must show localized unavailable feedback");
  await turnstilePage.close();
  console.log("Storefront browser smoke passed: cart, request summary, desktop/mobile layout, language switching and disabled intake.");
} finally {
  await browser.close();
}
