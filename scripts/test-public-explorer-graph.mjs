import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createPublicMycologyNetwork } from "../ecosystem/explorer-2d-graph.js";
import { hierarchyRevealAlpha, edgeBelongsToSelectedUniverse, buildSelectedLineage, edgeConnectsSelectedLineage } from "../ecosystem-core/explorer-2d-reveal.js";

const languages=["fr","en","ar","pt"];
const universeIds=["microbiology","plants","ecology","bioprocesses","biomaterials","instrumentation","digital","physical"];
const collect=(items,output=[])=>{for(const item of items||[]){output.push(item);collect(item.children,output);}return output;};
const revealScales=[0,1.18,1.62,2.2,2.95,3.9,5.1,6.6,8.2];
assert.equal(hierarchyRevealAlpha(1,1,revealScales),0,"The overview must not expose universe subpages before zooming in");
assert.ok(hierarchyRevealAlpha(1.19,1,revealScales)>0&&hierarchyRevealAlpha(1.42,1,revealScales)>=.99,"First-generation sub-universes must fade in at the first zoom stage");
assert.equal(hierarchyRevealAlpha(1.42,2,revealScales),0,"Pages inside sub-universes must remain hidden until the second zoom stage");
assert.ok(hierarchyRevealAlpha(1.63,2,revealScales)>0&&hierarchyRevealAlpha(1.86,2,revealScales)>=.99,"Second-generation pages must fade in at their own zoom stage");
assert.equal(hierarchyRevealAlpha(1.9,3,revealScales),0,"Third-generation pages must remain hidden while second-generation pages are revealed");
assert.ok(hierarchyRevealAlpha(2.21,3,revealScales)>0,"Third-generation links must begin only at their own zoom stage");
assert.equal(hierarchyRevealAlpha(2.0,4,revealScales),0,"Fourth-generation links must not jump ahead of the third-generation stage");
const contextualEdge={a:{rootId:"microbiology"},b:{rootId:"plants"}};
assert.equal(edgeBelongsToSelectedUniverse(contextualEdge,null),false,"Cross-universe links must stay hidden in the overview");
assert.equal(edgeBelongsToSelectedUniverse(contextualEdge,{id:"microbiology",level:0}),true,"Selecting a universe must expose links touching that territory");
assert.equal(edgeBelongsToSelectedUniverse(contextualEdge,{id:"myco-resources",level:1}),false,"Selecting an individual page must not expose the global cross-universe mesh");
const lineageNodes=[{id:"root",parent:null},{id:"branch",parent:"root"},{id:"leaf",parent:"branch"},{id:"sibling",parent:"branch"}];
const lineageById=new Map(lineageNodes.map(node=>[node.id,node]));
const leafLineage=new Set(["root","branch","leaf"]);
assert.deepEqual([...buildSelectedLineage(lineageById.get("leaf"),lineageById)],["leaf","branch","root"],"Selecting a leaf must retain its exact ancestor chain");
assert.equal(edgeConnectsSelectedLineage({a:{id:"branch"},b:{id:"leaf"}},leafLineage),true,"The selected leaf must keep its parent filament visible even before its zoom threshold");
assert.equal(edgeConnectsSelectedLineage({a:{id:"branch"},b:{id:"sibling"}},leafLineage),false,"A selected leaf must not force unrelated sibling filaments into view");




for(const lang of languages){
 const manifest=JSON.parse(readFileSync(new URL(`../ecosystem/notion-tree.${lang}.json`,import.meta.url),"utf8"));
 assert.deepEqual(manifest.domains.map(item=>item.id),universeIds,`${lang}: the canonical eight-universe order must remain stable`);
 assert.equal(manifest.mycology.children.length,3,`${lang}: the MYCOLOGIE page must expose its three direct Notion subpages`);
 const graph=createPublicMycologyNetwork(manifest.domains,manifest.mycology);
 const center=graph.byId.get("mycology-center");
 assert.ok(center);
 assert.deepEqual([center.x,center.y],[0,0],"${lang}: the Academy engine must keep MYCOLOGIE fixed at the origin");
 assert.equal(center.data.notionId,manifest.mycology.notionId);
 assert.equal(center.data.url,`https://app.notion.com/p/${manifest.mycology.notionId}`);
 const subpages=graph.nodes.filter(node=>node.rootId===center.id&&node.parent===center.id);
 assert.equal(subpages.length,3);
 const resources=graph.byId.get("myco-resources");
 assert.equal(resources.data.children.length,4,"The resources page must retain its four real Notion subpages");
 assert.equal(graph.byId.get("myco-oyster").data.children.length,13,"The oyster resource page must expose all 13 child pages");
 assert.equal(graph.byId.get("myco-other").data.children.length,10,"The other fungi page must expose all 10 child pages");
 assert.equal(graph.byId.get("myco-interactions").data.children.length,2,"The root-associated fungi page must preserve its two category pages");
 const rootCategories=graph.byId.get("myco-interactions").data.children;
 assert.equal(rootCategories.length,2);
 assert.deepEqual(rootCategories.map(page=>page.children.length).sort((a,b)=>a-b),[4,8]);
 assert.ok(graph.stats.mycologyBranchPageCount>=40,`${lang}: the full nested mycology branch must be represented`);
 assert.ok(subpages.every(node=>node.data.parentNotionId===manifest.mycology.notionId));

 const roots=universeIds.map(id=>graph.byId.get(id));
 assert.equal(center.r,12,"The public MYCOLOGIE anchor must use the same restrained radius as the Academy core");
 assert.ok(roots.every(root=>root.r===12),"All eight public domain anchors must match the Academy's 12px anchor radius");
 assert.ok(graph.nodes.filter(node=>node.level>0).every(node=>node.r<=6.75),"Page anchors must stay smaller than domain anchors and shrink by generation");
 assert.ok(graph.nodes.filter(node=>node.level===1).every(node=>node.r===6.75),"First-generation page anchors must use the Academy radius");

 const portraitGraph=createPublicMycologyNetwork(manifest.domains,manifest.mycology,{layout:"portrait"});
 const portraitRoots=universeIds.map(id=>portraitGraph.byId.get(id));
 const portraitWidth=Math.max(...portraitRoots.map(node=>node.x))-Math.min(...portraitRoots.map(node=>node.x));
 const portraitHeight=Math.max(...portraitRoots.map(node=>node.y))-Math.min(...portraitRoots.map(node=>node.y));
 const portraitRadii=portraitRoots.map(node=>Math.hypot(node.x,node.y));
 assert.ok(portraitRadii.every(radius=>Math.abs(radius-portraitRadii[0])<1e-7), `${lang}: portrait universes must remain on one exact circle`);
 const portraitAngles=portraitRoots.map(node=>((Math.atan2(node.y,node.x)+Math.PI*2)%(Math.PI*2))).sort((a,b)=>a-b);
 const portraitGaps=portraitAngles.map((angle,index)=>(portraitAngles[(index+1)%portraitAngles.length]-angle+Math.PI*2)%(Math.PI*2));
 assert.ok(portraitGaps.every(gap=>Math.abs(gap-Math.PI/4)<1e-7), `${lang}: portrait universes must keep exact 45-degree intervals`);
 assert.ok(Math.abs(portraitHeight-portraitWidth)<1e-7, `${lang}: portrait universe geometry must remain circular, not compressed into an ellipse`);
 assert.ok(portraitWidth<560, `${lang}: portrait universe circle must remain compact enough for the mobile overview (width=${portraitWidth})`);
 assert.ok(portraitHeight<650, `${lang}: portrait universe circle must fit the mobile overview (height=${portraitHeight})`);
 assert.ok(roots.every(Boolean));
 assert.equal(graph.stats.universeCount,8);
 assert.equal(graph.stats.inoculationPoints,8);
 assert.ok(roots.every(root=>root.parent===null),"The eight universe pages must remain Notion siblings, not children of MYCOLOGIE");
 const hubSpokes=graph.edges.filter(edge=>edge.hubLink&&edge.primaryHypha);
 assert.equal(hubSpokes.length,8,"The public radial overview must draw eight MYCOLOGIE-to-universe primary cords");
 assert.ok(universeIds.every(id=>hubSpokes.some(edge=>edge.a.id==="mycology-center"&&edge.b.id===id)),"Every public universe must have exactly one direct visual hierarchy cord from MYCOLOGIE");
 assert.ok(hubSpokes.every(edge=>edge.depth===0&&edge.generation===1&&edge.cross&&!edge.verified&&!edge.visualOnly&&edge.basis==="hierarchy"),"Primary cords must be visual hierarchy cues, not fabricated Notion relations or secondary biological anastomoses");

 const rootRadii=roots.map(root=>Math.hypot(root.x,root.y));
 assert.ok(rootRadii.every(radius=>Math.abs(radius-rootRadii[0])<1e-7),`${lang}: all eight public universes must share one exact radius`);
 const angles=roots.map(root=>((Math.atan2(root.y,root.x)+Math.PI*2)%(Math.PI*2))).sort((a,b)=>a-b);
 const gaps=angles.map((angle,index)=>(angles[(index+1)%angles.length]-angle+Math.PI*2)%(Math.PI*2));
 assert.ok(gaps.every(gap=>Math.abs(gap-Math.PI/4)<1e-7),`${lang}: the public graph must use exact 45-degree universe spacing`);

 const manifestPages=[manifest.mycology,...collect(manifest.mycology.children),...collect(manifest.domains)]
  .filter(page=>page.notionId&&page.kind!=="label");
 const expectedIds=new Set(manifestPages.map(page=>page.notionId));
 const graphPages=graph.nodes.filter(node=>node.data?.notionId);
 const actualIds=new Set(graphPages.map(node=>node.data.notionId));
 assert.deepEqual(actualIds,expectedIds,`${lang}: every canonical Notion page must be represented`);
 assert.equal(graphPages.length,actualIds.size,`${lang}: Notion pages must have exactly one spatial identity`);
 assert.ok(graphPages.every(node=>node.data.url===`https://app.notion.com/p/${node.data.notionId}`));
 const relationOnlyPages=graphPages.filter(node=>node.data.relationOnly);
 assert.ok(relationOnlyPages.every(node=>node.parent===null),`${lang}: linked pages absent from the canonical tree must not acquire false Notion parentage`);
 assert.ok(relationOnlyPages.every(node=>graph.edges.some(edge=>edge.verified&&edge.basis==="notion-link"&&(edge.a.id===node.id||edge.b.id===node.id))),`${lang}: every reference-only page must retain a documented Notion link`);
 assert.ok(graph.edges.filter(edge=>edge.fractal).every(edge=>edge.a.id===edge.b.parent),"Hierarchy filaments must preserve actual page parentage");
 const localReferenceEdges=graph.edges.filter(edge=>edge.localReferenceLink===true);
 assert.equal(localReferenceEdges.length,relationOnlyPages.length,lang+": every reference-only page must have one local visible Notion-link filament");
 assert.ok(localReferenceEdges.every(edge=>!edge.cross&&edge.verified&&edge.basis==="notion-link"&&edge.b.data?.relationOnly),lang+": same-universe reference filaments must remain local, documented and outside the cross-universe visibility gate");
 assert.ok(localReferenceEdges.every(edge=>edge.generation===edge.b.level&&edge.depth===edge.b.level),lang+": local reference filaments must reveal at the same zoom generation as their referenced page");
 assert.equal(graph.stats.localReferenceConnections,relationOnlyPages.length,lang+": local reference connection metrics must cover every reference-only page");
 assert.equal(graph.stats.unconnectedReferencePages,0,lang+": no reference-only page may remain visually disconnected");
 const hierarchyEdges=graph.edges.filter(edge=>!edge.cross&&!edge.localAnastomosis&&!edge.localReferenceLink);
 const hierarchyChildIds=new Set(hierarchyEdges.map(edge=>edge.b.id));
 const canonicalChildren=graph.nodes.filter(node=>node.parent&&!node.data?.relationOnly);
 assert.equal(hierarchyEdges.length,canonicalChildren.length,lang+": every canonical sub-universe and page must have exactly one incoming hierarchy connection");
 assert.ok(canonicalChildren.every(node=>hierarchyChildIds.has(node.id)&&hierarchyEdges.some(edge=>edge.a.id===node.parent&&edge.b.id===node.id)),lang+": every nested page must remain visibly connected to its exact Notion parent");

 assert.ok(graph.edges.filter(edge=>edge.cross&&edge.verified).every(edge=>["notion-link","page-content"].includes(edge.basis)));
 const organismNodes=graph.nodes.filter(node=>node.rootId===center.id&&node.level>0&&!node.data?.relationOnly&&/fiche d[’']organisme|fiche d[’']esp[eè]ce|organisme|esp[eè]ce|organism|species|strain|ficha do organismo|ficha da esp[eé]cie|الكائن|النوع/i.test(node.title));
 assert.ok(organismNodes.length>=20,`${lang}: the mycology organism orbit must include all canonical organism and species records`);
 const organismRadii=organismNodes.map(node=>Math.hypot(node.x,node.y));
 assert.ok(organismRadii.every(radius=>Math.abs(radius-organismRadii[0])<1e-7),`${lang}: every mycology organism must sit on one shared orbit`);
 const organismAngles=organismNodes.map(node=>((Math.atan2(node.y,node.x)+Math.PI*2)%(Math.PI*2))).sort((a,b)=>a-b);
 const organismGaps=organismAngles.map((angle,index)=>(organismAngles[(index+1)%organismAngles.length]-angle+Math.PI*2)%(Math.PI*2));
 assert.ok(organismGaps.every(gap=>Math.abs(gap-Math.PI*2/organismNodes.length)<1e-7),`${lang}: mycology organisms must be evenly distributed around their shared orbit`);
 assert.ok(graph.stats.localAnastomoses>0,"The public overview must retain the Academy engine local biological anastomoses");
 assert.equal(graph.stats.interterritoryAnastomoses,8,"The eight scientific universes must be joined by eight visual-only ring hyphae");
 assert.equal(graph.stats.interterritoryConnected,true,"The eight universe territories must form one connected mycelial network");
 const interterritory=graph.edges.filter(edge=>edge.interterritory===true);
 assert.equal(interterritory.length,8);
 assert.ok(interterritory.every(edge=>edge.visualOnly&&edge.anastomosis&&edge.cross),"Interterritory hyphae must remain visual-only anastomoses");
 assert.ok(interterritory.every(edge=>!edge.a.data?.relationOnly&&!edge.b.data?.relationOnly),"Reference-only Notion pages must not become false terminal anchors for interterritory bridges");
 assert.ok(interterritory.every(edge=>!edge.verified&&!edge.fractal),"Visual bridges must not masquerade as Notion relations or hierarchy edges");
 const parentEdgeByChild=new Map(graph.edges.filter(edge=>!edge.cross).map(edge=>[edge.b.id,edge]));
 for(const edge of interterritory){
  for(const [node,tangent] of [[edge.a,edge.tangentA],[edge.b,edge.tangentB]]){
   const parent=parentEdgeByChild.get(node.id)?.a;
   assert.ok(parent&&tangent,"Every bridge endpoint must attach to a terminal hypha");
   const dx=node.x-parent.x,dy=node.y-parent.y,length=Math.hypot(dx,dy);
   assert.ok((dx*tangent.x+dy*tangent.y)/length>.999,"Cubic bridge tangents must align with their terminal hyphae");
  }
 }

 const interterritoryAdjacency=new Map(universeIds.map(id=>[id,new Set()]));
 for(const edge of interterritory){
  interterritoryAdjacency.get(edge.a.rootId).add(edge.b.rootId);
  interterritoryAdjacency.get(edge.b.rootId).add(edge.a.rootId);
 }
 const connected=new Set(),queue=[universeIds[0]];
 while(queue.length){const id=queue.shift();if(connected.has(id))continue;connected.add(id);queue.push(...interterritoryAdjacency.get(id));}
 assert.equal(connected.size,8,"Eight ring bridges must connect all eight peripheral universes");

 assert.ok(graph.edges.filter(edge=>edge.cross&&!edge.verified&&!edge.interterritory&&!edge.hubLink).every(edge=>edge.localAnastomosis&&edge.a.rootId===edge.b.rootId),"Local anastomoses must remain inside their own Notion universe; primary hub cords are a separate structural class");
 assert.equal(graph.stats.nodeCount,graph.nodes.length);
 assert.equal(graph.stats.edgeCount,graph.edges.length);
 const repeat=createPublicMycologyNetwork(manifest.domains,manifest.mycology);
 assert.deepEqual(graph.nodes.map(node=>[node.id,node.x,node.y]),repeat.nodes.map(node=>[node.id,node.x,node.y]),"The same Notion tree must produce deterministic Academy geometry");
 console.log(`✓ ${lang}: MYCOLOGIE + 3 subpages + 8 universes + ${graphPages.length} canonical pages`);
}

const explorer=readFileSync(new URL("../ecosystem/explorer-2d.js",import.meta.url),"utf8");
assert.match(explorer,/if\(n\)activateNode\(n\)/,"A single click must select a node");
assert.match(explorer,/selection-open-link/,"Every selected page must expose an explicit Notion action");
assert.match(explorer,/function renderPageIndex\(/,"The public explorer must expose a visible index of every Notion page");
assert.match(explorer,/nodes\.filter\(node=>node\.data\?\.notionId\)/,"The page index must be generated from all graph nodes, not a hand-maintained subset");
assert.match(readFileSync(new URL("../ecosystem/explorer-2d.html",import.meta.url),"utf8"),/id="pageIndexResults"/,"The public explorer must render the searchable page index");
const publicRenderer=readFileSync(new URL("../ecosystem/explorer-2d-pixi.js",import.meta.url),"utf8");
assert.match(publicRenderer,/backgroundColor: 0x071b36/,"The public visual theme must use BA Labs night blue");
assert.match(publicRenderer,/fullRootLabels: true/,"The desktop overview must show complete scientific universe names");
assert.match(publicRenderer,/hub: 1\.5/,"Public hub filaments must use the Academy stroke weight");
assert.match(publicRenderer,/primary: 1\.5/,"Public primary filaments must use the Academy stroke weight");
assert.match(publicRenderer,/generation: \(generation\) => Math\.max\(0\.45, generation === 1 \? 1\.5 : generation === 2 \? 1\.15 : 0\.85\)/,"Public generation filaments must use Academy-scale widths");
assert.match(explorer,/mycologyChildren=data\.mycology\?\.children\|\|\[\]/,"The site must load MYCOLOGIE subpages from its language manifest");
assert.doesNotMatch(explorer,/DOUBLE-CLICK|DOUBLE CLICK|e\.detail<2/,"Navigation must not require a double-click");
assert.match(explorer,/function syncExplorerUrl\(/,"Selecting a Notion node must create a shareable deep link");
assert.match(explorer,/searchParams\.set\("node",selected\.id\)/,"The selected node ID must be encoded in the URL");
assert.match(explorer,/requestedNodeId/,"A shared deep link must restore the selected page after loading the manifest");
console.log("✓ public single-click and manifest-driven Notion navigation contract");
