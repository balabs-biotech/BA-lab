import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createPublicMycologyNetwork } from "../ecosystem/explorer-2d-graph.js";

for(const lang of ["fr","en","ar","pt"]){
 const manifest=JSON.parse(readFileSync(new URL(`../ecosystem/notion-tree.${lang}.json`,import.meta.url),"utf8"));
 const graph=createPublicMycologyNetwork(manifest.domains,manifest.mycology);
 assert.equal(graph.stats.mycologySubpageCount,3);
 const universeRoots=graph.nodes.filter(node=>node.level===0&&node.id!=="mycology-center");
 assert.equal(graph.byId.get("mycology-center").r,12,lang+": the central anchor must match the Academy radius");
 assert.ok(universeRoots.every(node=>node.r===12),lang+": all domain anchors must match the Academy radius");
 assert.ok(graph.nodes.filter(node=>node.level===1).every(node=>node.r===6.75),lang+": first-generation page anchors must use the Academy radius");
 assert.equal(universeRoots.length,8);
 const rootDistances=universeRoots.map(node=>({id:node.id,distance:Math.hypot(node.x,node.y)}));
 assert.ok(rootDistances.every(root=>root.distance>150),`${lang}: universe roots must remain outside the central MYCOLOGIE territory; ${JSON.stringify(rootDistances)}`); const radii=rootDistances.map(root=>root.distance);
 const referenceRadius=radii[0];
 assert.ok(radii.every(radius=>Math.abs(radius-referenceRadius)<1e-7),`${lang}: all eight public universes must lie on one exact circle; ${JSON.stringify(rootDistances)}`);
 const angles=rootDistances.map(root=>((Math.atan2(graph.byId.get(root.id).y,graph.byId.get(root.id).x)+Math.PI*2)%(Math.PI*2))).sort((a,b)=>a-b);
 const angularGaps=angles.map((angle,index)=>((angles[(index+1)%angles.length]??angles[0]+Math.PI*2)-angle+Math.PI*2)%(Math.PI*2));
 assert.ok(angularGaps.every(gap=>Math.abs(gap-Math.PI/4)<1e-7),`${lang}: the eight public universes must be separated by exact 45-degree intervals; ${JSON.stringify(angularGaps)}`);
 const organismNodes=graph.nodes.filter(node=>node.rootId==="mycology-center"&&node.level>0&&/fiche d[’']organisme|fiche d[’']esp[eè]ce|organism|species|strain|ficha do organismo|ficha da esp[eé]cie|الكائن|النوع/i.test(node.title));
 const shells=new Map();
 for(const node of graph.nodes.filter(node=>node.level>0&&!organismNodes.includes(node))){
  const key=node.rootId+":"+node.level;
  if(!shells.has(key))shells.set(key,[]);
  shells.get(key).push(Math.hypot(node.x,node.y));
 }
 for(const [key,shell] of shells){
  assert.ok(shell.every(radius=>Math.abs(radius-shell[0])<1e-7),`${lang}: ${key} must occupy one exact concentric generation ring; ${JSON.stringify(shell)}`);
 }
 assert.ok(graph.stats.mycologyBranchPageCount>=40,`${lang}: the complete mycology branch must be present`);
 assert.ok(organismNodes.length>=20,`${lang}: organism and species pages must be included in the common mycology orbit`);
 const organismRadii=organismNodes.map(node=>Math.hypot(node.x,node.y));
 assert.ok(organismRadii.every(radius=>Math.abs(radius-organismRadii[0])<1e-7),`${lang}: all mycology organism/species pages must share one common radius; ${JSON.stringify(organismRadii)}`);
 assert.equal(graph.nodes.filter(node=>node.rootId==="mycology-center"&&node.level===1).length,3);
 assert.equal(graph.byId.get("myco-resources").data.children.length,4);
 assert.equal(graph.byId.get("myco-oyster").data.children.length,13);
 assert.equal(graph.byId.get("myco-other").data.children.length,10);
 assert.equal(graph.edges.filter(edge=>edge.hubLink).length,0,"The public explorer must follow the public no-spoke morphology");
 const localLinks=graph.edges.filter(edge=>edge.localAnastomosis);
 assert.ok(localLinks.every(edge=>edge.a.parent===edge.b.parent&&edge.a.level===edge.b.level&&graph.byId.get(edge.parentId)?.level<=1),`${lang}: local anastomoses must be restrained sibling links, not a cross-level mesh`);
 assert.ok(new Set(localLinks.map(edge=>edge.parentId)).size===localLinks.length,`${lang}: no parent may receive more than one local anastomosis`);
 assert.ok(graph.nodes.filter(node=>node.level>0&&!node.data?.relationOnly).every(node=>node.parent&&graph.byId.has(node.parent)));
 assert.ok(graph.nodes.filter(node=>node.data?.relationOnly).every(node=>node.parent===null));
 console.log(`✓ ${lang}: Notion parent/child adapter connected to shared biological graph`);
}
const graphSource=readFileSync(new URL("../ecosystem/explorer-2d-graph.js",import.meta.url),"utf8");
const rendererSource=readFileSync(new URL("../ecosystem/explorer-2d-pixi.js",import.meta.url),"utf8");
const explorerSource=readFileSync(new URL("../ecosystem/explorer-2d.js",import.meta.url),"utf8");
const sharedRenderer=readFileSync(new URL("../ecosystem-core/explorer-2d-pixi.js",import.meta.url),"utf8");
assert.match(graphSource,/createVernpixiNetwork/);
assert.match(graphSource,/petriLocalAnastomoses: true/,"The public graph must use the shared renderer’s restrained sibling anastomosis rule");
assert.doesNotMatch(graphSource,/addPublicLocalAnastomoses/,"The public graph must not inject a dense synthetic mesh beyond the shared biological topology");
assert.match(graphSource,/layoutMode: "petri-sphere"/,"The public website must explicitly activate exact Petri-sphere geometry");
assert.match(graphSource,/coreRootId: hub\.id/);
assert.match(graphSource,/startAngle: -Math\.PI \/ 2/);
assert.match(graphSource,/edge\.interterritory/,"The adapter must retain visual-only interterritory edges");
assert.match(graphSource,/interterritoryAnastomoses: network\.stats\.interterritoryAnastomoses/);
assert.match(sharedRenderer,/e\.anastomosis\)path\.bezierCurveTo/,"Interterritory hyphae must use tangent-aligned cubic curves");
assert.match(sharedRenderer,/e\.anastomosis\?\.78/,"Interterritory hyphae must have a distinct filament hierarchy");
assert.match(sharedRenderer,/e\.anastomosis\?Math\.max\(alphaFor\(depth\),\.22\)/,"Interterritory hyphae must remain visible at overview scale");
assert.match(sharedRenderer,/depth>maxOverviewEdgeDepth&&!e\.anastomosis/,"Overview depth filtering must not suppress interterritory hyphae");

assert.match(graphSource,/universeRadius: options\.layout === "portrait" \? 220 : 340/);
assert.match(rendererSource,/createSharedPixiRenderer/);
assert.match(rendererSource,/hub: 1.5/);
assert.match(rendererSource,/primary: 1.5/);
assert.match(rendererSource,/verified: 1.2/);
assert.match(rendererSource,/cross: 0.55/);
assert.ok(rendererSource.includes("generation: (generation) => Math.max(0.45, generation === 1 ? 1.5 : generation === 2 ? 1.15 : 0.85)"));
assert.match(rendererSource,/maxOverviewEdgeDepth: 2/,"All hierarchy generations must remain visible in the initial overview");
assert.match(rendererSource,/maxOverviewCrossEdgeScale: 0/,"Documented cross-links must be visible without zooming");
assert.match(sharedRenderer,/Math\.max\(alphaFor\(depth\),minOverviewEdgeAlpha\)/,"The shared renderer must support a configurable minimum overview edge alpha");
assert.match(rendererSource,/minOverviewEdgeAlpha: 0\.12/,"Only the public overview opts into the minimum deep-link alpha");
assert.match(sharedRenderer,/Number\.isFinite\(options\.minOverviewEdgeAlpha\)/,"The Academy renderer must retain its original default when the public override is absent");
assert.match(sharedRenderer,/anastomosisStrokeAlpha/,"The shared renderer must allow public anastomosis filaments to be subdued without changing Academy defaults");
assert.match(rendererSource,/anastomosisStrokeAlpha: 0\.14/,"The public overview must keep interterritory anastomoses subordinate to the eight-universe structure");
assert.match(sharedRenderer,/routeRootRelationsAlongRing&&e\.verified&&e\.a\.level===0&&e\.b\.level===0/,"Public verified universe relations must follow the outside of the Petri-sphere, not cut through its centre");
assert.match(rendererSource,/verifiedEdgeAlpha: 0\.12/,"Public evidence links must remain visible but subdued in the global overview");
assert.match(rendererSource,/routeRootRelationsAlongRing: true/,"The public Petri-sphere routes verified root relations around its perimeter");
assert.match(sharedRenderer,/routeCrossRelationsAlongRing&&e\.verified&&e\.cross&&e\.a\.rootId!==e\.b\.rootId/,"Verified cross-universe content links must route around the outer Petri-sphere perimeter");
assert.match(rendererSource,/routeCrossRelationsAlongRing: true/,"The public overview routes all verified cross-universe links around the perimeter");
assert.match(explorerSource,/canvas\.dataset\.geometryEngine="public-petri-sphere-vern-pixi"/);
assert.match(explorerSource,/canvas\.dataset\.lang=lang/);
assert.match(sharedRenderer,/"mycology-center":"MYCOLOGIE"/);
assert.match(sharedRenderer,/e\.cross&&!e\.localAnastomosis&&!e\.anastomosis&&scale<maxOverviewCrossEdgeScale&&selected\?\.id!==e\.a\.id&&selected\?\.id!==e\.b\.id/,"The shared renderer retains a configurable cross-link zoom gate; the public adapter disables that gate for its initial overview");
assert.match(readFileSync(new URL("../ecosystem/explorer-2d.js",import.meta.url),"utf8"),/canvas\.dataset\.lang=lang/);
console.log("✓ shared biological engine delegation and lineage thickness contract");
