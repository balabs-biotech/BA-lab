import assert from 'node:assert/strict';
import { chromium } from 'playwright';
import { mkdir } from 'node:fs/promises';
await mkdir('artifacts/bal-identity', {recursive:true});
const base=process.env.BAL_SITE_BASE_URL||'http://127.0.0.1:8787';
const browser=await chromium.launch({headless:true});
try{
 for(const viewport of [{name:'desktop',width:1440,height:1000},{name:'mobile',width:390,height:844}]){
  const page=await browser.newPage({viewport:{width:viewport.width,height:viewport.height}});
  const errors=[];page.on('pageerror',e=>errors.push(e.message));
  const response=await page.goto(base+'/ecosystem/',{waitUntil:'networkidle',timeout:45000});
  assert.equal(response?.status(),200,'Public homepage must load');
  const brand=await page.evaluate(async()=>{
   const logo=document.querySelector('.brand-logo');
   const footer=document.querySelector('.foot-brand-logo');
   if(footer){footer.loading='eager';await footer.decode();}
   const root=document.querySelector('#app');
   const style=getComputedStyle(document.body);
   const identity=getComputedStyle(root);
   return {
    title:document.title,
    logoLoaded:!!logo&&logo.complete&&logo.naturalWidth>0,
    logoWidth:logo?.naturalWidth||0,
    footerLoaded:!!footer&&footer.complete&&footer.naturalWidth>0,
    location:document.querySelector('.brand-location')?.textContent,
    bodyBackground:style.backgroundImage,
    rootColor:identity.color,
    navBackground:getComputedStyle(document.querySelector('.site-nav')).backgroundColor
   };
  });
  assert.match(brand.title,/BAL — Biotechnologie Appliquée/);
  assert.ok(brand.logoLoaded,'Header BAL vector logo must render as a real image');
  assert.ok(brand.footerLoaded,'Footer official BAL logo must render as a real image');
  assert.match(brand.location,/Sétif/i);
  assert.ok(brand.bodyBackground.includes('radial-gradient'),'Brand background layers must be applied');
  assert.ok(brand.navBackground!=='rgba(0, 0, 0, 0)','Navigation must have an explicit branded surface');
  assert.deepEqual(errors,[],'No uncaught homepage errors');
  await page.screenshot({path:'artifacts/bal-identity/home-'+viewport.name+'.png',fullPage:true});
  await page.goto(base+'/ecosystem/explorer-2d.html?lang=fr',{waitUntil:'networkidle',timeout:45000});
  const explorerLogo=await page.locator('.brand-logo').evaluate(el=>({loaded:el.complete&&el.naturalWidth>0,width:el.naturalWidth}));
  assert.ok(explorerLogo.loaded,'2D explorer header must load the BAL logo');
  await page.screenshot({path:'artifacts/bal-identity/explorer-'+viewport.name+'.png',fullPage:false});
  await page.close();
 }
 console.log('BAL homepage and explorer browser identity: PASS');
}finally{await browser.close();}
