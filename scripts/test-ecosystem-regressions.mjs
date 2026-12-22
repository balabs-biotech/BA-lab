import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const entryHtml = readFileSync('index.html', 'utf8');
const html = readFileSync('ecosystem/index.html', 'utf8');
const previewHtml = readFileSync('ecosystem-preview/legacy-3d-preview.html', 'utf8');
const previewExplorerHtml = readFileSync('ecosystem-preview/index.html', 'utf8');
const previewExplorerJs = readFileSync('ecosystem-preview/explorer-2d.js', 'utf8');
const sharedPixiJs = readFileSync('ecosystem-core/explorer-2d-pixi.js', 'utf8');
const publicPixiJs = readFileSync('ecosystem/explorer-2d-pixi.js', 'utf8');
const sharedNetworkJs = readFileSync('ecosystem-core/explorer-2d-network.js', 'utf8');
const publicExplorerJs = readFileSync('ecosystem/explorer-2d.js', 'utf8');

assert.ok(publicExplorerJs.includes('selection-dock') && publicExplorerJs.includes('selection-open-link'), 'Selecting a 2D node must render a compact selection dock with its direct resource action');
assert.ok(publicExplorerJs.includes('selected.data.url') && publicExplorerJs.includes('https:'), 'The selection action must use the verified Notion URL carried by the selected manifest node');
assert.ok(publicExplorerJs.includes('function activateNode(n){if(!n)return;focusNode(n);}'), 'Selecting a visible 2D point must focus it without navigating away');
assert.ok(publicExplorerJs.includes('function pointerUp(e)') && publicExplorerJs.includes('canvas.addEventListener("pointerup",pointerUp)') && publicExplorerJs.includes('if(n)activateNode(n)'), 'Canvas navigation must open the selected canonical Notion destination on a single click');
assert.ok(!html.includes('#selection{position:absolute!important;width:1px!important'), 'The public explorer must not clip the selected-node dock out of view');

const engine = readFileSync('ecosystem/engine-v2.js', 'utf8');
const previewEngine = readFileSync('ecosystem-preview/engine-v2.js', 'utf8');
const expectedDomains = ['bio', 'myco', 'soil', 'lab', 'products', 'iot', 'work', 'learn'];
assert.ok(previewExplorerHtml.includes('id="field"') && previewExplorerHtml.includes('pixi.js@8.23.0'), 'Preview entry must mount the PixiJS 2D canvas, not the retired 3D scene');
assert.ok(previewExplorerHtml.includes('./explorer-2d.js?v=pixijs-2') && !previewExplorerHtml.includes('engine-v2.js'), 'Preview entry must load Vernpixi 2D and never load the 3D engine');
assert.ok(previewExplorerJs.includes('createPixiRenderer') && previewExplorerJs.includes('fetch("./notion-tree."+lang+".json"'), 'Preview Vernpixi must render from the active-language Notion tree');
assert.ok(previewExplorerJs.includes('../ecosystem-core/explorer-2d-pixi.js') && previewExplorerJs.includes('../ecosystem-core/explorer-2d-network.js'), 'Academy must import the common renderer and graph geometry');
assert.ok(sharedPixiJs.includes('pixijs-webgl') && sharedPixiJs.includes('filaments'), 'Shared Vernpixi renderer must draw the biological filament network');
assert.ok(sharedNetworkJs.includes('createVernpixiNetwork') && sharedNetworkJs.includes('const anchors='), 'Shared Vernpixi graph builder must own the eight organic anchors and branching geometry');
assert.ok(html.includes('id="inlineExplorer"') && html.includes('id="field"') && /src="\.\/explorer-2d\.js\?v=[^"]+"/.test(html), 'Public homepage must mount a versioned Vernpixi 2D script directly inside the existing universe section');
assert.ok(publicExplorerJs.includes('createPixiRenderer') && publicExplorerJs.includes('balabs:focus-domain'), 'Embedded public Vernpixi must support in-page universe focus');
assert.ok(html.includes('id="indexToggle"') && html.includes('id="pageIndexResults"'), 'Embedded public explorer must expose the searchable Notion page index');
assert.ok(publicExplorerJs.includes('if(indexToggle)indexToggle.onclick') && publicExplorerJs.includes('if(pageSearch)pageSearch.oninput'), 'The page index must remain optional for other explorer embeds without those controls');
assert.ok(publicExplorerJs.includes('./explorer-2d-pixi.js') && publicExplorerJs.includes('./explorer-2d-graph.js'), 'Public explorer must use its shared Pixi renderer adapter and Notion-specific mycology graph adapter');
assert.ok(publicPixiJs.includes('createSharedPixiRenderer') && publicPixiJs.includes('lineWidths: PUBLIC_LINE_WIDTHS') && publicPixiJs.includes('maxOverviewEdgeDepth: 1') && publicPixiJs.includes('overviewRevealScale: 1.18') && publicPixiJs.includes('maxOverviewCrossEdgeScale: 1.18') && publicPixiJs.includes('minOverviewEdgeAlpha: 0.10') && publicPixiJs.includes('overviewLineAlphaScale: 1.35'), 'Public overview must keep only the primary conduit visible, defer cross-universe relations until zoom or selection, and avoid forced branch opacity');
assert.ok(sharedPixiJs.includes('lineWidths.primary') && sharedPixiJs.includes('lineWidths.hub') && sharedPixiJs.includes('lineWidths.generation(generation)'), 'Shared biological renderer must draw distinct primary, hub and descending generation filaments');
assert.ok(sharedPixiJs.includes('showOverviewSecondaryTendrils') && sharedPixiJs.includes('(scale>=overviewRevealScale||showOverviewSecondaryTendrils)'), 'Secondary biological tendrils must be suppressible in the global overview while remaining available at detail zoom');
assert.ok(publicPixiJs.includes('showOverviewSecondaryTendrils: false'), 'The public overview must suppress decorative secondary tendrils');
assert.ok(sharedPixiJs.includes('straightenOverviewHierarchy&&scale<overviewRevealScale&&!e.anastomosis'), 'All non-anastomosis relations must use geometric straight links in the overview');
assert.ok(publicPixiJs.includes('routeCrossRelationsAlongRing: false'), 'The public overview must not bend cross-universe links into concentric arcs');
assert.ok(publicPixiJs.includes('routeRootRelationsAlongRing: false'), 'The public overview must not route root-to-root links around the perimeter');
assert.doesNotMatch(publicPixiJs, /drawnArms|upper-left|upper-right/, 'Public renderer must not retain legacy three-arm geometry; shared advancing branch points are part of the new biological model');
assert.equal(publicPixiJs.includes('const count=depth===1?4:depth===2?3:2'), false, 'Public renderer must not draw synthetic branches without graph data');
assert.ok(publicExplorerJs.includes('createPublicMycologyNetwork(tree,{...HUB[lang],children:mycologyChildren},{layout})'), 'Public explorer must build the mycology hub, its localized Notion subpages and eight independent universes from the localized manifest');
assert.ok(!html.includes('id="open2DExplorer"') && !html.includes("location.href='./explorer-2d.html?domain='"), 'Public homepage must not require a separate click-through page to enter the 2D engine');


const expectedExplorerDomains = ['microbiology','plants','ecology','bioprocesses','biomaterials','instrumentation','digital','physical'];
const languageTrees = Object.fromEntries(['fr','en','ar','pt'].map(language => [
  language,
  JSON.parse(readFileSync('ecosystem/notion-tree.' + language + '.json', 'utf8')),
]));
const expectedRootIds = {
  fr: ['41f73152f171818ea68cf2ed99aa3706','41f73152f1718161af13d1fbe52250de','41f73152f171819f9b7acbd64ccf4a3e','41f73152f1718108ac67e06204a60c7f','41f73152f1718117a38df4afe2d4fb9d','41f73152f1718170ba14e91650b0c806','41f73152f171816e8f0ed9e629fb70fe','41f73152f1718142aaf0d01bba51ecfb'],
  en: ['41f73152f17181129686ced284bc5de8','41f73152f17181d99104ca04dd66d0b5','41f73152f17181edaa7fe423fe6efa68','41f73152f1718104a3d5e5863fd10a58','41f73152f1718122992cc99b0609aab3','41f73152f17181b1a27ce32ef73cb66b','41f73152f1718127a894c85bc7af01af','41f73152f17181358e32ce72c1846326'],
  ar: ['41f73152f1718186b79bdea4ce892562','41f73152f171815fa5a1f577763e545d','41f73152f171819bb147da5152914bf2','41f73152f171815db156c978c9e23179','41f73152f1718192b9aedbaa5e027402','41f73152f17181dd81c9cfe38d9845d6','41f73152f17181418684e3445718a489','41f73152f171812aad13dc593fa7ba60'],
  pt: ['41f73152f17181edb2cee71226bc9b95','41f73152f1718151b56bf6ad98617c22','41f73152f17181658b77c14bcbff5940','41f73152f17181488f9eff06d48d9379','41f73152f17181babafbd221031866b4','41f73152f17181049050c327f2b0df92','41f73152f17181a1aba9d5b91d32a153','41f73152f1718146a959f08cd87ea17b'],
};
for (const language of ['fr','en','ar','pt']) {
  const tree = languageTrees[language];
  assert.deepEqual(tree.domains.map(domain => domain.id), expectedExplorerDomains, language + ' manifest must expose the eight scientific universes in canonical order');
  assert.deepEqual(tree.domains.map(domain => domain.notionId), expectedRootIds[language], language + ' roots must point to the actual public Notion universe portals');
  const allNodes = [];
  const visit = nodes => (nodes || []).forEach(node => { allNodes.push(node); visit(node.children); });
  visit(tree.domains);
  assert.ok(allNodes.length >= 100, language + ' manifest must preserve the deep public Notion hierarchy');
  const ids = new Set();
  const canonicalPages = new Set();
  for (const node of allNodes) {
    assert.ok(node.id && !ids.has(node.id), language + ' manifest node IDs must be unique');
    ids.add(node.id);
    if (node.kind === 'section') {
      assert.ok(!node.url && !node.notionId && (node.children || []).length > 0, language + ' section nodes must group real pages without inventing URLs');
    } else if (node.kind === 'label') {
      assert.ok(!node.url && !node.notionId && !(node.children || []).length, language + ' labels must remain non-navigable');
    } else {
      assert.match(node.url || '', /^https:\/\/app\.notion\.com\/p\/[a-f0-9]{32}$/, language + ' every navigable point must have a valid Notion URL');
      assert.equal(node.url, 'https://app.notion.com/p/' + node.notionId, language + ' Notion IDs and URLs must match');
      if (node.kind !== 'reference') {
        assert.ok(!canonicalPages.has(node.notionId), language + ' canonical Notion pages must not be duplicated');
        canonicalPages.add(node.notionId);
      }
    }
  }
  const rootIds = new Set(tree.domains.map(domain => domain.id));
  const relations = tree.domains.flatMap(domain => domain.relations || []);
  assert.ok(relations.length >= 8, language + ' public universe network must contain verified cross-universe links');
  for (const domain of tree.domains) {
    assert.ok((domain.children || []).length > 0, language + ' every universe must expose its linked public pages');
    for (const relation of domain.relations || []) {
      assert.ok(rootIds.has(relation.target), language + ' cross-universe links must target a real universe');
      assert.ok(relation.evidence && relation.basis === 'notion-link', language + ' cross-universe links must carry public Notion evidence');
    }
  }
}
const explorer = readFileSync('ecosystem/explorer-2d.js', 'utf8');
assert.ok(explorer.includes('createPixiRenderer') && explorer.includes('fetch("./notion-tree."+lang+".json"'), 'The existing PixiJS 2D engine must load the active language manifest');
assert.ok(explorer.includes('Expected 8 scientific universes') && explorer.includes('function buildNetwork()') && explorer.includes('createPublicMycologyNetwork'), 'The public 2D engine must build the mycology hub and eight universes through its dedicated graph module');
assert.deepEqual(languageTrees.fr.domains.map(domain => domain.id), expectedExplorerDomains, 'The public 2D engine must retain its canonical Notion universe identifiers in the French manifest');
assert.ok(explorer.includes('function activateNode(n){if(!n)return;focusNode(n);}'), 'Selecting a point must focus it without automatic external navigation');
assert.ok(explorer.includes('function pointerUp(e)') && explorer.includes('if(n)activateNode(n)') && explorer.includes('selection-open-link'), 'Point activation must select the node and expose an explicit Notion action');
const universeEntry = readFileSync('ecosystem/universe.html', 'utf8');
for (const id of expectedExplorerDomains) assert.ok(universeEntry.includes("'" + id + "'"), 'Direct universe routing must allow ' + id);
for (const id of expectedExplorerDomains) {
  assert.ok(html.includes('data-domain-page="' + id + '"'), 'Homepage universe card must route to ' + id);
  assert.ok(html.includes("data-universe=\"" + id + "\""), 'Homepage quick navigation must expose ' + id);
  assert.ok(html.includes(id + ":{fr:'https://app.notion.com/p/"), 'Homepage language routing must map ' + id + ' to Notion');
}
assert.match(html, /explorer-2d\.js\?v=[^"']+/, 'Homepage must invalidate cached 2D engine code after each public explorer geometry rebuild');


assert.ok(publicExplorerJs.includes('hovered=null') && publicExplorerJs.includes('canvas.addEventListener("pointerleave",pointerLeave)'), 'The embedded explorer must expose a lightweight pointer-hover state and clear it when the pointer leaves');
assert.ok(sharedPixiJs.includes('hovered=null') && sharedPixiJs.includes('hovered?.id===n.id'), 'The PixiJS renderer must visibly highlight the hovered biological node');
assert.ok(publicExplorerJs.includes('IntersectionObserver') && publicExplorerJs.includes('document.hidden') && publicExplorerJs.includes('function startAnimation()'), 'The animated explorer must pause rendering when off-screen or when the browser tab is hidden');

assert.ok(publicExplorerJs.includes('const labelSafeEnvelope=mobile?160:280;'), 'The overview camera must reserve enough horizontal space for labels on narrow portrait screens');
assert.ok(publicExplorerJs.includes('nodes.filter(n=>n.level<=3&&Number.isFinite(n.x)&&Number.isFinite(n.y))'), 'The initial overview camera must include the deepest Notion hierarchy generation so its links are visible from the start');

assert.ok(publicExplorerJs.includes('const overviewScaleBoost=mobile?1.08:1.26;') && publicExplorerJs.includes('Math.min(scaleX,scaleY)*overviewScaleBoost'), 'The public overview must use a measured viewport-specific scale boost to make the full network occupy more of the available field');
assert.ok(publicExplorerJs.includes('const tabletTopSafeOffset=w>=600&&w<1000?46:0;') && publicExplorerJs.includes('y:-origin.y*targetScale+tabletTopSafeOffset'), 'Portrait tablet overview must reserve a top-safe band for the full-width title');

assert.ok(publicExplorerJs.includes('targetScale=next;startAnimation();'), 'Every zoom action must explicitly resume the camera animation after the observer pauses it');
assert.ok(publicPixiJs.includes('minOverviewEdgeAlpha: 0.10') && publicPixiJs.includes('overviewLineAlphaScale: 1.35'), 'Public overview must not artificially amplify every branch');
assert.ok(publicPixiJs.includes('verifiedEdgeAlpha: 0.88'), 'Documented Notion and content links must remain clearly visible in the overview');

const chapterNavigation = readFileSync('ecosystem/chapter-navigation.js', 'utf8');
const chapterOrder = [...chapterNavigation.matchAll(/\{id:'([^']+)'/g)].map(match => match[1]);
assert.deepEqual(chapterOrder, ['home','featured','research','network','catalogue','method','about'], 'The horizontal chapters must follow the same editorial order as the primary navigation');
assert.ok(chapterNavigation.includes('86*i/Math.max(1,groups.length-1)'), 'The neural rail must distribute chapter markers dynamically for all seven chapters');
assert.ok(chapterNavigation.includes('missingSections.length||missingExtras.length') && chapterNavigation.includes('unassigned.length'), 'Chapter assembly must fail visibly when required sections or extra editorial blocks are missing or unassigned');
assert.ok(chapterNavigation.includes('{x:40,y:42},{x:46,y:128},{x:34,y:213},{x:44,y:300},{x:38,y:387},{x:46,y:472},{x:38,y:558}'), 'The neural motif must provide one visible anchor for each of the seven chapters');
const primaryNav = [...html.matchAll(/<nav class="site-nav"[^>]*>([\s\S]*?)<\/nav>/g)][0]?.[1] || '';
const primaryNavOrder = [...primaryNav.matchAll(/href="#([^"]+)"/g)].map(match => match[1]);
assert.deepEqual(primaryNavOrder, ['accueil','a-la-une','chantiers','universe','product-catalogue','demarche','a-propos'], 'The primary navigation must follow the seven editorial chapters in order');
for (const [key, expected] of [['workKicker','03 /'],['sceneKicker','04 /'],['universeIndexKicker','04 /'],['methodKicker','06 /'],['bridgeKicker','04 /']]) {
  const values = [...html.matchAll(new RegExp(key + ':\\s*[\'"]([^\'"]+)', 'g'))].map(match => match[1]);
  assert.equal(values.length, 4, key + ' must be translated in all four site languages');
  assert.ok(values.every(value => value.startsWith(expected)), key + ' must use the correct chapter number in all four site languages');
}
assert.ok(html.includes('data-cat-lang="en">05 / PRODUCTS & RESOURCES') && html.includes('data-cat-lang="ar">05 / المنتجات والموارد') && html.includes('data-cat-lang="pt">05 / PRODUTOS E RECURSOS'), 'The catalogue chapter kicker must be localized in all four languages');

for (const [key, expected] of [['navWork',['Explorations','Research','الاستكشافات','Explorações']],['navExplore',['Les huit univers','The eight domains','العوالم الثمانية','Os oito universos']]]) {
  const values = [...html.matchAll(new RegExp(key + ':\\s*[\'"]([^\'"]+)', 'g'))].map(match => match[1]);
  assert.deepEqual(values, expected, key + ' must preserve the editorial chapter name in all four languages');
}

const storefront = readFileSync('store/index.html', 'utf8');
assert.ok(!storefront.includes('../ecosystem/index.html#contact'), 'The storefront must not point to a nonexistent contact anchor');
assert.ok(storefront.includes('href="../ecosystem/index.html" class="cta-arrow"'), 'The storefront ecosystem CTA must use a valid destination');
assert.equal((storefront.match(/class="back-ecosystem"/g) || []).length, 0, 'The storefront must not repeat its footer ecosystem return link');
