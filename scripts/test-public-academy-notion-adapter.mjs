import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createPublicMycologyNetwork } from "../ecosystem/explorer-2d-graph.js";

for(const lang of ["fr","en","ar","pt"]){
 const manifest=JSON.parse(readFileSync(new URL(`../ecosystem/notion-tree.${lang}.json`,import.meta.url),"utf8"));
 const graph=createPublicMycologyNetwork(manifest.domains,manifest.mycology);
 assert.equal(graph.stats.mycologySubpageCount,3);
 const universeRoots=graph.nodes.filter(node=>node.parent===null&&node.id!=="mycology-center");
 assert.equal(universeRoots.length,8);
 const rootDistances=universeRoots.map(node=>({id:node.id,distance:Math.hypot(node.x,node.y)}));
 assert.ok(rootDistances.every(root=>root.distance>150),`${lang}: universe roots must remain outside the central MYCOLOGIE territory; ${JSON.stringify(rootDistances)}`);
 assert.ok(graph.stats.mycologyBranchPageCount>=40,`${lang}: the complete mycology branch must be present`);
 assert.equal(graph.nodes.filter(node=>node.rootId==="mycology-center"&&node.level===1).length,3);
 assert.equal(graph.byId.get("myco-resources").data.children.length,4);
 assert.equal(graph.byId.get("myco-oyster").data.children.length,13);
 assert.equal(graph.byId.get("myco-other").data.children.length,10);
 assert.equal(graph.edges.filter(edge=>edge.hubLink).length,0,"The public explorer must follow the Academy no-spoke morphology");
 assert.ok(graph.nodes.filter(node=>node.level>0).every(node=>node.parent&&graph.byId.has(node.parent)));
 console.log(`✓ ${lang}: Notion parent/child adapter connected to Academy graph`);
}
const graphSource=readFileSync(new URL("../ecosystem/explorer-2d-graph.js",import.meta.url),"utf8");
const rendererSource=readFileSync(new URL("../ecosystem/explorer-2d-pixi.js",import.meta.url),"utf8");
const explorerSource=readFileSync(new URL("../ecosystem/explorer-2d.js",import.meta.url),"utf8");
const sharedRenderer=readFileSync(new URL("../ecosystem-core/explorer-2d-pixi.js",import.meta.url),"utf8");
assert.match(graphSource,/createVernpixiNetwork/);
assert.match(graphSource,/interterritoryRootIds: universeTrees\.map/,"The public Notion adapter must ask the shared engine for the Academy's seven interterritory hyphae");
assert.match(graphSource,/edge\.interterritory/,"The adapter must retain visual-only interterritory edges");
assert.match(graphSource,/interterritoryAnastomoses: network\.stats\.interterritoryAnastomoses/);
assert.match(sharedRenderer,/e\.anastomosis\)path\.bezierCurveTo/,"Interterritory hyphae must use tangent-aligned cubic curves");
assert.match(sharedRenderer,/e\.anastomosis\?\.78/,"Interterritory hyphae must have a distinct filament hierarchy");
assert.match(sharedRenderer,/e\.anastomosis\?Math\.max\(alphaFor\(depth\),\.22\)/,"Interterritory hyphae must remain visible at overview scale");
assert.match(sharedRenderer,/depth>maxOverviewEdgeDepth&&!e\.anastomosis/,"Overview depth filtering must not suppress interterritory hyphae");

assert.match(graphSource,/rootAnchors: options\.layout === "portrait" \? PORTRAIT_ROOT_ANCHORS : ROOT_ANCHORS/);
assert.match(graphSource,/\[-0\.70, 0\.19\], \[0\.02, -0\.02\]/,"Public landscape anchors must match the Academy nine-root geometry exactly");
assert.match(rendererSource,/createAcademyPixiRenderer/);
assert.match(rendererSource,/hub: 5\.2/);
assert.match(rendererSource,/primary: 3\.2/);
assert.match(rendererSource,/Math\.pow\(0\.64/);
assert.match(explorerSource,/canvas\.dataset\.geometryEngine="academy-shared-vern-pixi"/);
assert.match(explorerSource,/canvas\.dataset\.lang=lang/);
assert.match(sharedRenderer,/"mycology-center":"MYCOLOGIE"/);
assert.match(sharedRenderer,/e\.cross&&!e\.localAnastomosis&&!e\.anastomosis&&scale<maxOverviewCrossEdgeScale&&selected\?\.id!==e\.a\.id&&selected\?\.id!==e\.b\.id/,"Documented cross-links must stay hidden in the global view while local biological anastomoses remain visible");
assert.match(readFileSync(new URL("../ecosystem/explorer-2d.js",import.meta.url),"utf8"),/canvas\.dataset\.lang=lang/);
console.log("✓ Academy engine delegation and lineage thickness contract");
