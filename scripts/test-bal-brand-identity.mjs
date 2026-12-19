import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const html=readFileSync(new URL('../ecosystem/index.html',import.meta.url),'utf8');
const css=readFileSync(new URL('../ecosystem/bal-brand-identity.css',import.meta.url),'utf8');
const logo=readFileSync(new URL('../ecosystem/assets/bal-biotechnologie-appliquee.svg',import.meta.url),'utf8');

assert.match(html,/<title>BAL — Biotechnologie Appliquée · Sétif, Algérie<\/title>/);
assert.match(html,/BAL — Biotechnologie Appliquée · Sétif, Algérie/);
assert.match(html,/class="brand-logo"/);
assert.match(html,/alt="BAL — Biotechnologie Appliquée"/);
assert.match(html,/id="brandSubtitle"/);
assert.match(html,/class="foot-brand-logo"/);
assert.match(html,/Sétif, Algérie/);
assert.match(html,/bal-brand-identity\.css/);
assert.match(logo,/data:image\/webp;base64,/);
assert.match(css,/--bal-navy/);
assert.match(css,/--bal-gold/);
assert.match(css,/\.brand-logo/);
assert.match(css,/@media\s*\(max-width:\s*760px\)/);
console.log('BAL brand identity contract: OK');
