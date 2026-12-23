import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const migration = await readFile(
  new URL("../migrations/20261223190000_add_greentech_field_notes.sql", import.meta.url),
  "utf8",
);
const parser = await readFile(
  new URL("../../cultureops-next/apps/web/greentech/assistant-import.mjs", import.meta.url),
  "utf8",
);
const data = await readFile(
  new URL("../../cultureops-next/apps/web/greentech/data.mjs", import.meta.url),
  "utf8",
);
const app = await readFile(
  new URL("../../cultureops-next/apps/web/greentech/app.mjs", import.meta.url),
  "utf8",
);

assert.match(migration, /CREATE TABLE public\.greentech_field_notes/);
assert.match(migration, /FOREIGN KEY \(organization_id, location_id\)[\s\S]*?REFERENCES public\.locations/);
assert.match(migration, /ENABLE ROW LEVEL SECURITY/);
assert.match(migration, /private\.is_org_member\(organization_id\)/);
assert.match(migration, /input_method IN \('manual', 'external_llm'\)/);
assert.match(migration, /recorded_by uuid DEFAULT auth\.uid\(\)/, "field notes default to the authenticated user when written from native clients");
assert.match(migration, /jsonb_typeof\(metadata\) = 'object'/);
assert.doesNotMatch(migration, /CREATE TABLE public\.(?:environmental_observations|measurements)/i);

assert.match(parser, /"field_notes"/);
assert.match(parser, /MAX_FIELD_NOTES/);
assert.match(parser, /site_code/);
assert.match(data, /external_llm_user_confirmed/, "external assistant observations are explicitly marked as user-confirmed imports at persistence time");
assert.match(data, /async function createFieldNote\(/);
assert.match(data, /async function loadFieldNotes\(/);
assert.match(data, /from\("greentech_field_notes"\)/);
assert.match(app, /data\.createFieldNote\(/);
assert.match(app, /data\.loadFieldNotes\(/);
assert.match(app, /fieldNotes/);

console.log("GreenTech field-note schema, RLS, assistant contract and web persistence verified.");
