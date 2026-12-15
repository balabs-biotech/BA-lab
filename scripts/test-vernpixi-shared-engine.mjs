import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createVernpixiNetwork } from "../ecosystem-core/explorer-2d-network.js";
import { createPublicMycologyNetwork } from "../ecosystem/explorer-2d-graph.js";

const academyTree=JSON.parse(await readFile("ecosystem-preview/notion-tree.fr.json","utf8")).domains;
const publicManifest=JSON.parse(await readFile("ecosystem/notion-tree.fr.json","utf8"));
assert.equal(academyTree.length,8);
assert.equal(publicManifest.domains.length,8);
const academy=createVernpixiNetwork(academyTree);
assert.ok(academy.nodes.length>8);
assert.ok(academy.edges.length>=academy.nodes.length-8);

const academySeeded=createVernpixiNetwork([{id:"center",title:"MYCOLOGIE"},{id:"satellite",title:"LAB"}],{
 rootLayoutIds:["publicCore","microbiology"],rootSeedIds:["myco","lab"],
 rootAnchors:[[0,0],[-.62,-.34]],fixedRootIds:["center"]
});
const referenceSeeded=createVernpixiNetwork([{id:"center",title:"MYCOLOGIE"},{id:"satellite",title:"LAB"}],{
 rootLayoutIds:["myco","lab"],rootAnchors:[[0,0],[-.62,-.34]],fixedRootIds:["center"]
});
assert.deepEqual(
 [academySeeded.byId.get("satellite").x,academySeeded.byId.get("satellite").y],
 [referenceSeeded.byId.get("satellite").x,referenceSeeded.byId.get("satellite").y],
 "Public universe placement must reuse Academy positional seeds independently of public palette keys"
);
const publicSpace=createPublicMycologyNetwork(publicManifest.domains,publicManifest.mycology);
assert.equal(publicSpace.stats.universeCount,8);
assert.equal(publicSpace.stats.mycologySubpageCount,3);
assert.deepEqual([publicSpace.byId.get("mycology-center").x,publicSpace.byId.get("mycology-center").y],[0,0]);
assert.equal(publicSpace.edges.filter(edge=>edge.hubLink&&edge.primaryHypha).length,0,"The public graph must not fabricate eight MYCO-to-universe spokes");
assert.ok(publicSpace.stats.localAnastomoses>0,"The public graph must retain Academy biological anastomoses");
assert.ok(publicSpace.edges.some(edge=>edge.cross&&!edge.verified&&edge.localAnastomosis&&edge.a.rootId===edge.b.rootId),"Local anastomoses must remain intra-universe and distinct from documented Notion links");
assert.ok(publicSpace.edges.some(edge=>edge.fractal&&edge.generation>=1));
assert.ok(publicSpace.nodes.filter(node=>node.level>0).every(node=>node.parent&&publicSpace.byId.has(node.parent)));
for(const universe of publicManifest.domains){
 const node=publicSpace.byId.get(universe.id);
 assert.ok(node);
 assert.equal(node.parent,null);
 assert.equal(node.level,0);
}

const academySource=await readFile("ecosystem-preview/explorer-2d.js","utf8");
const publicGraph=await readFile("ecosystem/explorer-2d-graph.js","utf8");
const sharedRenderer=await readFile("ecosystem-core/explorer-2d-pixi.js","utf8");
const publicRenderer=await readFile("ecosystem/explorer-2d-pixi.js","utf8");
assert.match(academySource,/\.\.\/ecosystem-core\/explorer-2d-pixi\.js/);
assert.match(academySource,/\.\.\/ecosystem-core\/explorer-2d-network\.js/);
assert.match(publicGraph,/\.\.\/ecosystem-core\/explorer-2d-network\.js/);
assert.match(publicRenderer,/\.\.\/ecosystem-core\/explorer-2d-pixi\.js/);
assert.match(sharedRenderer,/myco:0xb18fc2/,"The Academy's original palette must remain intact");
assert.match(sharedRenderer,/options\.palette/);
assert.match(sharedRenderer,/options\.lineWidths/);
assert.match(publicRenderer,/publicCore: 0xb18fc2/);
assert.match(publicRenderer,/hub: 1\.5/);
assert.match(publicRenderer,/primary: 1\.5/);
assert.match(publicRenderer,/verified: 1\.2/);
assert.match(publicRenderer,/generation === 1 \? 1\.5 : generation === 2 \? 1\.15 : 0\.85/);
assert.match(publicGraph,/layoutMode: "petri-sphere"/,"The public adapter must opt into the Petri-sphere layout");
assert.match(publicGraph,/universeRadius: options\.layout === "portrait" \? 220 : 340/);
assert.match(publicGraph,/rootSeedIds: ROOT_SEED_IDS/,"Public root identities must remain stable across all languages and viewports");
console.log(JSON.stringify({academy:"shared engine reference",public:"same Academy engine + Notion adapter",academyNodes:academy.nodes.length,publicNodes:publicSpace.nodes.length,mycologySubpages:3},null,2));
