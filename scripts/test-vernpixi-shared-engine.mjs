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
const petriTree = [
 { id: "mycology-center", title: "MYCOLOGIE", children: Array.from({ length: 6 }, (_, index) => ({ id: "core-" + index, title: "Core " + index })) },
 ...Array.from({ length: 8 }, (_, rootIndex) => ({
  id: "universe-" + rootIndex,
  title: "Universe " + rootIndex,
  children: Array.from({ length: 3 }, (_, branchIndex) => ({
   id: "u" + rootIndex + "-b" + branchIndex,
   title: "Branch " + branchIndex,
   children: Array.from({ length: 3 }, (_, leafIndex) => ({
    id: "u" + rootIndex + "-b" + branchIndex + "-l" + leafIndex,
    title: "Leaf " + leafIndex
   }))
  }))
 }))
];
const petri = createVernpixiNetwork(petriTree, {
 layoutMode: "petri-sphere",
 petriLocalAnastomoses: true,
 coreRootId: "mycology-center",
 rootLayoutIds: petriTree.map(root => root.id),
 rootSeedIds: petriTree.map(root => root.id)
});
const petriWithoutLocal = createVernpixiNetwork(petriTree, {
 layoutMode: "petri-sphere",
 coreRootId: "mycology-center",
 rootLayoutIds: petriTree.map(root => root.id),
 rootSeedIds: petriTree.map(root => root.id)
});
assert.equal(petriWithoutLocal.stats.localAnastomoses, 0,
 "Petri-local hyphae must remain opt-in for consumers with their own local-link policy");
const localPetriEdges = petri.edges.filter(edge => edge.localAnastomosis === true);
assert.ok(localPetriEdges.length >= 8, "Each universe should develop local hyphal cross-links, not only radial branches");
for (const root of petriTree) {
 if (root.id === "mycology-center") continue;
 assert.ok(localPetriEdges.some(edge => edge.a.rootId === root.id),
  "Universe " + root.id + " must contain at least one local hyphal anastomosis");
}
assert.equal(petri.stats.localAnastomoses, localPetriEdges.length);
for (const edge of localPetriEdges) {
 assert.equal(edge.a.rootId, edge.b.rootId, "Local anastomoses must stay inside one universe");
 assert.equal(edge.a.parent, edge.b.parent, "Local anastomoses must connect siblings in the same parent sector");
 assert.equal(edge.parentId, edge.a.parent);
 assert.ok(edge.visualOnly && edge.anastomosis && edge.cross);
 const parent = petri.byId.get(edge.parentId);
 assert.ok(parent, "Every local anastomosis must retain its parent sector");
 assert.ok(edge.a.sector.start >= parent.sector.start - 1e-10);
 assert.ok(edge.a.sector.end <= parent.sector.end + 1e-10);
 assert.ok(edge.b.sector.start >= parent.sector.start - 1e-10);
 assert.ok(edge.b.sector.end <= parent.sector.end + 1e-10);
 const midpoint = { x: (edge.a.x + edge.b.x) / 2, y: (edge.a.y + edge.b.y) / 2 };
 const towardParent = { x: parent.x - midpoint.x, y: parent.y - midpoint.y };
 assert.ok(edge.tangentA.x * towardParent.x + edge.tangentA.y * towardParent.y > 0,
  "local hyphal bridges must curve inward into their parent sector");
 assert.ok(Math.abs(edge.tangentA.x + edge.tangentB.x) < 1e-10);
 assert.ok(Math.abs(edge.tangentA.y + edge.tangentB.y) < 1e-10);
}
assert.equal(petri.stats.interterritoryAnastomoses, 8, "The outer Petri ring must keep its eight inter-universe bridges");

const publicSpace=createPublicMycologyNetwork(publicManifest.domains,publicManifest.mycology);
assert.equal(publicSpace.stats.universeCount,8);
assert.equal(publicSpace.stats.mycologySubpageCount,3);
assert.deepEqual([publicSpace.byId.get("mycology-center").x,publicSpace.byId.get("mycology-center").y],[0,0]);
const publicUniverseRoots=publicManifest.domains.map(universe=>publicSpace.byId.get(universe.id));
const universeRadii=publicUniverseRoots.map(node=>Math.hypot(node.x,node.y));
assert.ok(universeRadii.every(radius=>Math.abs(radius-universeRadii[0])<1e-6),"All eight public universes must occupy one common circle around MYCOLOGIE");
const universeAngles=publicUniverseRoots.map(node=>(Math.atan2(node.y,node.x)+Math.PI*2)%(Math.PI*2)).sort((a,b)=>a-b);
for(let index=0;index<universeAngles.length;index++){
 const next=universeAngles[(index+1)%universeAngles.length]+(index===universeAngles.length-1?Math.PI*2:0);
 assert.ok(Math.abs((next-universeAngles[index])-Math.PI/4)<1e-6,"The eight universe anchors must be spaced at exact 45-degree intervals");
}
const organismPattern=/fiche d[’']organisme|fiche d[’']esp[eè]ce|organism|species|strain|ficha do organismo|ficha da esp[eé]cie|الكائن|النوع/i;
const organismNodes=publicSpace.nodes.filter(node=>node.rootId==="mycology-center"&&node.level>0&&!node.data?.relationOnly&&organismPattern.test(node.title));
assert.ok(organismNodes.length>=20,"The mycology orbit must include the complete set of organism and species pages");
const organismRadii=organismNodes.map(node=>Math.hypot(node.x,node.y));
assert.ok(organismRadii.every(radius=>Math.abs(radius-organismRadii[0])<1e-6),"Every mycology organism/species page must share one common orbit regardless of Notion depth");
const hubSpokes = publicSpace.edges.filter(edge => edge.hubLink && edge.primaryHypha);
assert.equal(hubSpokes.length, 8, "The overview must contain one explicit MYCOLOGIE-to-universe primary cord for each satellite");
for (const universe of publicManifest.domains) {
 const spoke = hubSpokes.find(edge => edge.a.id === "mycology-center" && edge.b.id === universe.id);
 assert.ok(spoke, "MYCOLOGIE must have a direct visible primary cord to " + universe.title);
 assert.equal(spoke.depth, 0);
 assert.equal(spoke.generation, 1);
 assert.ok(spoke.cross && !spoke.verified && !spoke.visualOnly,
  "Primary hub cords are visual hierarchy, not fabricated Notion relations");
}
assert.equal(publicSpace.stats.localAnastomoses,0,"The public graph must not invent lateral links between nearby pages");
assert.equal(publicSpace.edges.filter(edge=>edge.cross&&!edge.verified&&!edge.hubLink).length,0,"Every public cross-branch must be backed by a documented relation or the eight primary hub cords");
assert.ok(publicSpace.edges.some(edge=>edge.fractal&&edge.generation>=1));
assert.ok(publicSpace.nodes.filter(node=>node.level>0&&!node.data?.relationOnly).every(node=>node.parent&&publicSpace.byId.has(node.parent)));
assert.ok(publicSpace.nodes.filter(node=>node.data?.relationOnly).every(node=>node.parent&&publicSpace.byId.has(node.parent)),"Reference-only pages must retain their referring page as visual parent");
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
assert.match(publicRenderer,/publicCore: 0xc58a3e/);
assert.match(publicRenderer,/colorRootLabels: true/);
assert.match(publicRenderer,/highlightHubSubpages: true/);
assert.match(publicRenderer,/centerRootLabelAbove: true/);
assert.match(sharedRenderer,/const colorRootLabels = options\.colorRootLabels === true/);
assert.match(sharedRenderer,/const highlightHubSubpages = options\.highlightHubSubpages === true/);
assert.match(sharedRenderer,/const centerRootLabelAbove = options\.centerRootLabelAbove === true/);
assert.match(publicRenderer,/hub: 1.5/);
assert.match(publicRenderer,/primary: 1.5/);
assert.match(publicRenderer,/verified: 1.2/);
assert.match(publicRenderer,/generation === 1 \? 1\.5 : generation === 2 \? 1\.15 : 0\.85/);
assert.match(publicGraph,/layoutMode: "petri-sphere"/,"The public adapter must opt into the Petri-sphere layout");
assert.match(publicGraph,/universeRadius: options\.layout === "portrait" \? 220 : 340/);
assert.match(publicGraph,/rootSeedIds: ROOT_SEED_IDS/,"Public root identities must remain stable across all languages and viewports");
console.log(JSON.stringify({academy:"shared engine reference",public:"same Academy engine + Notion adapter",academyNodes:academy.nodes.length,publicNodes:publicSpace.nodes.length,mycologySubpages:3},null,2));
