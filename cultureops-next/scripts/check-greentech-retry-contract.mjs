import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const app = readFileSync(new URL("../apps/web/greentech/app.mjs", import.meta.url), "utf8");
const i18n = readFileSync(new URL("../apps/web/greentech/i18n.mjs", import.meta.url), "utf8");

assert.match(app, /function showRetryStatus\(node, message, onRetry\)/,
  "recoverable status messages expose a reusable retry action");
assert.match(app, /showRetryStatus\(nodes\.siteStatus, i18n\.t\("sites\.loadError"\), \(\) => refreshSites\(organizationId\)\)/,
  "a failed site registry load can be retried without signing out");
assert.match(app, /showRetryStatus\(nodes\.fieldNoteStatus, i18n\.t\("fieldNotes\.error"\), \(\) => refreshFieldNotes\(locationId\)\)/,
  "a failed field journal load can be retried for the same site");
assert.match(app, /nodes\.weatherLoad\.addEventListener\("click", \(\) => \{\s*if \(selectedSiteId\) void loadWeather\(selectedSiteId\);/,
  "the weather action retries the weather request rather than reloading only the timeline");
for (const locale of ["fr", "en", "ar"]) {
  assert.match(i18n, new RegExp(locale + ": \\{[\\s\\S]*?\\\"common\\.retry\\\""),
    `the retry action is translated for ${locale}`);
}
console.log("GreenTech recoverable retry contract: OK");
