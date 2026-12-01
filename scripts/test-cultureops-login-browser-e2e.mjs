import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createClient } from "@supabase/supabase-js";
import { chromium } from "playwright";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const apiUrl = process.env.SUPABASE_API_URL;
const anonKey = process.env.SUPABASE_ANON_KEY;
const serviceRoleKey = process.env["SUPABASE_" + "SERVICE_ROLE_KEY"];
assert.ok(apiUrl && anonKey && serviceRoleKey, "Local Supabase credentials are required.");
assert.match(apiUrl, /^http:\/\/(127\.0\.0\.1|localhost):54321$/, "Refusing to use hosted Supabase.");

const admin = createClient(apiUrl, serviceRoleKey, { auth: { autoRefreshToken: false, persistSession: false } });
const email = `cultureops-ui-e2e-${crypto.randomUUID()}@example.invalid`;
const password = `CultureOps-${crypto.randomUUID()}-Aa9!`;
const organization = { id: crypto.randomUUID(), code: "CULTUREOPS-UI-E2E", name: "Disposable CultureOps browser E2E" };
let userId, server, browser;

const mime = { ".html":"text/html; charset=utf-8", ".js":"application/javascript; charset=utf-8", ".css":"text/css; charset=utf-8", ".json":"application/json; charset=utf-8", ".svg":"image/svg+xml", ".png":"image/png", ".jpg":"image/jpeg", ".jpeg":"image/jpeg", ".webp":"image/webp" };

async function startStaticServer() {
  server = http.createServer((request, response) => {
    let pathname;
    try { pathname = decodeURIComponent(new URL(request.url, "http://localhost").pathname); }
    catch { response.writeHead(400).end("Bad request"); return; }
    const target = path.resolve(root, pathname.replace(/^\/+/, "") || "index.html");
    if (!target.startsWith(root + path.sep) && target !== root) { response.writeHead(403).end("Forbidden"); return; }
    fs.stat(target, (statError, stat) => {
      const file = statError || stat.isDirectory() ? path.join(target, "index.html") : target;
      fs.readFile(file, (error, bytes) => {
        if (error) { response.writeHead(404).end("Not found"); return; }
        if (path.basename(file) === "tracker.js") {
          bytes = Buffer.from(bytes.toString("utf8")
            .replace("https://axcouwiodqsauwnsiotn.supabase.co", apiUrl)
            .replace("sb_publishable_8H4XRh8V07Hlo0WwdfOXwg_2RXRX992", anonKey));
        }
        response.writeHead(200, { "content-type":mime[path.extname(file).toLowerCase()] || "application/octet-stream", "cache-control":"no-store" });
        response.end(bytes);
      });
    });
  });
  await new Promise((resolve, reject) => { server.once("error", reject); server.listen(8788, "127.0.0.1", resolve); });
}

try {
  const { data, error } = await admin.auth.admin.createUser({ email, password, email_confirm:true });
  if (error) throw error;
  userId = data.user?.id;
  assert.ok(userId, "Local Supabase Auth did not create the disposable UI user.");

  await startStaticServer();
  browser = await chromium.launch({ headless:true });

  for (const slug of ["green-tech", "mycology", "laboratory"]) {
    const context = await browser.newContext({ viewport:{ width:1440, height:1000 } });
    const page = await context.newPage();
    const pageErrors = [];
    page.on("pageerror", error => pageErrors.push(error.message));

    await page.route("https://cdn.jsdelivr.net/npm/@supabase/supabase-js@**", route => {
      const bundle = path.join(root, "node_modules/@supabase/supabase-js/dist/umd/supabase.js");
      if (!fs.existsSync(bundle)) throw new Error("Supabase UMD browser bundle was not installed.");
      return route.fulfill({ status:200, contentType:"application/javascript", body:fs.readFileSync(bundle,"utf8") });
    });

    await page.route("http://127.0.0.1:54321/**", async route => {
      const target = new URL(route.request().url());
      if (target.pathname.startsWith("/auth/v1/")) return route.continue();
      if (target.pathname === "/functions/v1/claim-ba-labs") {
        return route.fulfill({ status:200, contentType:"application/json", body:JSON.stringify({ ok:true, organization, role:"owner" }) });
      }
      if (target.pathname.startsWith("/functions/v1/")) {
        return route.fulfill({ status:200, contentType:"application/json", body:JSON.stringify({ ok:true, data:[], scenes:[] }) });
      }
      if (target.pathname.startsWith("/rest/v1/")) {
        return route.fulfill({ status:200, contentType:"application/json", headers:{ "content-range":"0-0/0" }, body:"[]" });
      }
      return route.fulfill({ status:200, contentType:"application/json", body:"{}" });
    });

    const response = await page.goto(`http://127.0.0.1:8788/batch-tracker/${slug}/`, { waitUntil:"networkidle", timeout:45000 });
    assert.equal(response?.status(), 200, `${slug}: workspace route must load.`);
    await page.locator("#authCard").waitFor({ state:"visible", timeout:15000 });
    assert.equal(await page.locator("#sectionNavigation").isVisible(), false, `${slug}: navigation leaked before login.`);
    assert.equal(await page.locator("#workspacePages").isVisible(), false, `${slug}: pages leaked before login.`);

    await page.locator("#authEmail").fill(email);
    await page.locator("#authPassword").fill(password);
    await page.locator("#signInButton").click();

    await page.waitForFunction(() => document.body.classList.contains("workspace-authenticated"), null, { timeout:30000 });
    await page.locator("#sectionNavigation").waitFor({ state:"visible", timeout:10000 });
    await page.locator("#workspacePages").waitFor({ state:"visible", timeout:10000 });
    await page.waitForFunction(() => getComputedStyle(document.querySelector("#authCard")).display === "none");
    assert.equal(await page.locator("#sectionNavigation [role=tab]").count(), 5, `${slug}: expected five authenticated tabs.`);
    assert.equal(await page.locator("#page-overview").isVisible(), true, `${slug}: overview should be active after login.`);
    const actualDomainModules = await page.evaluate(() => {
      const isHidden = selector => {
        const element = document.querySelector(selector);
        return !element || element.hidden || element.classList.contains("hidden") ||
          getComputedStyle(element).display === "none";
      };
      return {
        tracker: isHidden("#trackerCard"),
        plants: isHidden("#plantCard"),
        batches: isHidden("#batchCard")
      };
    });
    const expectedDomainModules = {
      "green-tech": { tracker:true, plants:false, batches:true },
      "mycology": { tracker:false, plants:true, batches:true },
      "laboratory": { tracker:false, plants:true, batches:false }
    }[slug];
    assert.deepEqual(actualDomainModules, expectedDomainModules,
      `${slug}: authenticated modules must be isolated to their owning sector.`);

    await page.locator("#signOutButton").click();
    await page.waitForFunction(() => !document.body.classList.contains("workspace-authenticated"), null, { timeout:15000 });
    await page.waitForFunction(() => getComputedStyle(document.querySelector("#sectionNavigation")).display === "none");
    await page.waitForFunction(() => getComputedStyle(document.querySelector("#workspacePages")).display === "none");
    await page.locator("#authCard").waitFor({ state:"visible", timeout:10000 });
    assert.deepEqual(pageErrors, [], `${slug}: browser runtime errors: ${pageErrors.join("; ")}`);
    console.log(`PASS ${slug}: local Supabase login -> authenticated UI -> five tabs -> sign-out -> locked UI.`);
    await context.close();
  }
} finally {
  if (browser) await browser.close();
  if (server) await new Promise(resolve => server.close(resolve));
  if (userId) { try { await admin.auth.admin.deleteUser(userId); } catch {} }
}
