import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const root = new URL("../apps/web/mycology/", import.meta.url);
const [html, app, session] = await Promise.all([
  readFile(new URL("index.html", root), "utf8"),
  readFile(new URL("app.mjs", root), "utf8"),
  readFile(new URL("session.mjs", root), "utf8"),
]);

test("Mycology browser entry has a restrictive same-origin Content Security Policy", () => {
  assert.match(html, /Content-Security-Policy/);
  assert.match(html, /default-src 'self'/);
  assert.match(html, /script-src 'self'/);
  assert.match(html, /object-src 'none'/);
  assert.match(html, /base-uri 'self'/);
  assert.match(html, /style-src-attr 'none'/);
  assert.match(html, /connect-src 'self' https:\/\/axcouwiodqsauwnsiotn\.supabase\.co/);
});

test("Mycology browser entry loads no third-party scripts or inline executable code", () => {
  assert.match(html, /<script type="module" src="\.\/app\.mjs"><\/script>/);
  assert.doesNotMatch(html, /<script(?! type="module" src="\.\/app\.mjs")/i);
  assert.doesNotMatch(html, /on(?:click|load|error|submit)=/i);
  assert.doesNotMatch(html, /https:\/\/(?:www\.)?(?:google-analytics|googletagmanager|connect\.facebook|hotjar|clarity\.ms)/i);
});

test("Mycology browser session does not persist credentials in browser storage or cookies", () => {
  const source = app + "\n" + session;
  assert.doesNotMatch(source, /(?:window\.)?localStorage\.(?:getItem|setItem|removeItem)|(?:window\.)?sessionStorage\.(?:getItem|setItem|removeItem)|indexedDB\.open|document\.cookie\s*=/i);
  assert.match(session, /credentials:\s*"omit"/);
  assert.match(session, /cache:\s*"no-store"/);
  assert.match(session, /referrerPolicy:\s*"no-referrer"/);
  assert.match(session, /credentials\s+deliberately\s+live\s+only\s+in\s+this\s+closure/i);
  assert.doesNotMatch(session, /refresh_token|refreshToken/);
});

test("credential submission is impossible until the first-party session handler is ready", () => {
  assert.match(html, /<fieldset disabled>/);
  assert.match(app, /form\.querySelector\("fieldset"\)\.disabled = false/);
});

test("Mycology privacy disclosure explains ephemeral sessions and no non-essential trackers", () => {
  assert.match(html, /Pas de traceurs non essentiels/);
  assert.match(html, /aucun cookie non essentiel/i);
  assert.match(html, /effacée à sa fermeture ou à son rechargement/i);
  assert.match(html, /région d’hébergement/i);
});
