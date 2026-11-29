import { chromium } from 'playwright';
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';

await mkdir('artifacts', { recursive: true });

const base = process.env.BALABS_EXPLORER_URL || 'http://127.0.0.1:8766/explorer-2d.html?lang=fr';
const browser = await chromium.launch({ headless: true });
const results = [];
try {
  for (const viewport of [{ name: 'desktop', width: 1440, height: 960 }, { name: 'mobile', width: 390, height: 844 }]) {
    const page = await browser.newPage({ viewport: { width: viewport.width, height: viewport.height }, isMobile: viewport.name === 'mobile', hasTouch: viewport.name === 'mobile' });
    const errors = [];
    const consoleErrors = [];
    const failedRequests = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('console', message => { if (message.type() === 'error') consoleErrors.push(message.text()); });
    page.on('requestfailed', request => failedRequests.push(request.url() + ' — ' + (request.failure()?.errorText || 'unknown')));
    await page.goto(base, { waitUntil: 'domcontentloaded' });
    try { await page.waitForFunction(() => document.querySelector('#loading')?.hidden === true, undefined, { timeout: 30000 }); } catch (error) { throw new Error('Explorer did not finish loading. ' + JSON.stringify({ errors, consoleErrors, failedRequests, loadingText: await page.locator('#loading').innerText().catch(() => '') }) + ' ' + error.message); }
    await page.locator('#field').waitFor({ state: 'visible' });
    await page.waitForFunction(() => document.querySelector('#field')?.dataset.renderer === 'pixijs-webgl', undefined, { timeout: 20000 });
    const canvasSize = await page.locator('#field').evaluate(el => ({ width: el.width, height: el.height, rect: el.getBoundingClientRect().toJSON(), stage: el.parentElement.getBoundingClientRect().toJSON() }));
    assert.ok(canvasSize.width > 0 && canvasSize.height > 0, 'Canvas must have a real drawing surface');
    assert.ok(canvasSize.rect.width >= canvasSize.stage.width * .98 && canvasSize.rect.height >= canvasSize.stage.height * .98, 'Pixi canvas must fill the actual stage instead of its intrinsic default size');
    assert.equal(await page.locator('#field').getAttribute('data-renderer'), 'pixijs-webgl', 'PixiJS WebGL renderer must initialize');
    const topology = await page.locator('#field').evaluate(el => ({
      universes: Number(el.dataset.universeCount || 0),
      nodes: Number(el.dataset.nodeCount || 0),
      edges: Number(el.dataset.edgeCount || 0),
      verifiedRelations: Number(el.dataset.verifiedRelations || 0),
      crossUniverseConnections: Number(el.dataset.crossUniverseConnections || 0),
      mycologyCoreConnections: Number(el.dataset.mycologyCoreConnections || 0)
    }));
    assert.equal(topology.universes, 9, 'The graph must show the mycology core plus eight scientific universes');
    assert.ok(topology.verifiedRelations >= 14, 'Cross-universe filaments must come from documented Notion relationships, not spatial proximity');
    assert.ok(topology.crossUniverseConnections >= 14, 'The overview must expose a connected evidence-backed universe network');
    assert.equal(topology.mycologyCoreConnections, 8, 'The mycology core must connect directly to each of the eight scientific universes');
    const mappedTree = await page.evaluate(async () => {
      const response = await fetch('./notion-universes.fr.json');
      const tree = await response.json();
      const nodes = [];
      const walk = list => (list || []).forEach(node => { nodes.push(node); walk(node.children); });
      walk(tree.domains);
      const ids = new Set(nodes.map(node => node.id));
      const relations = tree.domains.flatMap(domain => (domain.relations || []).map(relation => ({ source: domain.id, target: relation.target })));
      return {
        roots: tree.domains.map(node => ({ id: node.id, title: node.title, notionId: node.notionId, url: node.url })),
        nodes: nodes.length,
        unmapped: nodes.filter(node => !node.notionId || !node.url).map(node => node.title),
        uniquePages: new Set(nodes.map(node => node.notionId)).size,
        canonicalPages: nodes.length,
        nodeUrls: Object.fromEntries(nodes.map(node => [node.id, node.url])),
        relationCount: relations.length,
        missingRelationTargets: relations.filter(relation => !ids.has(relation.target)),
        mycologyTargets: relations.filter(relation => relation.source === 'myco').map(relation => relation.target)
      };
    });
    assert.deepEqual(mappedTree.roots.map(root => root.id), ['myco', 'microbiology', 'plants', 'soil', 'bioprocess', 'biomaterials', 'instrumentation', 'digital', 'physical'], 'The map must use the mycology core plus the eight scientific universes');
    assert.ok(mappedTree.roots.every(root => root.notionId && root.url), 'Every scientific root must link to its localized Notion page');
    assert.deepEqual(mappedTree.unmapped, [], 'Every mapped scientific node must have a canonical Notion destination');
    assert.equal(mappedTree.uniquePages, mappedTree.canonicalPages, 'Canonical Notion pages must not be duplicated');
    assert.equal(mappedTree.nodes, 87, 'The four-language scientific map is expected to contain 87 mapped Notion pages');
    assert.equal(mappedTree.relationCount, 14, 'The map must preserve all 14 documented relations');
    assert.deepEqual(mappedTree.missingRelationTargets, [], 'Every documented relation must resolve to a mapped node, including descendant targets');
    assert.deepEqual(mappedTree.mycologyTargets.sort(), ['biomaterials', 'bioprocess', 'digital', 'instrumentation', 'microbiology', 'physical', 'plants', 'soil'], 'Mycology must connect to all eight scientific universes');
    assert.ok(topology.nodes >= 87, 'Every language must expose the full verified Notion hierarchy, not a shallow subset');
    assert.ok(topology.nodes > topology.universes, 'The graph must expose nested branches, not only universe roots');
    assert.ok(topology.edges > topology.nodes / 2, 'The mycelium must include cross-links and branch connections');
    const localAnastomoses = Number(await page.locator('#field').getAttribute('data-local-anastomoses') || 0);
    assert.ok(localAnastomoses > 0, 'The graph must create spatially local anastomoses between separate parent branches');
    const initialUrl = page.url();
    const nav = page.locator('#accessibleNodes button');
    await page.waitForFunction(() => document.querySelectorAll('#accessibleNodes button').length >= 9);
    const visibleNodes = await nav.count();
    assert.ok(visibleNodes >= 9, 'The mycology core and all eight universe roots must be accessible');
    // A real point activation must preserve the explorer and open the exact
    // canonical Notion page in a separate tab. Use trusted Playwright clicks.
    const rootButton = nav.first();
    const rootNodeId = await rootButton.getAttribute('data-node-id');
    const rootExpectedUrl = mappedTree.nodeUrls[rootNodeId];
    await page.evaluate(() => {
      window.__openedNotionUrls = [];
      const nativeOpen = window.open.bind(window);
      window.open = (...args) => { window.__openedNotionUrls.push(args[0]); return nativeOpen(...args); };
    });
    await rootButton.focus();
    await rootButton.press('Enter');
    await page.waitForFunction(() => document.querySelector('#selection')?.textContent?.length > 0);
    assert.equal(await page.evaluate(() => window.__openedNotionUrls.length), 0, 'Single activation must select/focus only; it must not open Notion');
    await page.waitForFunction(() => document.querySelector('#selection')?.textContent?.length > 0);
    assert.equal(page.url(), initialUrl, 'Opening a Notion page must preserve the explorer in its original tab');
    const selectedRoot = await page.locator('#selection').innerText();
    const firstChild = page.locator('#accessibleNodes button[data-level="1"]').first();
    await firstChild.waitFor({ state: 'attached' });
    const childNodeId = await firstChild.getAttribute('data-node-id');
    const childExpectedUrl = mappedTree.nodeUrls[childNodeId];
    await firstChild.focus();
    await firstChild.press('Enter');
    await page.waitForFunction(() => document.querySelector('#selection')?.textContent?.length > 0);
    assert.equal(await page.evaluate(() => window.__openedNotionUrls.length), 0, 'Keyboard selection must not open Notion on first activation');

    // Regression: clicking the visible text label (not only its tiny node
    // anchor) must open the exact Notion resource. Black Pearl is the fixture.
    const blackPearl = await page.evaluate(async () => {
      const data = await (await fetch('./notion-universes.fr.json')).json();
      let result = null;
      const visit = (items, parent = null) => (items || []).forEach(node => {
        if (node.id === 'myco-black-pearl') result = { parentId: parent?.id || null, url: node.url, title: node.title };
        visit(node.children, node);
      });
      visit(data.domains);
      return result;
    });
    assert.ok(blackPearl?.parentId && blackPearl.url, 'Black Pearl must have a canonical parent and Notion URL');
    const leafButton = page.locator('#accessibleNodes button[data-node-id="myco-black-pearl"]');
    await leafButton.focus();
    await leafButton.press('Enter');
    await page.waitForFunction(() => document.querySelector('#selection')?.textContent?.includes('Black Pearl'));
    assert.equal(await page.evaluate(() => window.__openedNotionUrls.length), 0, 'Selecting Black Pearl by keyboard must not open Notion');
    await page.waitForFunction(id => {
      const boxes = JSON.parse(document.querySelector('#field')?.dataset.visibleNodeHitBoxes || '{}');
      return Boolean(boxes[id]);
    }, 'myco-black-pearl', { timeout: 15000 });
    const labelPoint = await page.locator('#field').evaluate(el => {
      const box = JSON.parse(el.dataset.visibleNodeHitBoxes || '{}')['myco-black-pearl'];
      const rect = el.getBoundingClientRect();
      return { x: rect.left + (box.left + box.right) / 2, y: rect.top + (box.top + box.bottom) / 2 };
    });
    await page.mouse.click(labelPoint.x, labelPoint.y);
    await page.waitForFunction(() => document.querySelector('#selection')?.textContent?.includes('Black Pearl'));
    assert.equal(await page.evaluate(() => window.__openedNotionUrls.length), 0, 'First click on Black Pearl must only select/focus it');
    await page.waitForTimeout(600); // allow the focus zoom to settle and expire the first-click gesture
    const focusedLabelPoint = await page.locator('#field').evaluate(el => {
      const box = JSON.parse(el.dataset.visibleNodeHitBoxes || '{}')['myco-black-pearl'];
      const rect = el.getBoundingClientRect();
      return { x: rect.left + (box.left + box.right) / 2, y: rect.top + (box.top + box.bottom) / 2 };
    });
    await page.mouse.dblclick(focusedLabelPoint.x, focusedLabelPoint.y, { delay: 80 });
    await page.waitForFunction(() => window.__openedNotionUrls?.length === 1);
    assert.equal(await page.evaluate(() => window.__openedNotionUrls[0]), blackPearl.url, 'Double-clicking the visible Black Pearl label must open its exact Notion page');
    await page.waitForFunction(root => document.querySelector('#selection')?.textContent !== root, selectedRoot);
    assert.equal(page.url(), initialUrl, 'Opening a child Notion page must stay inside the explorer scene');
    assert.ok(await page.locator('#crumbs button').count() >= 2, 'Breadcrumbs must expose the current hierarchy');
    await page.locator('#back').click();
    assert.equal(await page.locator('#selection .selection-title').textContent(), await firstChild.innerText(), 'Back must restore the previously selected branch as well as the camera');
    assert.equal(await page.locator('#back').isDisabled(), false, 'Back must retain earlier selections in the navigation history');
    await page.locator('#back').click();
    assert.equal(await page.locator('#selection').innerText(), selectedRoot, 'A second Back must restore the selected universe root');
    await page.locator('#back').click();
    assert.equal(await page.locator('#selection').innerText(), '', 'A third Back must return to the overview');
    assert.equal(await page.locator('#back').isDisabled(), true, 'Back must disable only when the full history is exhausted');
    const domainUrl = new URL(base);
    domainUrl.searchParams.set('domain', 'myco');
    domainUrl.searchParams.set('lang', 'fr');
    await page.goto(domainUrl.toString(), { waitUntil: 'domcontentloaded' });
    await page.waitForFunction(() => document.querySelector('#loading')?.hidden === true, undefined, { timeout: 30000 });
    await page.waitForFunction(() => document.querySelector('#selection .selection-title')?.textContent === 'MYCOLOGIE');
    assert.equal(await page.locator('#selection .selection-title').textContent(), 'MYCOLOGIE', 'Direct domain URL must focus the requested universe');
    assert.equal(page.url(), domainUrl.toString(), 'Direct domain entry must remain inside the same explorer route');
    await page.locator('#zoomIn').click();
    assert.ok(await page.locator('#field').isVisible(), 'Canvas remains in the same scene after zoom');
    for (const language of ['en', 'ar', 'pt', 'fr']) {
      await page.locator('#language').selectOption(language);
      try { await page.waitForFunction(() => document.querySelector('#loading')?.hidden === true, undefined, { timeout: 30000 }); } catch (error) { throw new Error(`The ${language} tree did not finish loading: ${await page.locator('#loading p').innerText().catch(() => 'no diagnostic')}; ${JSON.stringify({ errors, consoleErrors, failedRequests })}; ${error.message}`); }
      assert.equal(await page.locator('#loading').isHidden(), true, `The ${language} tree must reload successfully: ${await page.locator('#loading p').innerText().catch(() => 'no diagnostic')}`);
      await page.waitForFunction(() => document.querySelectorAll('#accessibleNodes button').length >= 8);
      assert.equal(await page.locator('#language').inputValue(), language);
      const languageNodeCount = Number(await page.locator('#field').getAttribute('data-node-count') || 0);
      assert.ok(languageNodeCount >= 87, `The ${language} tree must retain at least 87 mapped Notion nodes (got ${languageNodeCount})`);
    }
    assert.deepEqual(errors, [], 'No uncaught browser errors');
    assert.deepEqual(consoleErrors, [], 'No browser console errors');
    assert.deepEqual(failedRequests, [], 'No failed network requests');
    await page.screenshot({ path: `artifacts/explorer-2d-${viewport.name}.png`, fullPage: false });
    results.push({ viewport: viewport.name, canvas: [canvasSize.width, canvasSize.height], accessibleNodes: visibleNodes, languages: 'FR/EN/AR/PT', selectionStaysInScene: true, renderer: 'PixiJS WebGL', browserErrors: errors.length });
    await page.close();
  }
  console.log(JSON.stringify({ explorer2d: 'PASS', results }, null, 2));
} finally {
  await browser.close();
}
