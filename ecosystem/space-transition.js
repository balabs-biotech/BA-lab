/* BAL — restrained transition between the ecosystem, Store and documented 2D explorer. */
(()=>{
 const reduce=window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
 if(reduce)return;
 const videoUrl='../brand-assets/Animation%20BAL%20v2/BAL-intro-motion-v2-1080p.mp4';
 const lang=(document.documentElement.lang||'fr').toLowerCase().slice(0,2);
 const copy={fr:{skip:'Passer',label:'Transition BAL'},en:{skip:'Skip',label:'BAL transition'},ar:{skip:'تخطي',label:'انتقال BAL'},pt:{skip:'Saltar',label:'Transição BAL'}};
 let active=false;
 const play=(onFinish)=>{
  if(active)return;
  active=true;
  const layer=document.createElement('div');
  layer.id='balSpaceTransition';layer.className='bal-space-transition';
  layer.setAttribute('role','status');layer.setAttribute('aria-label',(copy[lang]||copy.fr).label);
  const video=document.createElement('video');
  video.className='bal-space-transition__video';video.muted=true;video.playsInline=true;video.autoplay=true;video.preload='auto';video.setAttribute('aria-hidden','true');
  const skip=document.createElement('button');skip.className='bal-space-transition__skip';skip.type='button';skip.textContent=(copy[lang]||copy.fr).skip;
  layer.append(video,skip);document.body.append(layer);
  let finished=false;
  let fallback=0;
  const finish=()=>{
   if(finished)return;finished=true;window.clearTimeout(fallback);
   layer.remove();active=false;if(onFinish)onFinish();
  };
  fallback=window.setTimeout(finish,4400);
  video.addEventListener('ended',finish,{once:true});
  video.addEventListener('error',finish,{once:true});
  skip.addEventListener('click',finish,{once:true});
  video.src=videoUrl;
  const playback=video.play();
  if(playback&&typeof playback.catch==='function')playback.catch(finish);
 };
 document.addEventListener('click',event=>{
  const link=event.target.closest?.('a[data-bal-transition],a[href="#universe"]');
  if(!link||link.dataset.balTransitionBypass||event.defaultPrevented||event.button!==0||event.metaKey||event.ctrlKey||event.shiftKey||event.altKey)return;
  if((link.target&&link.target!=='_self')||link.hasAttribute('download'))return;
  let url;try{url=new URL(link.href,location.href);}catch(_){return;}
  if(url.origin!==location.origin)return;
  event.preventDefault();
  play(()=>{
   const samePage=url.origin===location.origin&&url.pathname===location.pathname;
   if(samePage){link.dataset.balTransitionBypass='1';link.click();delete link.dataset.balTransitionBypass;}
   else location.assign(url.href);
  });
 },true);
 // A Notion documentation link may point directly to the standalone 2D explorer.
 // Play the same intro once per tab on arrival from Notion, without redirecting.
 if(/(?:app\.)?notion\.(?:so|site)/i.test(document.referrer)){
  let alreadyPlayed=false;
  try{alreadyPlayed=sessionStorage.getItem('bal-space-arrival')==='1';if(!alreadyPlayed)sessionStorage.setItem('bal-space-arrival','1');}catch(_){}
  if(!alreadyPlayed)play();
 }
})();
