const loadThree = async () => {
  const urls = [
    "https://cdn.jsdelivr.net/npm/three@0.169.0/build/three.module.js",
    "https://unpkg.com/three@0.169.0/build/three.module.js",
    "https://esm.sh/three@0.169.0"
  ];
  let error;
  for (const url of urls) { try { return await import(url); } catch (e) { error = e; } }
  throw error || new Error("Three.js unavailable");
};
const T = await loadThree();
const renderer = new T.WebGLRenderer({ alpha:true, antialias:true, powerPreference:"low-power" });
renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 1.5));
renderer.setClearColor(0x000000, 0);
renderer.outputColorSpace = T.SRGBColorSpace;
renderer.toneMapping = T.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.05;
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = T.PCFSoftShadowMap;
renderer.domElement.className = "specimen-webgl";
renderer.domElement.setAttribute("aria-hidden", "true");
const scene = new T.Scene();
const camera = new T.PerspectiveCamera(34, 1, .1, 30);
camera.position.set(0, 3.4, 8.8);
camera.lookAt(0, .9, 0);
scene.add(new T.HemisphereLight(0xeaf2f3, 0x28313b, 2));
const key = new T.DirectionalLight(0xffefd5, 3);
key.position.set(-4, 7, 5); key.castShadow = true; key.shadow.mapSize.set(512,512); scene.add(key);
const fill = new T.DirectionalLight(0x9cc8df, 1.6); fill.position.set(4,3,-4); scene.add(fill);
const warm = new T.PointLight(0xc58a3e, 24, 12); warm.position.set(1,3,3); scene.add(warm);
const glass = new T.MeshPhysicalMaterial({color:0xd8e8ed,roughness:.12,metalness:.03,transmission:.5,thickness:.35,ior:1.46,transparent:true,opacity:.65,clearcoat:1});
const rimGlass = new T.MeshPhysicalMaterial({color:0xe8f1ef,roughness:.16,metalness:.06,transmission:.25,thickness:.2,transparent:true,opacity:.85,clearcoat:1});
const floorShadow = new T.Mesh(new T.CircleGeometry(1.6,64),new T.MeshBasicMaterial({color:0x02070c,transparent:true,opacity:.26,depthWrite:false}));
floorShadow.rotation.x=-Math.PI/2; floorShadow.position.y=.015; scene.add(floorShadow);
let current = null, family = "", card = null, raf = 0, previous = 0, observer;
function mesh(geo,mat,parent,cast=true){const m=new T.Mesh(geo,mat);m.castShadow=cast;m.receiveShadow=true;parent.add(m);return m;}
function dish(parent,y,color=0xe8d6a8,hyphae=false,seed=73){
 const g=new T.Group();g.position.y=y;parent.add(g);
 mesh(new T.CylinderGeometry(1.35,1.35,.07,80),new T.MeshPhysicalMaterial({color,roughness:.3,clearcoat:.55}),g);
 const base=mesh(new T.CylinderGeometry(1.48,1.48,.12,96),glass,g);base.position.y=-.025;
 const lid=mesh(new T.CylinderGeometry(1.51,1.51,.06,96),rimGlass,g);lid.position.y=.08;
 const ring=mesh(new T.TorusGeometry(1.49,.035,12,96),rimGlass,g,false);ring.rotation.x=Math.PI/2;ring.position.y=.12;
 if(hyphae) mycelium(g,seed);
 return g;
}
function randomFrom(seed){let x=seed>>>0;return()=>{x=(x*1664525+1013904223)>>>0;return x/4294967296;};}
function mycelium(parent,seed=73){
 const rand=randomFrom(seed), colony=new T.Group();colony.position.y=.052;parent.add(colony);
 const branch=(start,angle,length,depth,radius)=>{
  const pts=[start.clone()];let p=start.clone(),a=angle;
  for(let i=0;i<6;i++){a+=(rand()-.5)*.34;p=p.clone().add(new T.Vector3(Math.cos(a)*length/6,0,Math.sin(a)*length/6));pts.push(p);}
  const curve=new T.CatmullRomCurve3(pts);
  mesh(new T.TubeGeometry(curve,24,radius,5,false),new T.MeshStandardMaterial({color:depth>1?0xe9e3d1:0xb9c4ae,roughness:.78}),colony,false);
  if(depth){const end=pts[pts.length-1];branch(end,a+(rand()-.5)*.8,length*.58,depth-1,radius*.64);if(rand()>.25)branch(end,a-.55-rand()*.4,length*.5,depth-1,radius*.58);}
 };
 const origin=new T.Vector3((rand()-.5)*.2,.01,(rand()-.5)*.2);
 for(let i=0;i<9;i++)branch(origin,i*Math.PI*2/9+rand()*.2,.56+rand()*.2,3,.012+rand()*.006);
 for(let i=0;i<16;i++){const a=rand()*Math.PI*2,r=.12+rand()*.8;const n=mesh(new T.SphereGeometry(.025+rand()*.02,8,6),new T.MeshStandardMaterial({color:0xe8e1ce}),colony,false);n.position.set(Math.cos(a)*r,.012,Math.sin(a)*r);}
}
function organism(seed){const g=new T.Group();dish(g,.25,0xe5dfc8,true,seed);g.rotation.x=-.08;g.rotation.y=(seed%9)*.12;scene.add(g);floorShadow.scale.set(1.2,1,.76);return g;}
function agar(){const g=new T.Group();dish(g,.16,0xe8d6a8);dish(g,.41,0xe4d0a0);dish(g,.66,0xe9dcb8);g.rotation.x=-.1;g.rotation.z=-.12;scene.add(g);floorShadow.scale.set(1.28,1,.82);return g;}
function bottle(seed){
 const g=new T.Group();
 const profile=[[.43,.12],[.48,.16],[.5,.32],[.5,1.42],[.48,1.56],[.39,1.68],[.24,1.78],[.205,1.88],[.205,2.15],[.22,2.18]].map(v=>new T.Vector2(...v));
 const bottleGlass=new T.MeshPhysicalMaterial({color:0xd8edf0,roughness:.1,transmission:.64,thickness:.28,ior:1.47,transparent:true,opacity:.7,clearcoat:1});
 const body=mesh(new T.LatheGeometry(profile,96),bottleGlass,g);body.position.y=.06;
 const liquidProfile=[[0,.17],[.43,.17],[.47,.22],[.47,.95],[.44,.99],[0,.99]].map(v=>new T.Vector2(...v));
 mesh(new T.LatheGeometry(liquidProfile,96),new T.MeshPhysicalMaterial({color:0x4c9e9a,roughness:.16,transmission:.12,thickness:.5,clearcoat:.8}),g,false).position.y=.06;
 const meniscus=mesh(new T.TorusGeometry(.455,.012,10,72),new T.MeshPhysicalMaterial({color:0xb9e4d8,roughness:.12,clearcoat:1}),g,false);meniscus.position.y=1.05;
 mesh(new T.CylinderGeometry(.215,.205,.25,64),bottleGlass,g).position.y=2.18;
 const capMat=new T.MeshStandardMaterial({color:0x92744b,metalness:.55,roughness:.3});
 mesh(new T.CylinderGeometry(.255,.255,.24,64),capMat,g).position.y=2.43;
 for(let i=0;i<5;i++){const t=mesh(new T.TorusGeometry(.255,.012,8,64),capMat,g,false);t.rotation.x=Math.PI/2;t.position.y=2.34+i*.035;}
 const labelMat=new T.MeshStandardMaterial({color:0xe9e0c9,roughness:.8,side:T.DoubleSide});
 const label=mesh(new T.CylinderGeometry(.505,.505,.43,96,1,true,-.74,1.48),labelMat,g,false);label.position.y=.83;
 const rand=randomFrom(seed);
 for(let i=0;i<7;i++){const b=mesh(new T.SphereGeometry(.018+rand()*.02,12,8),new T.MeshPhysicalMaterial({color:0xc8ece8,roughness:.08,transmission:.7,transparent:true,opacity:.75}),g,false);const a=rand()*Math.PI*2;b.position.set(Math.cos(a)*(.16+rand()*.2),.34+rand()*.52,Math.sin(a)*(.16+rand()*.2));}
 g.scale.setScalar(.92);g.rotation.y=-.22;g.position.y=-.06;scene.add(g);floorShadow.scale.set(.7,1,.55);return g;
}
function clearModel(){if(current){scene.remove(current);current.traverse(o=>{o.geometry?.dispose?.();if(Array.isArray(o.material))o.material.forEach(m=>{if(m!==glass&&m!==rimGlass)m.dispose();});else if(o.material&&o.material!==glass&&o.material!==rimGlass)o.material.dispose();});current=null;}}
function resize(){if(!card)return;const view=card.querySelector(".specimen-view");if(!view)return;const r=view.getBoundingClientRect();if(r.width<2||r.height<2)return;renderer.setSize(Math.round(r.width),Math.round(r.height),false);camera.aspect=r.width/r.height;camera.updateProjectionMatrix();}
function draw(t=0){raf=0;if(!card||document.hidden)return;const dt=Math.min(.05,(t-previous)/1000||0);previous=t;if(current)current.rotation.y+=dt*.04;renderer.render(scene,camera);raf=requestAnimationFrame(draw);}
function stop(){if(raf)cancelAnimationFrame(raf);raf=0;}
function show(next){
 if(!next?.isConnected)return;const view=next.querySelector(".specimen-view");if(!view)return;
 const nextFamily=next.dataset.galleryFamily;if(card===next&&family===nextFamily)return;
 if(card&&card!==next)card.querySelector(".specimen-view")?.classList.remove("has-webgl");
 card=next;family=nextFamily;view.classList.add("has-webgl");view.append(renderer.domElement);
 clearModel();const seed=[...(next.querySelector(".product-code")?.textContent||"BAL")].reduce((n,c)=>n+c.charCodeAt(0),0);
 current=family==="organism"?organism(seed):family==="agar"?agar():bottle(seed);
 resize();renderer.domElement.dataset.family=family;stop();raf=requestAnimationFrame(draw);
}
function mount(track){
 const update=()=>{const cards=[...track.querySelectorAll(".product-card")];if(!cards.length)return;const center=track.getBoundingClientRect().left+track.clientWidth/2;let best=null,dist=Infinity;for(const c of cards){const r=c.getBoundingClientRect(),d=Math.abs(r.left+r.width/2-center);if(d<dist){dist=d;best=c;}}if(best)show(best);};
 let scheduled=false;track.addEventListener("scroll",()=>{if(scheduled)return;scheduled=true;requestAnimationFrame(()=>{scheduled=false;update();});},{passive:true});
 observer=new ResizeObserver(resize);observer.observe(track);window.addEventListener("resize",update,{passive:true});
 document.addEventListener("visibilitychange",()=>{if(document.hidden)stop();else if(card)raf=requestAnimationFrame(draw);});
 update();return{show,update};
}
export{mount};
