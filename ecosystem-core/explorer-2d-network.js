// Shared graph geometry for the BA Labs Academy and public Notion explorers.
// Both spaces share branching, relaxation and anastomosis rules. Root anchor
// fields and territory mass are configurable for graphs with different root counts.
const clamp=(v,a,b)=>Math.max(a,Math.min(b,v));
const hash=s=>{let n=2166136261;for(let i=0;i<s.length;i++)n=Math.imul(n^s.charCodeAt(i),16777619);return n>>>0};


/**
 * Organic territory packing + local collision relaxation.
 * The knowledge graph is immutable here: only visual coordinates are adjusted.
 */
function packRootTerritories(nodes,tree,options={}){
 const fixedRootIds=new Set(options.fixedRootIds||[]);
 const roots=nodes.filter(n=>n.level===0&&!fixedRootIds.has(n.id));
 if(roots.length<2)return;
 const original=new Map(roots.map(r=>[r.id,{x:r.x,y:r.y}]));
 // Keep root territories identical across the public and Academy trees.
 // Content depth must not move the eight shared universe anchors.
 const territoryMass=Number.isFinite(options.rootTerritoryMass)?Math.max(1,options.rootTerritoryMass):144;
 const mass=new Map(tree.map(root=>[root.id,territoryMass]));
 const radius=r=>92+Math.sqrt(mass.get(r.id)||1)*8.5;
 for(let pass=0;pass<34;pass++){
  const shifts=new Map(roots.map(r=>[r.id,{x:0,y:0}]));
  for(let i=0;i<roots.length;i++)for(let j=i+1;j<roots.length;j++){
   const a=roots[i],b=roots[j],dx=b.x-a.x,dy=b.y-a.y;
   let d=Math.hypot(dx,dy);
   const min=radius(a)+radius(b)+34;
   if(d>=min)continue;
   if(d<.001){const h=hash(a.id+"|"+b.id);d=1;const angle=(h%6283)/1000;const ux=Math.cos(angle),uy=Math.sin(angle);shifts.get(a.id).x-=ux*8;shifts.get(a.id).y-=uy*8;shifts.get(b.id).x+=ux*8;shifts.get(b.id).y+=uy*8;continue;}
   const force=Math.min(8,(min-d)*.17),ux=dx/d,uy=dy/d;
   shifts.get(a.id).x-=ux*force;shifts.get(a.id).y-=uy*force;
   shifts.get(b.id).x+=ux*force;shifts.get(b.id).y+=uy*force;
  }
  for(const root of roots){
   const s=shifts.get(root.id),base=original.get(root.id);
   root.x+=s.x+(base.x-root.x)*.035;
   root.y+=s.y+(base.y-root.y)*.035;
  }
 }
 for(const root of roots){
  const dx=root.x-original.get(root.id).x,dy=root.y-original.get(root.id).y;
  for(const n of nodes)if(n.rootId===root.id){n.x+=dx;n.y+=dy;}
 }
}
function relaxBiologicalMorphology(nodes,edges){
 const parentPairs=new Set(edges.filter(e=>!e.cross).map(e=>[e.a.id,e.b.id].sort().join("|")));
 const branchParents=new Set(edges.filter(e=>!e.cross).map(e=>e.a.id));
 const leaves=nodes.filter(n=>n.level>0&&!branchParents.has(n.id));
 const leafIds=new Set(leaves.map(n=>n.id));
 const cellSize=96;
 for(let pass=0;pass<22;pass++){
  const grid=new Map();
  for(const n of nodes){
   const key=Math.floor(n.x/cellSize)+":"+Math.floor(n.y/cellSize);
   if(!grid.has(key))grid.set(key,[]);
   grid.get(key).push(n);
  }
  const delta=new Map(nodes.map(n=>[n.id,{x:0,y:0,count:0}]));
  for(const a of nodes){
   const gx=Math.floor(a.x/cellSize),gy=Math.floor(a.y/cellSize);
   for(let ox=-1;ox<=1;ox++)for(let oy=-1;oy<=1;oy++){
    const bucket=grid.get((gx+ox)+":"+(gy+oy));if(!bucket)continue;
    for(const b of bucket){
     if(a.id>=b.id)continue;
     const bothTerminal=leafIds.has(a.id)&&leafIds.has(b.id);
     const sameTerritory=a.rootId===b.rootId;
     // Keep root territories distinct while allowing a gentle repulsion
     // between neighbouring branches that drift across territory boundaries.
     if(!sameTerritory&&a.level===0&&b.level===0)continue;
     if(sameTerritory&&parentPairs.has([a.id,b.id].sort().join("|")))continue;
     const dx=b.x-a.x,dy=b.y-a.y;
     let d=Math.hypot(dx,dy);
     const min=bothTerminal?82:sameTerritory?Math.max(23,a.r+b.r+13):Math.max(34,a.r+b.r+22);
     if(d>=min)continue;
     if(d<.001){const h=hash(a.id+"|"+b.id),angle=(h%6283)/1000;d=1;
      const ux=Math.cos(angle),uy=Math.sin(angle),f=bothTerminal?4:2;
      const da=delta.get(a.id),db=delta.get(b.id);
      if(a.level>0){da.x-=ux*f;da.y-=uy*f;da.count++;}
      if(b.level>0){db.x+=ux*f;db.y+=uy*f;db.count++;}
      continue;
     }
     const force=Math.min(bothTerminal?(sameTerritory?7:2.4):(sameTerritory?3.2:1.35),(min-d)*(bothTerminal?(sameTerritory?.24:.10):(sameTerritory?.16:.09)));
     const ux=dx/d,uy=dy/d;
     const wa=a.level===0?0:leafIds.has(a.id)?.78:.42;
     const wb=b.level===0?0:leafIds.has(b.id)?.78:.42;
     const total=wa+wb;if(!total)continue;
     const da=delta.get(a.id),db=delta.get(b.id);
     da.x-=ux*force*wa/total;da.y-=uy*force*wa/total;da.count++;
     db.x+=ux*force*wb/total;db.y+=uy*force*wb/total;db.count++;
    }
   }
  }
  for(const n of nodes){
   if(n.level===0)continue;
   const d=delta.get(n.id),length=Math.hypot(d.x,d.y);
   if(!length)continue;
   const cap=leafIds.has(n.id)?5.5:2.8,scale=Math.min(1,cap/length);
   n.x+=d.x*scale;n.y+=d.y*scale;
  }
 }
}


function addInterterritoryAnastomoses(nodes, edges, rootIds) {
 const ids=[...new Set(rootIds||[])];
 if(ids.length<2)return {count:0,connected:ids.length<=1};
 const branchParents=new Set(edges.filter(e=>!e.cross).map(e=>e.a.id));
 const groups=new Map(ids.map(id=>[id,[]]));
 for(const node of nodes){
  if(groups.has(node.rootId)&&node.level>0&&!branchParents.has(node.id))groups.get(node.rootId).push(node);
 }
 if(ids.some(id=>groups.get(id).length===0))return {count:0,connected:false};
 const parentEdgeByChild=new Map(edges.filter(edge=>!edge.cross).map(edge=>[edge.b.id,edge]));
 const outwardTangent=node=>{
  const parentEdge=parentEdgeByChild.get(node.id);
  if(!parentEdge)return {x:1,y:0};
  const dx=node.x-parentEdge.a.x,dy=node.y-parentEdge.a.y,length=Math.hypot(dx,dy)||1;
  return {x:dx/length,y:dy/length};
 };
 const candidates=[];
 for(let i=0;i<ids.length;i++)for(let j=i+1;j<ids.length;j++){
  let best=null;
  for(const a of groups.get(ids[i]))for(const b of groups.get(ids[j])){
   const distance=Math.hypot(a.x-b.x,a.y-b.y);
   if(!best||distance<best.distance)best={a,b,distance};
  }
  if(best)candidates.push({...best,roots:[ids[i],ids[j]]});
 }
 candidates.sort((a,b)=>a.distance-b.distance||a.a.id.localeCompare(b.a.id)||a.b.id.localeCompare(b.b.id));
 const parent=new Map(ids.map(id=>[id,id]));
 const find=id=>{while(parent.get(id)!==id)id=parent.get(id);return id;};
 let count=0;
 for(const pair of candidates){
  const a=find(pair.roots[0]),b=find(pair.roots[1]);
  if(a===b)continue;
  parent.set(a,b);
  const key=[pair.a.id,pair.b.id].sort().join("|");
  edges.push({
   a:pair.a,b:pair.b,depth:Math.max(pair.a.level,pair.b.level),
   tangentA:outwardTangent(pair.a),tangentB:outwardTangent(pair.b),
   cross:true,visualOnly:true,anastomosis:true,interterritory:true,
   seed:hash("interterritory|"+key)
  });
  count++;
  if(count===ids.length-1)break;
 }
 return {count,connected:count===ids.length-1};
}


function subtreeWeight(node, cache = new Map()) {
 if (cache.has(node)) return cache.get(node);
 const children = node.children || [];
 const weight = children.length ? children.reduce((sum, child) => sum + subtreeWeight(child, cache), 0) : 1;
 cache.set(node, weight);
 return weight;
}

function allocateAngularSectors(children, start, end, minimumGap, circular = false) {
 if (!children.length) return [];
 if (children.length === 1) return [{ node: children[0], start, end, center: (start + end) / 2, gapAfter: 0 }];
 const span = Math.max(0, end - start);
 const gapCount = circular ? children.length : children.length - 1;
 const gap = Math.min(minimumGap, span / (children.length * 2.5));
 const usable = Math.max(0, span - gap * gapCount);
 const weights = children.map(child => subtreeWeight(child));
 const totalWeight = weights.reduce((sum, value) => sum + value, 0) || children.length;
 let cursor = start;
 return children.map((node, index) => {
  const width = usable * weights[index] / totalWeight;
  const sector = { node, start: cursor, end: cursor + width, center: cursor + width / 2, gapAfter: gap };
  cursor += width + gap;
  return sector;
 });
}

function createPetriSphereLayout(tree, options = {}) {
 const coreId = options.coreRootId || options.fixedRootIds?.[0]
  || tree.find(root => /MYC|MYCOLOG/i.test(String(root.id) + " " + String(root.title)))?.id
  || tree[0]?.id;
 const core = tree.find(root => root.id === coreId);
 if (!core) throw new Error("Petri-sphere geometry requires a central MYCOLOGIE root.");
 const satellites = tree.filter(root => root.id !== coreId);
 if (satellites.length !== 8) throw new Error("Petri-sphere geometry requires exactly eight satellite universes.");
 const rootLayoutIds = options.rootLayoutIds || tree.map(root => root.id);
 const rootSeedIds = options.rootSeedIds || rootLayoutIds;
 const fixedRootIds = new Set(options.fixedRootIds || [coreId]);
 const universeRadius = Number.isFinite(options.universeRadius) ? options.universeRadius : 340;
 const universeStep = Number.isFinite(options.universeStep) ? options.universeStep : 148;
 const coreStep = Number.isFinite(options.coreStep) ? options.coreStep : 48;
 const outerGap = Number.isFinite(options.outerAngularGap) ? options.outerAngularGap : 0.075;
 const nestedGap = Number.isFinite(options.minimumAngularGap) ? options.minimumAngularGap : 0.045;
 const startAngle = Number.isFinite(options.startAngle) ? options.startAngle : -Math.PI / 2;
 const nodes = [], edges = [], byId = new Map();
 const weightCache = new Map();
 const addRoot = (root, index, isCore, sector) => {
  const layoutIndex = tree.indexOf(root);
  const layoutId = rootLayoutIds[layoutIndex] || root.id;
  const seedId = rootSeedIds[layoutIndex] || layoutId;
  const seed = hash(seedId);
  const angle = isCore ? 0 : sector.center;
  const radius = isCore ? 0 : universeRadius;
  const rootRadius = Number.isFinite(root.data?.r) ? Math.max(12, root.data.r) : Number.isFinite(root.r) ? Math.max(12, root.r) : 12;
  const rootNode = {
   id: root.id, title: root.title, x: Math.cos(angle) * radius, y: Math.sin(angle) * radius,
   r: rootRadius, level: 0, data: root, rootId: root.id, colorKey: layoutId,
   parent: null, angle, sector: isCore ? { start: -Math.PI, end: Math.PI, center: 0, gapAfter: 0 } : sector,
   shell: isCore ? 0 : 1, seed
  };
  nodes.push(rootNode); byId.set(root.id, rootNode);
  const walk = (data, parent, depth, parentSector, coreTerritory = false) => {
   const children = data.children || [];
   if (!children.length) return;
   const sectors = allocateAngularSectors(children, parentSector.start, parentSector.end, nestedGap, coreTerritory && parent.level === 0);
   for (const item of sectors) {
    const child = item.node;
    const childSeed = hash(child.id);
    const width = item.end - item.start;
    const jitter = width > 0.012 ? (((childSeed & 65535) / 65535) - 0.5) * width * 0.18 : 0;
    const angle = Math.max(item.start + width * 0.08, Math.min(item.end - width * 0.08, item.center + jitter));
    const radialBase = coreTerritory ? 70 + depth * coreStep : universeRadius + depth * universeStep;
    // Exact generation shells: all nodes at a given depth share one radius.
    const radial = Math.max(24, radialBase);
    const node = {
     id: child.id, title: child.title, x: Math.cos(angle) * radial, y: Math.sin(angle) * radial,
     r: Math.max(2.1, 8 - depth * 1.25), level: depth, data: child, rootId: root.id,
     colorKey: layoutId, parent: parent.id, angle,
     sector: { start: item.start, end: item.end, center: item.center, gapAfter: item.gapAfter },
     shell: coreTerritory ? depth : depth + 1, seed: childSeed
    };
    nodes.push(node); byId.set(node.id, node);
    edges.push({ a: parent, b: node, depth, seed: childSeed, sector: node.sector });
    walk(child, node, depth + 1, node.sector, coreTerritory);
   }
  };
  const rootSector = isCore ? { start: -Math.PI, end: Math.PI, center: 0 } : sector;
  walk(root, rootNode, 1, rootSector, isCore);
 };
 addRoot(core, 0, true, { start: -Math.PI, end: Math.PI, center: 0 });
 const step = Math.PI * 2 / satellites.length;
 satellites.forEach((root, index) => {
  const center = startAngle + index * step;
  const sector = { start: center - (step - outerGap) / 2, end: center + (step - outerGap) / 2, center, gapAfter: outerGap };
  addRoot(root, index + 1, false, sector);
 });
 return { nodes, edges, byId, satelliteRootIds: satellites.map(root => root.id) };
}

function addPetriLocalAnastomoses(nodes, edges) {
 const byId = new Map(nodes.map(node => [node.id, node]));
 const childrenByParent = new Map();
 for (const node of nodes) {
  if (node.level === 0 || !node.parent) continue;
  if (!childrenByParent.has(node.parent)) childrenByParent.set(node.parent, []);
  childrenByParent.get(node.parent).push(node);
 }
 const existing = new Set(edges.filter(edge => edge.cross).map(edge => [edge.a.id, edge.b.id].sort().join("|")));
 let count = 0;
 for (const [parentId, children] of [...childrenByParent.entries()].sort(([a], [b]) => a.localeCompare(b))) {
  const parent = byId.get(parentId);
  if (!parent || parent.level > 1 || children.length < 3) continue;
  let best = null;
  for (let i = 0; i < children.length; i++) {
   for (let j = i + 1; j < children.length; j++) {
    const a = children[i], b = children[j];
    if (a.rootId !== b.rootId || a.level !== b.level) continue;
    const key = [a.id, b.id].sort().join("|");
    if (existing.has(key)) continue;
    const distance = Math.hypot(a.x - b.x, a.y - b.y);
    if (distance < 22 || distance > 150) continue;
    if (!best || distance < best.distance) best = { a, b, distance, key };
   }
  }
  if (!best) continue;
  const dx = best.b.x - best.a.x, dy = best.b.y - best.a.y;
  const length = Math.hypot(dx, dy) || 1;
  let nx = -dy / length, ny = dx / length;
  const midpoint = { x: (best.a.x + best.b.x) / 2, y: (best.a.y + best.b.y) / 2 };
  const towardParent = { x: parent.x - midpoint.x, y: parent.y - midpoint.y };
  if (nx * towardParent.x + ny * towardParent.y < 0) { nx = -nx; ny = -ny; }
  edges.push({
   a: best.a, b: best.b, depth: best.a.level,
   tangentA: { x: nx, y: ny }, tangentB: { x: -nx, y: -ny },
   cross: true, visualOnly: true, anastomosis: true, localAnastomosis: true,
   parentId, seed: hash("petri-local|" + best.key)
  });
  existing.add(best.key);
  count++;
 }
 return { count };
}

function addPetriRingAnastomoses(nodes, edges, rootIds) {
 const ids = [...new Set(rootIds || [])];
 if (ids.length < 2) return { count: 0, connected: false };
 const branchParents = new Set(edges.filter(edge => !edge.cross).map(edge => edge.a.id));
 const groups = new Map(ids.map(id => [id, nodes.filter(node => node.rootId === id && node.level > 0 && !branchParents.has(node.id) && !node.data?.relationOnly)]));
 if (ids.some(id => !groups.get(id).length)) return { count: 0, connected: false };
 const parentEdgeByChild = new Map(edges.filter(edge => !edge.cross).map(edge => [edge.b.id, edge]));
 const tangent = node => {
  const edge = parentEdgeByChild.get(node.id);
  if (!edge) return { x: 1, y: 0 };
  const dx = node.x - edge.a.x, dy = node.y - edge.a.y, length = Math.hypot(dx, dy) || 1;
  return { x: dx / length, y: dy / length };
 };
 let count = 0;
 for (let index = 0; index < ids.length; index++) {
  const aId = ids[index], bId = ids[(index + 1) % ids.length];
  let best = null;
  for (const a of groups.get(aId)) for (const b of groups.get(bId)) {
   const distance = Math.hypot(a.x - b.x, a.y - b.y);
   if (!best || distance < best.distance) best = { a, b, distance };
  }
  if (!best) continue;
  const key = [best.a.id, best.b.id].sort().join("|");
  edges.push({
   a: best.a, b: best.b, depth: Math.max(best.a.level, best.b.level),
   tangentA: tangent(best.a), tangentB: tangent(best.b), cross: true,
   visualOnly: true, anastomosis: true, interterritory: true, seed: hash("petri-ring|" + key)
  });
  count++;
 }
 return { count, connected: count === ids.length };
}

export function createVernpixiNetwork(tree,options={}){
 let nodes=[],edges=[],byId=new Map(),relationIndex=new Map();
  nodes=[];edges=[];byId.clear();
  const roots=tree.length;
  const sphericalMode = options.layoutMode === "petri-sphere";
  let sphericalRootIds = [];
  if (sphericalMode) {
   const layout = createPetriSphereLayout(tree, options);
   nodes = layout.nodes; edges = layout.edges; byId = layout.byId;
   sphericalRootIds = layout.satelliteRootIds;
  } else {
  const rootLayoutIds=options.rootLayoutIds||tree.map(root=>root.id);
  const rootSeedIds=options.rootSeedIds||rootLayoutIds;
  // Uneven biological field anchors: deliberately not an eight-spoke radial layout.
  // Stable per-universe jitter keeps positions deterministic across reloads.
  const anchors=options.rootAnchors||[[-.62,-.34],[-.17,-.62],[.39,-.48],[.68,.08],[.24,.53],[-.34,.57],[-.70,.19],[.02,-.02]];
  const fixedRootIds=new Set(options.fixedRootIds||[]);
  tree.forEach((root,i)=>{
   const anchor=anchors[i%anchors.length],layoutId=rootLayoutIds[i%rootLayoutIds.length],seed=hash(rootSeedIds[i%rootSeedIds.length]),fixed=fixedRootIds.has(root.id);
   const rx=anchor[0]*510+(fixed?0:((seed&255)/255-.5)*58);
   const ry=anchor[1]*430+(fixed?0:(((seed>>>8)&255)/255-.5)*54);
   const angle=fixed?0:Math.atan2(ry,rx)+(((seed>>>16)&255)/255-.5)*.34;
   const rootRadius=Number.isFinite(root.data?.r)?Math.max(12,root.data.r):Number.isFinite(root.r)?Math.max(12,root.r):12;
   const rootNode={id:root.id,title:root.title,x:rx,y:ry,r:rootRadius,level:0,data:root,rootId:root.id,colorKey:layoutId,parent:null,angle};
   nodes.push(rootNode);byId.set(root.id,rootNode);
   const walk=(data,parent,depth,branchAngle,path)=>{
    const kids=data.children||[];if(!kids.length)return;
    const spread=Math.min(2.45,1.05+Math.log2(kids.length+1)*.42);
    const dist=depth===1?195+Math.sqrt(kids.length)*12:depth===2?160+Math.sqrt(kids.length)*28:depth===3?86+Math.sqrt(kids.length)*16:Math.max(29,47-depth*2);
    kids.forEach((child,j)=>{
     const hsh=hash(child.id),fraction=kids.length===1?0:(j/(kids.length-1)-.5);
     const jitter=((hsh%1000)/1000-.5)*.3;
     // A smooth, position-dependent curl field bends neighbouring hyphae in related,
     // but not identical, directions. This avoids a repeated starburst at every node.
     const fieldX=Math.sin(parent.x*.0021+parent.y*.0013+depth*.73);
     const fieldY=Math.cos(parent.y*.0018-parent.x*.0011-depth*.51);
     const curl=Math.atan2(fieldY,fieldX)*.22;
     const a=branchAngle+curl+fraction*spread+jitter;
     const bend=dist*(.72+((hsh>>>8)%56)/100);
     const lateral=((hsh>>>17)&255)/255-.5;
     const sway=depth>1?lateral*Math.min(22,dist*.16):0;
     const x=parent.x+Math.cos(a)*bend-Math.sin(a)*sway,y=parent.y+Math.sin(a)*bend+Math.cos(a)*sway;
     const n={id:child.id,title:child.title,x,y,r:Math.max(2.1,8-depth*1.25),level:depth,data:child,rootId:root.id,colorKey:layoutId,parent:parent.id,angle:a};
     nodes.push(n);byId.set(n.id,n);edges.push({a:parent,b:n,depth,seed:hsh});
     const nextDrift=Math.sin((n.x+n.y)*.0017+hsh*.000001)*.16;
     walk(child,n,depth+1,a+(fraction*.22)+jitter*.45+nextDrift,path.concat(child.id));
    });
   };
   walk(root,rootNode,1,angle,[]);
  });
  // Rebalance root territories, then relax local crowding. Leaf tips stay present
  // in the topology but receive a stronger minimum separation in visual space.
  packRootTerritories(nodes,tree,options);
  relaxBiologicalMorphology(nodes,edges);

  }
  // Cross-universe connections come only from the Notion relation manifest.
  // page-content links are explicitly distinguished from direct Notion hyperlinks.
  relationIndex=new Map();const relationPairs=new Set();
  let verifiedRelationCount=0,explicitRelationCount=0,contentRelationCount=0;
  const addRelationIndex=(id,entry)=>{if(!relationIndex.has(id))relationIndex.set(id,[]);relationIndex.get(id).push(entry);};
  tree.forEach(root=>{
   const source=byId.get(root.id);if(!source)return;
   for(const relation of root.relations||[]){
    const target=byId.get(relation.target);if(!target||target.level!==0||target.id===source.id)continue;
    const key=[source.id,target.id].sort().join("|");if(relationPairs.has(key))continue;
    relationPairs.add(key);
    const basis=relation.basis==="notion-link"?"notion-link":"page-content";
    edges.push({a:source,b:target,depth:0,cross:true,verified:true,basis,label:relation.label,evidence:relation.evidence,seed:hash(key)});
    verifiedRelationCount++;
    if(basis==="notion-link")explicitRelationCount++;else contentRelationCount++;
    addRelationIndex(source.id,{target:target.id,label:relation.label,basis,evidence:relation.evidence});
    addRelationIndex(target.id,{target:source.id,label:relation.label,basis,evidence:relation.evidence});
   }
  });
  const crossUniverseConnections=relationPairs.size;
  // Local anastomoses follow spatial proximity, not array order. Each hypha can
  // form one restrained side-connection at its depth, creating irregular meshes
  // while avoiding long chords and the visual regularity of a grid.
  let localAnastomoses=0;
  if (sphericalMode) {
   if (options.petriLocalAnastomoses === true) {
    localAnastomoses = addPetriLocalAnastomoses(nodes, edges).count;
   }
  } else {
  const levels=new Map();
  nodes.filter(n=>n.level>0).forEach(n=>{const k=n.rootId+":"+n.level;if(!levels.has(k))levels.set(k,[]);levels.get(k).push(n)});
  levels.forEach(group=>{
   if(group.length<4)return;
   const candidates=[];
   const nearestDistances=[];
   group.forEach((a,i)=>{
    const nearby=group.filter((b,j)=>j!==i)
     .map(b=>({a,b,d:Math.hypot(a.x-b.x,a.y-b.y)}))
     .sort((x,y)=>x.d-y.d).slice(0,3);
    if(nearby.length)nearestDistances.push(nearby[0].d);
    nearby.forEach(pair=>candidates.push(pair));
   });
   nearestDistances.sort((a,b)=>a-b);
   const median=nearestDistances[Math.floor(nearestDistances.length/2)]||60;
   const maxDistance=clamp(median*2.8,48,175);
   candidates.sort((a,b)=>a.d-b.d);
   const degree=new Map(),existing=new Set();
   for(const edge of edges){if(!edge.cross)continue;existing.add([edge.a.id,edge.b.id].sort().join("|"));}
   for(const pair of candidates){
    if(pair.d>maxDistance)break;
    if((degree.get(pair.a.id)||0)>=1||(degree.get(pair.b.id)||0)>=1)continue;
    const key=[pair.a.id,pair.b.id].sort().join("|");
    if(existing.has(key))continue;
    edges.push({a:pair.a,b:pair.b,depth:pair.a.level,cross:true,seed:hash(key)});
    existing.add(key);degree.set(pair.a.id,1);degree.set(pair.b.id,1);localAnastomoses++;
   }
  });

  }
 const interterritory = sphericalMode
  ? (options.petriRingAnastomoses === false ? { count: 0, connected: false } : addPetriRingAnastomoses(nodes, edges, sphericalRootIds))
  : addInterterritoryAnastomoses(nodes, edges, options.interterritoryRootIds);
 return {nodes,edges,byId,relationIndex,stats:{universeCount:roots,nodeCount:nodes.length,edgeCount:edges.length,verifiedRelations:verifiedRelationCount,explicitRelations:explicitRelationCount,contentRelations:contentRelationCount,crossUniverseConnections,localAnastomoses,interterritoryAnastomoses:interterritory.count,interterritoryConnected:interterritory.connected}};
}
