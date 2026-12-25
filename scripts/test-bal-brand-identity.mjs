import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const html=read('../ecosystem/index.html');
const storeHtml=read('../store/index.html');
const storeCss=read('../store/store.css');
const transitionCss=read('../ecosystem/space-transition.css');
const engine3d=read('../ecosystem/engine-v2.js');
const css=read('../ecosystem/bal-brand-identity.css');
const editorialLegibility=read('../ecosystem/editorial-legibility.css');
const suppliedMaster = new URL('../brand-assets/bal-logo-dark.png', import.meta.url);
const mark=read('../ecosystem/assets/bal-mark.svg');
const explorer=read('../ecosystem/explorer-2d.html');
const engine=read('../ecosystem/explorer-2d.js');
const motion=read('../ecosystem/motion-system.js');
const chapters=read('../ecosystem/chapter-navigation.js');
const adapter=read('../ecosystem/explorer-2d-pixi.js');
const shared=read('../ecosystem-core/explorer-2d-pixi.js');
const passportHtml=read('../product-passport/index.html');
const passportCss=read('../product-passport/passport.css');
const legacyStyles=['site-base.css','brand-system.css','site-overrides.css','chapter-navigation.css','reactbits-adaptations.css','vengeance-adaptation.css','editorial-refinement.css','chapter-atmosphere.css','visual-continuity.css','chapter-repair.css','desktop-home-refinement.css'].map(name=>read('../ecosystem/'+name));
assert.ok(html.includes('<title>BAL — Biotechnologie Appliquée · Sétif, Algérie</title>'));
assert.ok(html.includes('src="../brand-assets/bal-logo-dark.png?v=6"'),'Homepage header must use the official white wordmark on the navy header');
assert.ok(html.includes('class="brand-location"') && html.includes('SÉTIF · ALGÉRIE'),'Header must show the site location beside the official lockup');
assert.ok(html.includes('aria-label="BAL — Biotechnologie Appliquée, Sétif, Algérie, accueil"'),'The combined header lockup needs a descriptive accessible name');
assert.ok(!html.includes('foot-brand-logo'),'Footer must not repeat the primary logo');
assert.ok(!html.includes('Recherche · Innovation · Impact'),'Footer must not repeat the three-word promotional slogan');
assert.ok(!html.includes('class="foot-nav"'),'Footer must not duplicate the primary navigation');
assert.ok(html.includes('bal-brand-identity.css?v=15'));
assert.ok(editorialLegibility.includes('.site-nav a{font-size:13px!important'), 'Primary navigation must be readable on desktop');
assert.ok(editorialLegibility.includes('.site-nav a{font-size:12px!important'), 'Primary navigation must remain readable on mobile');
assert.ok(mark.includes('<svg') && mark.includes('viewBox="0 0 256 256"'));
assert.ok(mark.includes('href="data:image/webp;base64,'));
assert.ok(mark.includes('Symbole officiel BAL'));
assert.ok(!mark.includes('<text'));
assert.ok(existsSync(suppliedMaster),'The supplied BAL master lockup must exist in brand-assets');
assert.ok(css.includes('--bal-navy:#071b36'));
assert.ok(css.includes('--bal-blue-deep:#102b49'));
assert.ok(css.includes('--bal-gold:#c58a3e'));
assert.ok(css.includes('--bal-ivory:#f3eee3'));
assert.ok(css.includes('background:var(--bal-navy)!important;'),'White brand lockups must sit on a dark navy surface, never ivory');
assert.ok(css.includes('.brand-location{') && css.includes('font:700 11px/1.35 Inter,system-ui,sans-serif!important'),'Header location must remain legible beside the supplied horizontal logo');
assert.ok(!css.includes('--lime:#e1b86d;--bio:#16a6c6'));
assert.ok(!css.includes('BAL complete identity pass'));
assert.ok(legacyStyles.every(sheet=>!/#111b1d|#263b38|#b96b4d|#d1d0c5|#f2f1e9|#9baea4|#40534d/i.test(sheet)));
const inheritedGreenTokens=['#8fa79a','#a6b9a4','#9aafa2','#9aab9c','#b8c4b8','#6d8978','#a9b9a6','#9eb5a4','#142321','#a4b5a8','#52645d','#52665d','#465650','#18302c','#263e39','#263d2fe8','#9ec57d22','#3e4b44','#647b62','#879d8c','#1b2926','#1a2926','#20332f','#1d302c','#e3e5dc','#e2e4db'];
const retiredWarmTokens=['#53665d','#314e54','#14272e','#263b3b','#1a343b','#36535a','#203a40','#3a5659','#d58d61','#c18b67','#d6a087','#e0a16b','#99563f','#9ba69d'];
assert.ok(legacyStyles.every(sheet=>retiredWarmTokens.every(token=>!sheet.toLowerCase().includes(token))),
  'Loaded site stylesheets must not retain retired green-gray and terracotta accents');
assert.ok(html.includes('./site-base.css?v=11') && html.includes('./site-overrides.css?v=14'),
  'Palette-cleaned stylesheets must use refreshed cache versions');
assert.ok(legacyStyles.every(sheet=>inheritedGreenTokens.every(token=>!sheet.toLowerCase().includes(token))),
  'Loaded site stylesheets must not retain the retired green-gray palette');
assert.ok(!/#111b1d|#263b38|#b96b4d|#d1d0c5|#f2f1e9|#9baea4|#40534d/i.test(html));
assert.ok(explorer.includes('SÉTIF, ALGÉRIE'));
assert.ok(html.includes('BIOTECHNOLOGIE APPLIQUÉE · SÉTIF, ALGÉRIE'));
assert.ok(html.includes('Le vivant,<br><span>en applications.</span>'));
assert.ok(html.includes('Living systems,<br><span>put to work.</span>'));
assert.ok(html.includes('التكنولوجيا الحيوية التطبيقية'));
assert.ok(html.includes('BIOTECNOLOGIA APLICADA · SÉTIF, ARGÉLIA'));
assert.ok(!html.includes('>Crédits images</a>'));
assert.ok(css.includes('Homepage composition — BAL institutional gateway.'));
assert.ok(css.includes('grid-template-columns:minmax(0,1.08fr) minmax(320px,.92fr)'));
assert.ok(css.includes('@media(max-width:680px)'));
assert.ok(css.includes('.work-grid{'));
assert.ok(css.includes('.universe-index-card'));
assert.ok(css.includes('.editorial-feature'));
assert.ok(css.includes('.editorial-about'));
assert.ok(css.includes('.editorial-method'));
assert.ok(css.includes('.foot-brand-logo'));
assert.ok(css.includes('aspect-ratio:960/346!important'),'Header and footer must preserve the supplied horizontal logo ratio');
assert.ok(html.includes('rel="icon" href="../brand-assets/favicon.ico?v=2"'),'Browser tab must use the supplied BAL favicon');
assert.ok(html.includes('type="image/png" sizes="32x32" href="../brand-assets/app-32x32.png?v=2"'),'Small browser icon must use the supplied 32px BAL mark');
assert.ok(html.includes('rel="apple-touch-icon" href="../brand-assets/apple-touch-icon.png?v=2"'),'Touch devices must use the supplied BAL touch icon');
assert.ok(!css.includes('Temporary official square mark lockup'),'Temporary square override must be removed');
assert.ok(!html.includes('class="foot-nav"'));
assert.ok(css.includes('@media(max-width:560px)'));
assert.ok(!html.includes('product-catalogue'),'All duplicate catalogue markup and language logic must be removed from Ecosystem');
assert.ok(!html.includes('navCatalogue'),'Retired catalogue navigation translations must be removed');
assert.ok(!motion.includes('product-catalogue'),'Motion system must not target the retired catalogue');
assert.ok(!chapters.includes('product-catalogue'),'Chapter navigation must not target the retired catalogue');
assert.ok(!html.includes('product-catalogue-filters.js'),'Retired catalogue filter script must not load');
assert.ok(html.includes('space-transition.js?v=2'),'Ecosystem must load the refreshed BAL transition');
assert.ok(html.includes('space-transition.css?v=4'),'Ecosystem must load the unified BAL transition surface');
assert.ok(storeHtml.includes('space-transition.js?v=2'),'Store must load the refreshed BAL transition');
assert.ok(storeHtml.includes('bal-logo-dark.png?v=6'),'Store header must use the white official lockup on navy');
assert.ok(!storeHtml.includes('store-hero-logo'),'Store hero must not repeat the brand logo');
assert.ok(!storeHtml.includes('store-brand-logo--footer'),'Store footer must not repeat the header logo');
assert.ok(storeHtml.includes('store-footer-location'),'Store footer must use a restrained location signature');
assert.ok(storeHtml.includes('store.css?v=20261224-7'),'Store brand refinements must use the refreshed stylesheet');
assert.ok(storeHtml.includes('space-transition.css?v=4'),'Store must use the unified BAL transition surface');
assert.ok(storeCss.includes('.store-brand-logo{') && storeCss.includes('background:transparent'),'Store header logo must not be placed on an ivory tile');
assert.ok(transitionCss.includes('background:#071b36;') && transitionCss.includes('width:min(58vw,700px)'),'BAL transition must share the ecosystem navy surface and use a restrained scale');
assert.ok(storeCss.includes('.store-hero .hero-aside{'),'Store hero must use an editorial text signature instead of a second logo');
assert.ok(storeCss.includes('.product-content p{font-size:13px;line-height:1.7}'),'Store product descriptions must remain readable');
assert.ok(!engine3d.includes('webgl-intro-orb') && !engine3d.includes('webgl-intro-card') && !engine3d.includes('<b>BA</b>'),'The 3D explorer must not recreate the retired BA monogram inside a sphere');
assert.ok(engine3d.includes('opened=true;nav.hidden=false;'),'The 3D explorer must enter directly into the living network');
assert.ok(html.includes('data-bal-transition="store"'),'Store entry must use BAL transition');
assert.ok(html.includes('data-bal-transition="explorer"'),'Explorer entry must use BAL transition');
assert.ok(html.includes('Sétif, Algérie'));
assert.ok(html.includes('data-i18n="navStore"'),'Ecosystem must link to the dedicated Store catalogue');
assert.ok(storeHtml.includes('id="catalogue"'),'Store must retain the sole public catalogue');
assert.ok(html.includes('id="inlineExplorer"'),'The Vernpixi 2D explorer remains the active public domain map');
assert.ok(!html.includes('id="mainView"')&&!html.includes('id="miniView"'),'Legacy BA sphere markup must be absent');
assert.ok(!html.includes('#hint,.relation-legend,.inline-explorer-title p{display:none!important}'),'The relationship legend and its explanatory note must remain visible');
assert.ok(html.includes('.inline-explorer-title p{font-size:9px;line-height:1.35'),'The graph explanation must remain compact and legible');
assert.ok(!html.includes('\\n.inline-explorer-title p{'),'Explorer CSS must not contain an escaped newline artifact');
assert.ok(engine.includes('filaments de continuité sont visuels'),'French explorer must distinguish visual filaments from documented relations');
assert.ok(engine.includes('continuity filaments are visual'),'English explorer must distinguish visual filaments from documented relations');
assert.ok(engine.includes('تتبع الفروع الصفحات الموثقة'),'Arabic explorer must distinguish visual filaments from documented relations');
assert.ok(engine.includes('Os ramos seguem as páginas documentadas'),'Portuguese explorer must distinguish visual filaments from documented relations');
assert.ok(engine.includes('التسلسل الهرمي للصفحات'),'Arabic page hierarchy legend must be localized');
assert.ok(engine.includes('Hierarquia de páginas'),'Portuguese page hierarchy legend must be localized');
assert.ok(!html.includes('id="mainView"') && !html.includes('id="miniView"') && !html.includes('class="hub"') && !html.includes('class="sphere ') && !html.includes('class="cluster-key"') && !html.includes('id="homeBtn"'),
  'The retired BA sphere/orbit prototype must be removed from the public document, not merely hidden');
assert.ok(!passportHtml.includes('class="brand-mark"'),'Product Passport must not retain the BA-in-a-circle monogram');
assert.ok(passportHtml.includes('brand-mark-tile') && passportHtml.includes('../brand-assets/bal-mark.png?v=1'),'Product Passport must use the official BAL mark');
assert.ok(passportCss.includes('.seal img'),'The verification seal must use the official BAL mark, not a BA monogram');
assert.ok(/editorial-legibility\.css\?v=/.test(html),'The public ecosystem must load its final legibility layer');
assert.ok(html.includes('id="store-bridge"'),'The dedicated Store must have a coherent seventh editorial gateway');
for (const chapter of ['home','research','network','featured','about','method','store']) {
  assert.ok(chapters.includes("id:'"+chapter+"'"),'Neural navigation must include the '+chapter+' destination');
}


const nav=html.match(/<nav class="site-nav"[^>]*>([\s\S]*?)<\/nav>/)?.[1] ?? '';
const navOrder=['navHome','navWork','navExplore','navFeatured','navAbout','navMethod','navStore'];
let previous=-1;
for(const key of navOrder){const next=nav.indexOf('data-i18n="'+key+'"');assert.ok(next>previous);previous=next;}
assert.ok(!nav.includes('Crédits images'));
assert.ok(!nav.includes('navCatalogue'),'Primary navigation must not duplicate the Store catalogue');
const ids=[...html.matchAll(/\bid=["']([^"']+)["']/g)].map(match=>match[1]);
assert.equal(new Set(ids).size,ids.length,'Duplicate HTML IDs are not allowed');
const idSet=new Set(ids);
const internalAnchors=[...html.matchAll(/\bhref=["']#([^"']+)["']/g)].map(match=>match[1]);
assert.ok(internalAnchors.every(id=>idSet.has(id)),'Every in-page link must resolve to an existing ID');
const images=[...html.matchAll(/<img\b[^>]*>/gi)].map(match=>match[0]);
assert.ok(images.every(tag=>/\balt=/.test(tag)),'Every image must declare alt text');
assert.ok(images.every(tag=>!(/\balt=["']\s*["']/.test(tag))||/\baria-hidden=["']true["']/.test(tag)),'Decorative empty-alt images must be hidden from assistive technology');
for(const token of ['--bal-navy:#071b36','--bal-blue-deep:#102b49','--bal-blue:#087eaa','--bal-cyan:#16a6c6','--bal-gold:#c58a3e','--bal-gold-light:#e1b86d','--bal-ivory:#f3eee3','--bal-charcoal:#17212b'])assert.ok(css.includes(token),'Missing BAL palette token: '+token);
assert.ok(css.includes(':focus-visible'),'Keyboard focus styling must be present');
assert.ok(css.includes('prefers-reduced-motion'),'Reduced-motion preferences must be respected');
assert.ok(css.includes('touch targets for the embedded 2D explorer') && css.includes('min-height:44px!important') && css.includes('min-height:48px!important'), 'Embedded explorer controls must meet 44px targets and 48px coarse-pointer targets');
assert.ok(explorer.includes('minimum 44px targets for explorer controls') && explorer.includes('min-height:44px') && explorer.includes('min-height:48px'), 'Standalone explorer controls must meet 44px targets and 48px coarse-pointer targets');



assert.ok(explorer.includes('BAL — Biotechnologie Appliquée'));
assert.ok(explorer.includes('space-transition.js?v=2'),'Standalone 2D explorer must support BAL arrival transitions');
assert.ok(explorer.includes('data-bal-transition="explorer"'),'Standalone 2D explorer return link must use BAL transition');
assert.ok(explorer.includes('space-transition.css?v=4'),'Standalone 2D explorer must load transition styling');
assert.ok(css.includes('--bg:var(--bal-navy)'));
assert.ok(css.includes('--lime:var(--bal-gold-light)'));
assert.ok(explorer.includes('../brand-assets/bal-mark.png?v=1'));
assert.ok(explorer.includes('../brand-assets/favicon.ico?v=2'));
assert.ok(explorer.includes('../brand-assets/app-32x32.png?v=2'));
assert.ok(explorer.includes('../brand-assets/apple-touch-icon.png?v=2'));
assert.ok(explorer.includes('BIOTECHNOLOGIE APPLIQUÉE · SÉTIF, ALGÉRIE'));
assert.ok(explorer.includes('SÉTIF, ALGÉRIE'));
assert.ok(explorer.includes('explorer-2d.js?v=bal-identity-visibility-'));
assert.ok(engine.includes('explorer-2d-pixi.js?v=bal-identity-visibility-'));
assert.ok(engine.includes('explorer-2d-graph.js?v=bal-identity-visibility-'));
assert.ok(adapter.includes('overviewRevealScale: 1.18'));
assert.ok(adapter.includes('maxOverviewEdgeDepth: 1'),'The public overview must retain the first generation of the existing Notion hierarchy');
assert.ok(adapter.includes('verifiedEdgeAlpha: 0.88'),'Verified Notion links must remain visible in the public overview');

assert.ok(shared.includes('options.overviewRevealScale'));
assert.ok(shared.includes('scale<overviewRevealScale'));

assert.ok(css.includes('Final header lockup override') && css.includes('font:700 11px/1.35 Inter,system-ui,sans-serif!important'),'The final header lockup must keep Sétif legible beside the official horizontal mark');
console.log('BAL identity and progressive explorer contract: OK');


const chapterRepair=read('../ecosystem/chapter-repair.css');
const mineralIdentity=read('../ecosystem/bal-brand-identity.css');
const standaloneExplorer=read('../ecosystem/explorer-2d.html');
const retiredChapterPalette=['rgba(17,27,29,','rgba(145,169,154,','rgba(185,107,77,','rgba(126,170,163,','rgba(141,164,148,','rgba(38,59,56,','#d28c6e','#c47b5c','#91a79a'];
assert.ok(retiredChapterPalette.every(token=>!chapterRepair.toLowerCase().includes(token.toLowerCase())),
  'Chapter repair styles must use the current BAL navy/cyan/gold palette at source');
assert.ok(!html.includes('#91a79a')&&!html.includes('#a9b8aa88')&&!html.includes('#9aafa266'),
  'Inline explorer surfaces must not retain retired green-gray tokens');
assert.ok(!/#c18a54|#101a1ad9|#aebbb1/i.test(html),
  'Inline explorer must use BAL gold, navy and mineral-blue text tokens');
assert.ok(mineralIdentity.includes('Final mineral-palette normalization'));
assert.ok(mineralIdentity.includes('#app.balabs-ui .experience-controls'));
assert.ok(mineralIdentity.includes('.universe-rail button[aria-current="location"]'));
assert.ok(mineralIdentity.includes('body>.chapter-rail.neural-rail .neural-node-core'));
assert.ok(mineralIdentity.includes('body>.chapter-rail.neural-rail .neural-network .axon-progress'));
assert.ok(mineralIdentity.includes('.relation-legend span'));
assert.ok(mineralIdentity.includes('prefers-reduced-motion'));
for(const legacy of ['#1b2a28','#526a604d','#172522','#aebbb1','#a4b5a8','#8ba39424']){
  assert.ok(!standaloneExplorer.includes(legacy),'Standalone explorer must not retain legacy green token '+legacy);
}
assert.ok(standaloneExplorer.includes('background:#102b49'),'Standalone explorer controls must use the BAL deep-blue surface');


// Public graph integrity: every cross-page relation must resolve to a real node
// in the same language manifest; stale layout seed IDs are not content targets.
for (const language of ['fr','en','ar','pt']) {
  const manifest=JSON.parse(readFileSync(new URL('../ecosystem/notion-tree.'+language+'.json',import.meta.url),'utf8'));
  const ids=new Set();
  const relations=[];
  const collect=node=>{
    ids.add(node.id);
    for(const relation of node.relations||[])relations.push({source:node.id,...relation});
    for(const child of node.children||[])collect(child);
  };
  collect(manifest.mycology);
  manifest.domains.forEach(collect);
  assert.deepEqual(manifest.domains.map(domain=>domain.id),
    ['microbiology','plants','ecology','bioprocesses','biomaterials','instrumentation','digital','physical'],
    language+' must retain the canonical eight-universe order');
  assert.ok(relations.every(relation=>ids.has(relation.target)),
    language+' contains a relation targeting a node absent from its public manifest: '+JSON.stringify(relations.filter(relation=>!ids.has(relation.target))));
  assert.ok(relations.every(relation=>typeof relation.evidence==='string'&&relation.evidence.trim()),
    language+' relations must retain their documentary evidence');
}

// Logo asset regression: the ivory homepage header uses the navy lockup; the footer has no repeated logo.
assert.ok(html.includes('class="brand-logo" src="../brand-assets/bal-logo-dark.png?v=6"'));
assert.ok(!html.includes('class="foot-brand-logo"'));
assert.doesNotMatch(html, /bal-biotechnologie-appliquee\.svg/);
assert.ok(!html.includes('foot-home-copy'),'Retired duplicate footer copy must stay out of the public markup');
