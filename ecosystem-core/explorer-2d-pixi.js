import { Application, Container, Graphics, Text, TextStyle } from "pixi.js";
import { hierarchyRevealAlpha, edgeBelongsToSelectedUniverse, buildSelectedLineage, edgeConnectsSelectedLineage } from "./explorer-2d-reveal.js";

const clamp=(v,a,b)=>Math.max(a,Math.min(b,v));
const PALETTE={bio:0x79a991,myco:0xb18fc2,soil:0xc19b73,lab:0x80aeb8,products:0xc88773,iot:0x7eaaa3,work:0xaa9cbb,evidence:0xb5b58d};
const hash=s=>{let n=2166136261;for(let i=0;i<s.length;i++)n=Math.imul(n^s.charCodeAt(i),16777619);return n>>>0};

export async function createPixiRenderer(canvas, options = {}){
 const palette = options.palette || PALETTE;
 const lineWidths = options.lineWidths || {
  hub: 1.5, primary: 1.5, verified: 1.2, cross: .55,
  generation: generation => Math.max(.45, generation === 1 ? 1.5 : generation === 2 ? 1.15 : .85)
 };
 const maxOverviewEdgeDepth = Number.isFinite(options.maxOverviewEdgeDepth) ? options.maxOverviewEdgeDepth : Infinity;
 const hierarchyRevealScaleMultipliers = Array.isArray(options.hierarchyRevealScaleMultipliers) ? options.hierarchyRevealScaleMultipliers : null;
 let hierarchyRevealScales = Array.isArray(options.hierarchyRevealScales) ? options.hierarchyRevealScales : null;
 let hierarchyRevealBaselineScale = null;
 const hierarchyRevealFadeSpan = Number.isFinite(options.hierarchyRevealFadeSpan) ? clamp(options.hierarchyRevealFadeSpan, .08, .5) : .24;
 const overviewRevealScale = Number.isFinite(options.overviewRevealScale) ? clamp(options.overviewRevealScale, 1.05, 1.6) : 1.3;
 const maxOverviewCrossEdgeScale = Number.isFinite(options.maxOverviewCrossEdgeScale) ? options.maxOverviewCrossEdgeScale : Infinity;
 const minOverviewEdgeAlpha = Number.isFinite(options.minOverviewEdgeAlpha) ? clamp(options.minOverviewEdgeAlpha, 0, 1) : 0;
 const verifiedEdgeAlpha = Number.isFinite(options.verifiedEdgeAlpha) ? clamp(options.verifiedEdgeAlpha, 0, 1) : .82;
 const overviewLineAlphaScale = Number.isFinite(options.overviewLineAlphaScale) ? clamp(options.overviewLineAlphaScale, 1, 2.5) : 1;
 const anastomosisStrokeAlpha = Number.isFinite(options.anastomosisStrokeAlpha) ? clamp(options.anastomosisStrokeAlpha, 0, 1) : .52;
 const minAnastomosisAlpha = Number.isFinite(options.minAnastomosisAlpha) ? clamp(options.minAnastomosisAlpha, 0, 1) : .22;
 const nodeRadiusScale = Number.isFinite(options.nodeRadiusScale) ? clamp(options.nodeRadiusScale, .5, 1.5) : 1;
 const nodeHaloScale = Number.isFinite(options.nodeHaloScale) ? clamp(options.nodeHaloScale, 0, 3.3) : 3.3;
 const labelScale = Number.isFinite(options.labelScale) ? clamp(options.labelScale, .85, 1.5) : 1;
 const showOverviewLocalAnastomoses = options.showOverviewLocalAnastomoses !== false;
 const showOverviewAnastomoses = options.showOverviewAnastomoses !== false;
 const hideOverviewVisualOnlyEdges = options.hideOverviewVisualOnlyEdges === true;
 const showOverviewSecondaryTendrils = options.showOverviewSecondaryTendrils !== false;
 const showSecondaryTendrils = options.showSecondaryTendrils !== false;
 const straightenOverviewHierarchy = options.straightenOverviewHierarchy === true;
 const routeRootRelationsAlongRing = options.routeRootRelationsAlongRing === true;
 const routeCrossRelationsAlongRing = options.routeCrossRelationsAlongRing === true;
 const theme = {
  background: options.backgroundColor ?? 0x111b1d,
  fieldGlow: options.fieldGlowColor ?? 0x172925,
  stars: options.starColor ?? 0xd1d0c5,
  accent: options.accentColor ?? 0xb96b4d,
  text: options.textColor ?? 0xe4e7dd,
  contentLink: options.contentLinkColor ?? 0x7eaaa3
 };
 const colorRootLabels = options.colorRootLabels === true;
 const highlightHubSubpages = options.highlightHubSubpages === true;
 const centerRootLabelAbove = options.centerRootLabelAbove === true;
 const fullRootLabels = options.fullRootLabels === true;
 const app=new Application();
 await app.init({canvas,backgroundAlpha:0,antialias:true,autoDensity:true,resolution:Math.min(window.devicePixelRatio||1,1.75),powerPreference:"high-performance",preference:"webgl",clearBeforeRender:true,autoStart:false});
 app.stage.eventMode="none";
 canvas.dataset.renderer="pixijs-webgl";
 const field=new Graphics(),filaments=new Graphics(),junctions=new Graphics(),labels=new Container();
 app.stage.addChild(field,filaments,junctions,labels);
 const labelPool=new Map();
 const style=new TextStyle({fontFamily:"Inter, system-ui, sans-serif",fontSize:12,fill:theme.text,fontWeight:"500",stroke:{color:theme.background,width:3},align:"center"});
 let lastWidth=0,lastHeight=0;
 function resize(width,height){lastWidth=width;lastHeight=height;app.renderer.resize(width,height);}
 const alphaFor=level=>{const thresholds=[0,.10,.16,.24,.4,.7,1.1],t=thresholds[Math.min(level,thresholds.length-1)];return level===0?1:clamp((cameraScale-t*.72)/(t*.42),0,1);};
 let cameraScale=1;
 function render({nodes,edges,selected,hovered=null,scale,overviewScale=scale,offset,width,height,reduced,lang="fr",time=performance.now()}){
  cameraScale=scale;
  if(hierarchyRevealScaleMultipliers&&!hierarchyRevealScales&&nodes.length>=9){
   if(hierarchyRevealBaselineScale===null&&Array.isArray(nodes)&&nodes.length>=9&&!selected)hierarchyRevealBaselineScale=overviewScale;
   hierarchyRevealScales=hierarchyRevealScaleMultipliers.map((multiplier,index)=>index===0?0:hierarchyRevealBaselineScale*multiplier);
  }
  canvas.dataset.hierarchyRevealScales=hierarchyRevealScales?JSON.stringify(hierarchyRevealScales):"[]";
  canvas.dataset.hierarchyRevealBaselineScale=String(hierarchyRevealBaselineScale??"");
  field.clear().rect(0,0,width,height).fill({color:theme.background});
  field.circle(width*.5,height*.48,Math.max(width,height)*.78).fill({color:theme.fieldGlow,alpha:.35});
  for(let i=0;i<110;i++){const x=(i*137.51)%width,y=(i*83.71)%height;field.circle(x,y,i%9===0?1.1:.6).fill({color:i%7===0?theme.accent:theme.stars,alpha:i%5===0?.16:.055});}
  filaments.clear();junctions.clear();
  const point=n=>({x:n.x,y:n.y});
  const byId=new Map(nodes.map(n=>[n.id,n]));
  const lineage=buildSelectedLineage(selected,byId);
  const branchParents=new Set(edges.filter(e=>!e.cross).map(e=>e.a.id));
  const terminalIds=new Set(nodes.filter(n=>n.level>0&&!branchParents.has(n.id)).map(n=>n.id));
  const bezierPoint=(a,c,b,t)=>{const u=1-t;return{x:u*u*a.x+2*u*t*c.x+t*t*b.x,y:u*u*a.y+2*u*t*c.y+t*t*b.y};};
  const visibleEdgeDepths=new Set();
  for(const e of edges){
   const depth=Math.max(e.a.level,e.b.level);
   if(hierarchyRevealScales){
    if(scale<overviewRevealScale&&!showOverviewLocalAnastomoses&&e.localAnastomosis)continue;
    if(scale<overviewRevealScale&&!showOverviewAnastomoses&&e.anastomosis)continue;
    if(e.cross&&!e.hubLink&&!edgeBelongsToSelectedUniverse(e,selected?.level===0?selected:null))continue;
    if(scale<overviewRevealScale&&hideOverviewVisualOnlyEdges&&e.visualOnly)continue;
   }else{
    if(scale<overviewRevealScale&&hideOverviewVisualOnlyEdges&&e.visualOnly)continue;
    if(scale<overviewRevealScale&&!showOverviewLocalAnastomoses&&e.localAnastomosis)continue;
    if(scale<overviewRevealScale&&!showOverviewAnastomoses&&e.anastomosis)continue;
    if(e.cross&&!e.hubLink&&!e.localAnastomosis&&!e.anastomosis&&scale<maxOverviewCrossEdgeScale&&selected?.id!==e.a.id&&selected?.id!==e.b.id)continue;
   }
   const revealDepth=e.hubLink?0:(e.generation??depth),stagedAlpha=hierarchyRevealScales&&!e.hubLink?hierarchyRevealAlpha(scale,revealDepth,hierarchyRevealScales,hierarchyRevealFadeSpan):null,alpha=edgeConnectsSelectedLineage(e,lineage)?1:stagedAlpha===null?(e.anastomosis?Math.max(alphaFor(depth),minAnastomosisAlpha):Math.max(alphaFor(depth),minOverviewEdgeAlpha)):stagedAlpha;if(alpha<.015)continue;
   if(scale<overviewRevealScale&&depth>maxOverviewEdgeDepth&&!e.anastomosis&&!edgeConnectsSelectedLineage(e,lineage))continue;
   visibleEdgeDepths.add(depth);
   const a=point(e.a),b=point(e.b),dx=b.x-a.x,dy=b.y-a.y,len=Math.hypot(dx,dy)||1;
   const seed=(e.seed??hash(e.a.id+e.b.id))>>>0,side=(seed&1)?1:-1;
   const bend=Math.min(58,len*.19)*side*(.62+((seed>>>5)&63)/100);
   const drift=(((seed>>>12)&255)/255-.5)*Math.min(24,len*.09);
   const rootRelation=routeRootRelationsAlongRing&&e.verified&&e.a.level===0&&e.b.level===0;
   const crossRelation=routeCrossRelationsAlongRing&&e.verified&&e.cross&&e.a.rootId!==e.b.rootId;
   let cx,cy;
   if(rootRelation||crossRelation){
    const angleA=Math.atan2(a.y,a.x),angleB=Math.atan2(b.y,b.x);
    let delta=angleB-angleA;
    while(delta>Math.PI)delta-=Math.PI*2;
    while(delta< -Math.PI)delta+=Math.PI*2;
    const midAngle=angleA+delta/2,ringRadius=Math.max(Math.hypot(a.x,a.y),Math.hypot(b.x,b.y))*(crossRelation?1.16:1.10)+ (crossRelation?36:0);
    cx=Math.cos(midAngle)*ringRadius;cy=Math.sin(midAngle)*ringRadius;
   }else if(straightenOverviewHierarchy&&scale<overviewRevealScale&&!e.anastomosis){
    cx=(a.x+b.x)/2;cy=(a.y+b.y)/2;
   }else{
    cx=(a.x+b.x)/2-dy/len*bend+dx/len*drift;
    cy=(a.y+b.y)/2+dx/len*bend+dy/len*drift;
   }
   const handle=Math.min(110,Math.max(34,len*.32));
   const c1=e.anastomosis?{x:a.x+(e.tangentA?.x||0)*handle,y:a.y+(e.tangentA?.y||0)*handle}:{x:cx,y:cy};
   const c2=e.anastomosis?{x:b.x-(e.tangentB?.x||0)*handle,y:b.y-(e.tangentB?.y||0)*handle}:{x:cx,y:cy};
   const drawCurve=(graphics,style)=>{
    const path=graphics.moveTo(a.x,a.y);
    if(e.anastomosis)path.bezierCurveTo(c1.x,c1.y,c2.x,c2.y,b.x,b.y).stroke(style);
    else path.quadraticCurveTo(cx,cy,b.x,b.y).stroke(style);
   };
   const generation=e.generation??e.depth??Math.max(e.a.level,e.b.level),color=palette[e.a.colorKey||e.a.rootId]||0x91a99b,hot=!!hovered&&(e.a.id===hovered.id||e.b.id===hovered.id),widthBase=(e.localAnastomosis?lineWidths.generation(generation):e.anastomosis?.78:e.hubLink?lineWidths.hub:e.primaryHypha?lineWidths.primary:e.verified?lineWidths.verified:e.cross?lineWidths.cross:lineWidths.generation(generation))*(hot?1.55:1)*(scale<overviewRevealScale?Math.max(1,1.15/scale):1);
   const terminalTip=!e.cross&&terminalIds.has(e.b.id);
   const strokeColor=hot?theme.text:e.hubLink?(palette[e.a.colorKey||e.a.rootId]||theme.accent):e.verified?(e.basis==="notion-link"?theme.accent:theme.contentLink):e.anastomosis?color:e.localAnastomosis?color:e.cross?0xb96b4d:color;
   const baseStrokeAlpha=hot?Math.max(.88,alpha):e.hubLink?Math.max(.82,alpha):e.anastomosis?alpha*anastomosisStrokeAlpha:e.localAnastomosis?alpha*(depth>=3?.42:depth===2?.62:.78):alpha*(e.verified?verifiedEdgeAlpha:e.cross?.52:depth>=3?.62:depth===2?.78:.92);const strokeAlpha=scale<overviewRevealScale?Math.min(1,baseStrokeAlpha*overviewLineAlphaScale):baseStrokeAlpha;
   if(hot)drawCurve(filaments,{color:theme.accent,alpha:.16,width:widthBase*4.2,cap:"round"});
   if(e.anastomosis)drawCurve(filaments,{color,alpha:alpha*.10,width:widthBase*2.5,cap:"round"});
   if(terminalTip){
    // Taper the final hypha progressively; no terminal bead is drawn.
    const cuts=[0,.48,.72,.88,1],widths=[widthBase,widthBase*.82,widthBase*.58,widthBase*.30,.06];
    for(let s=0;s<cuts.length-1;s++){
     const p0=bezierPoint(a,{x:cx,y:cy},b,cuts[s]),p1=bezierPoint(a,{x:cx,y:cy},b,cuts[s+1]);
     const midT=(cuts[s]+cuts[s+1])*.5,mid=bezierPoint(a,{x:cx,y:cy},b,midT);
     filaments.moveTo(p0.x,p0.y).quadraticCurveTo(mid.x,mid.y,p1.x,p1.y).stroke({color:strokeColor,alpha:strokeAlpha*(s===3?.72:1),width:widths[s],cap:"round"});
    }
   }else{
    if(!e.cross&&depth<=2&&len>34)drawCurve(filaments,{color,alpha:alpha*.12,width:widthBase*3.1,cap:"round"});
    drawCurve(filaments,{color:strokeColor,alpha:strokeAlpha,width:widthBase,cap:"round"});
   }
   if(e.verified)junctions.circle(cx,cy,Math.max(1.25,1.8/Math.sqrt(scale))).fill({color:e.basis==="notion-link"?theme.accent:theme.contentLink,alpha:.9});
   if(showSecondaryTendrils&&!e.cross&&len>24&&depth<5){
    const count=depth===1?4:depth===2?3:2,nx=-dy/len,ny=dx/len;
    for(let i=0;i<count;i++){const u=(i+1)/(count+1),x=(1-u)*(1-u)*a.x+2*(1-u)*u*cx+u*u*b.x,y=(1-u)*(1-u)*a.y+2*(1-u)*u*cy+u*u*b.y,side=((e.seed+i)%2?1:-1),reach=Math.min(28,Math.max(7,len*(.13-depth*.012))),ex=x+dx/len*reach*.35+nx*side*reach,ey=y+dy/len*reach*.35+ny*side*reach,mx=(x+ex)/2+nx*side*reach*.2,my=(y+ey)/2+ny*side*reach*.2;filaments.moveTo(x,y).quadraticCurveTo(mx,my,ex,ey).stroke({color,alpha:alpha*.43,width:Math.max(.38,.78-depth*.08),cap:"round"});}
   }
   if(!reduced&&!e.cross&&alpha>.2){const particleCount=depth<=2&&len>150?3:depth<=2&&len>72?2:1;for(let particle=0;particle<particleCount;particle++){const phase=time*.00012+(seed%100)*.013+particle/particleCount,q=(phase*(depth===1?.7:.48))%1,u=1-q,x=u*u*a.x+2*u*q*cx+q*q*b.x,y=u*u*a.y+2*u*q*cy+q*q*b.y;filaments.circle(x,y,Math.max(.8,1.2*scale**.15)).fill({color:0xdce5d9,alpha:particleCount===1?.82:.68});}}
  }
  for(const n of nodes){
   const stagedNodeAlpha=hierarchyRevealScales?hierarchyRevealAlpha(scale,n.level,hierarchyRevealScales,hierarchyRevealFadeSpan):null,alpha=lineage.has(n.id)?1:stagedNodeAlpha===null?alphaFor(n.level):stagedNodeAlpha;if(alpha<.015)continue;
   const r=Math.max(1.1,n.r*nodeRadiusScale),color=PALETTE[n.colorKey||n.rootId]||0xd1d0c5,seed=hash(n.id),lobes=n.level===0?11:n.level===1?7:5;
   if(n.level<=1&&nodeHaloScale>0)junctions.circle(n.x,n.y,r*nodeHaloScale).fill({color,alpha:alpha*.07});
   const polygon=[];for(let k=0;k<lobes;k++){const a=k/lobes*Math.PI*2,v=.78+(((seed>>>((k%4)*5))&31)/31)*.42;polygon.push(n.x+Math.cos(a)*r*v,n.y+Math.sin(a)*r*v);}
   junctions.poly(polygon).fill({color:theme.background,alpha}).stroke({color,alpha:alpha*(n.level===0?.88:n.level===1?.68:.42),width:n.level===0?1.6:.9});
   if(hovered?.id===n.id){junctions.circle(n.x,n.y,r+10/scale).fill({color,alpha:.18});junctions.circle(n.x,n.y,r+7/scale).stroke({color:theme.text,alpha:.96,width:1.35/scale});}
   if(selected?.id===n.id)junctions.circle(n.x,n.y,r+7/scale+5/scale).stroke({color:theme.text,alpha:.9,width:1/scale});
  }
  // One camera transform controls all biological geometry; labels remain screen-readable.
  filaments.position.set(width/2+offset.x,height/2+offset.y);filaments.scale.set(scale);
  junctions.position.copyFrom(filaments.position);junctions.scale.set(scale);
  const live=new Set();
  const shortRoots={
   fr:{bio:"BIOTECH",myco:"MYCO", "mycology-center":"MYCOLOGIE",soil:"TECHNOSOIL",lab:"LABO",products:"PRODUITS",iot:"IOT",work:"R&D",evidence:"PREUVES",microbiology:"MICROBIO",plants:"PLANTES",ecology:"ÉCO",bioprocesses:"PROCÉDÉS",biomaterials:"MATIÈRES",instrumentation:"INGÉ",digital:"NUMÉRIQUE",physical:"PHYSIQUE"},
   en:{bio:"BIOTECH",myco:"MYCOLOGY", "mycology-center":"MYCOLOGY",soil:"TECHNOSOIL",lab:"LAB",products:"PRODUCTS",iot:"IOT",work:"PROJECTS",evidence:"EVIDENCE",microbiology:"MICROBIO",plants:"PLANTS",ecology:"ECOLOGY",bioprocesses:"BIOPROCESS",biomaterials:"BIOMATERIALS",instrumentation:"ENGINEERING",digital:"DIGITAL",physical:"PHYSICS"},
   ar:{bio:"حيوية",myco:"فطريات", "mycology-center":"الفطريات",soil:"تربة",lab:"مختبر",products:"منتجات",iot:"إنترنت",work:"مشاريع",evidence:"الأدلة",microbiology:"أحياء دقيقة",plants:"نباتات",ecology:"بيئة",bioprocesses:"عمليات حيوية",biomaterials:"مواد حيوية",instrumentation:"هندسة",digital:"رقمي",physical:"فيزياء"},
   pt:{bio:"BIOTECH",myco:"MICO", "mycology-center":"MICOLOGIA",soil:"TECHNOSOIL",lab:"LAB",products:"PRODUTOS",iot:"IOT",work:"PROJETOS",evidence:"EVIDÊNCIAS",microbiology:"MICROBIO",plants:"PLANTAS",ecology:"ECOLOGIA",bioprocesses:"BIOPROCESSOS",biomaterials:"BIOMATERIAIS",instrumentation:"ENGENHARIA",digital:"DIGITAL",physical:"FÍSICA"}
  };
  const fullRoots={
   fr:{"mycology-center":"MYCOLOGIE",microbiology:"MICROBIOLOGIE",plants:"PLANTES",ecology:"ÉCOLOGIE",bioprocesses:"PROCÉDÉS",biomaterials:"BIOMATÉRIAUX",instrumentation:"INSTRUMENTATION",digital:"NUMÉRIQUE",physical:"PHYSIQUE"},
   en:{"mycology-center":"MYCOLOGY",microbiology:"MICROBIOLOGY",plants:"PLANTS",ecology:"ECOLOGY",bioprocesses:"BIOPROCESSES",biomaterials:"BIOMATERIALS",instrumentation:"INSTRUMENTATION",digital:"DIGITAL",physical:"PHYSICS"},
   ar:{"mycology-center":"علم الفطريات",microbiology:"علم الأحياء الدقيقة",plants:"علوم النبات",ecology:"علم البيئة",bioprocesses:"المعالجة الحيوية",biomaterials:"المواد الحيوية",instrumentation:"الأجهزة والهندسة",digital:"العلوم الرقمية",physical:"العلوم الفيزيائية"},
   pt:{"mycology-center":"MICOLOGIA",microbiology:"MICROBIOLOGIA",plants:"PLANTAS",ecology:"ECOLOGIA",bioprocesses:"BIOPROCESSOS",biomaterials:"BIOMATERIAIS",instrumentation:"INSTRUMENTAÇÃO",digital:"DIGITAL",physical:"FÍSICA"}
  };
  const candidates=[];

  for(const n of nodes){
   const stagedNodeAlpha=hierarchyRevealScales?hierarchyRevealAlpha(scale,n.level,hierarchyRevealScales,hierarchyRevealFadeSpan):null,baseNodeAlpha=stagedNodeAlpha===null?alphaFor(n.level):stagedNodeAlpha,alpha=lineage.has(n.id)?Math.max(.92,baseNodeAlpha):baseNodeAlpha;if(alpha<.015)continue;
   const sx=width/2+offset.x+n.x*scale,sy=height/2+offset.y+n.y*scale;
   if(sx < -80 || sx > width+80 || sy < 45 || sy > height+45)continue;
   const threshold=hierarchyRevealScales?hierarchyRevealScales[Math.min(n.level,hierarchyRevealScales.length-1)]:(n.level===0?0:n.level===1?.6:n.level===2?overviewRevealScale:n.level===3?2.55:4.3);
   const isHubSubpage=highlightHubSubpages&&n.rootId==="mycology-center"&&n.level===1;
   const show=n.level===0||(isHubSubpage&&scale>=.68)||(alpha>.5&&scale>threshold)||lineage.has(n.id);
   if(show)candidates.push({n,alpha,priority:selected?.id===n.id?0:lineage.has(n.id)?1:n.level===0?2:isHubSubpage?2.5:3,distance:selected?Math.hypot(n.x-selected.x,n.y-selected.y):Math.hypot(n.x,n.y)});
  }
  candidates.sort((a,b)=>a.priority-b.priority||a.distance-b.distance);
  const rootCount=candidates.filter(c=>c.n.level===0).length;
  const labelBudget=rootCount+Math.min(34,Math.max(8,Math.round(10+scale*5)));
  const occupied=[];const hitBoxes={};let drawn=0;
  for(const {n,alpha} of candidates){
   if(n.level!==0&&drawn>=labelBudget)continue;
   const sx=width/2+offset.x+n.x*scale,sy=height/2+offset.y+n.y*scale;
   let label=labelPool.get(n.id);if(!label){label=new Text({text:n.title,style:style.clone()});labelPool.set(n.id,label);labels.addChild(label);}
   const coreRoot=n.level===0&&(n.shell===0||n.id==="mycology-center");
   const isHubSubpage=n.rootId==="mycology-center"&&n.level===1;
   const rootLabelMap=shortRoots[lang]||shortRoots.fr;
   const rootLabelKey=coreRoot?"mycology-center":rootLabelMap[n.colorKey]?n.colorKey:n.rootId;
   const title=(n.level===0&&scale<1.2)||isHubSubpage
    ?(n.level===0&&fullRootLabels&&width>=1100?(fullRoots[lang]?.[rootLabelKey]||rootLabelMap[rootLabelKey]||n.title):n.shortLabel||n.data?.shortLabel||rootLabelMap[rootLabelKey]||n.title)
    :n.title;
   const fontSize=n.level===0?clamp(10.2+Math.log2(Math.max(.5,scale))*.9,9,12):isHubSubpage?clamp(8.8+Math.log2(Math.max(.7,scale))*.55,8,10.5):clamp(7.5+Math.log2(Math.max(.7,scale))*.65,7,9.5);
   label.text=title;label.style.fontSize=fontSize*labelScale;label.style.fontWeight=n.level===0||isHubSubpage?"650":"500";
   label.style.fill=colorRootLabels&&(n.level===0||isHubSubpage)?(palette[n.colorKey]??theme.accent):theme.text;
   const angle=coreRoot?-Math.PI/2:Number.isFinite(n.angle)?n.angle:Math.atan2(n.y,n.x),dx=Math.cos(angle),dy=Math.sin(angle);
   const isSelected=selected?.id===n.id;
   const anchorX=isSelected ? 0.5 : coreRoot ? 0.5 : dx>.32 ? 0 : dx<-.32 ? 1 : 0.5;
   const anchorY=isSelected ? 0.5 : coreRoot ? 1 : dy>.48 ? 0 : dy<-.48 ? 1 : 0.5;
   const radius=n.level===0?Math.max(15,n.r*scale+10):isHubSubpage?Math.max(20,n.r*scale+18):Math.max(7,n.r*scale+5);
   const xMin=anchorX===1?label.width+5:anchorX===.5?label.width/2+5:5;
   const xMax=anchorX===0?width-label.width-5:anchorX===.5?width-label.width/2-5:width-5;
   const yMin=anchorY===1?label.height+64:anchorY===.5?label.height/2+64:64;
   const yMax=anchorY===0?height-18-label.height:anchorY===.5?height-18-label.height/2:height-18;
   const x=isSelected?sx:clamp(sx+dx*radius,Math.min(xMin,width/2),Math.max(xMax,width/2));
   const y=isSelected?sy:clamp(sy+dy*radius,Math.min(yMin,height/2),Math.max(yMax,height/2));
   label.anchor.set(anchorX,anchorY);label.position.set(x,y);label.alpha=alpha;label.visible=true;
   const box={left:x-(anchorX===1?label.width:anchorX===.5?label.width/2:0),right:x+(anchorX===0?label.width:anchorX===.5?label.width/2:0),top:y-(anchorY===1?label.height:anchorY===.5?label.height/2:0),bottom:y+(anchorY===0?label.height:anchorY===.5?label.height/2:0)};
   const collides=occupied.some(o=>box.left<o.right+7&&box.right>o.left-7&&box.top<o.bottom+5&&box.bottom>o.top-5);
   if(collides&&selected?.id!==n.id&&n.level!==0){label.visible=false;continue;}
   occupied.push(box);hitBoxes[n.id]=box;live.add(n.id);drawn++;
  }
  for(const [id,label] of labelPool){if(!live.has(id))label.visible=false;}
  canvas.dataset.visibleNodeIds=JSON.stringify([...live]);
  canvas.dataset.visibleNodeLabels=JSON.stringify(Object.fromEntries([...live].map(id=>[id,labelPool.get(id)?.text||""])));
  canvas.dataset.visibleNodeHitBoxes=JSON.stringify(hitBoxes);
  canvas.dataset.labelCandidateCount=String(candidates.length);
  canvas.dataset.labelLiveCount=String(live.size);
  canvas.dataset.rootCandidateCount=String(rootCount);
  canvas.dataset.viewportWidth=String(width);
  canvas.dataset.viewportHeight=String(height);
  canvas.dataset.visibleEdgeDepths=JSON.stringify([...visibleEdgeDepths].sort((a,b)=>a-b));
  app.render();
 }
 return{render,resize,destroy:()=>app.destroy({removeView:false,children:true})};
}
