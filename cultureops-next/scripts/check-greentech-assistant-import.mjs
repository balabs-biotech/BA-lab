import assert from "node:assert/strict";
import { buildGreenTechAssistantPrompt, parseGreenTechAssistantImport } from "../apps/web/greentech/assistant-import.mjs";

const valid = {
  schema: "cultureops.greentech.assistant-import",
  version: 1,
  sites: [{
    code: "FERME-01",
    name: "Ferme familiale",
    location_type: "farm",
    latitude: 36.75,
    longitude: 5.08,
    crop: "olivier",
    area_ha: 2.5,
    notes: "Irrigation goutte à goutte",
  }],
};

{
  const parsed = parseGreenTechAssistantImport(JSON.stringify(valid));
  assert.equal(parsed.sites.length, 1);
  assert.deepEqual(parsed.sites[0], {
    code: "FERME-01", name: "Ferme familiale", locationType: "farm",
    latitude: 36.75, longitude: 5.08,
    metadata: { crop: "olivier", area_ha: 2.5, notes: "Irrigation goutte à goutte" },
  });
}

{
  const parsed = parseGreenTechAssistantImport(JSON.stringify({
    schema: valid.schema, version: 1,
    sites: [{ code: "SERRE-1", name: "Serre", location_type: "greenhouse" }],
  }));
  assert.equal(parsed.sites[0].latitude, null);
  assert.equal(parsed.sites[0].longitude, null);
}

for (const invalid of [
  "{",
  " ".repeat(128_001),
  JSON.stringify({ ...valid, schema: "other" }),
  JSON.stringify({ ...valid, version: 2 }),
  JSON.stringify({ ...valid, sites: [] }),
  JSON.stringify({ ...valid, sites: [{ ...valid.sites[0], latitude: 91 }] }),
  JSON.stringify({ ...valid, sites: [{ ...valid.sites[0], longitude: null }] }),
  JSON.stringify({ ...valid, sites: [{ ...valid.sites[0], location_type: "unknown" }] }),
  JSON.stringify({ ...valid, sites: [{ ...valid.sites[0], code: "C".repeat(81) }] }),
  JSON.stringify({ ...valid, sites: [{ ...valid.sites[0], latitude: "36.75" }] }),
  JSON.stringify({ ...valid, sites: [{ ...valid.sites[0], area_ha: "2.5" }] }),

  JSON.stringify({ ...valid, sites: [{ ...valid.sites[0], name: "N".repeat(161) }] }),
]) {
  assert.throws(() => parseGreenTechAssistantImport(invalid));
}

{
  const fr = buildGreenTechAssistantPrompt("fr");
  const en = buildGreenTechAssistantPrompt("en");
  const ar = buildGreenTechAssistantPrompt("ar");
  for (const prompt of [fr, en, ar]) {
    assert.match(prompt, /cultureops\.greentech\.assistant-import/);
    assert.match(prompt, /"version": 1/);
    assert.match(prompt, /"sites"/);
    assert.match(prompt, /JSON/);
  }
  assert.match(fr, /N’invente jamais/);
  assert.match(en, /Never invent/);
  assert.match(ar, /لا تختلق/);
}

  assert.throws(() => parseGreenTechAssistantImport(JSON.stringify({
    schema: valid.schema, version: 1,
    sites: [{ code: "A", name: "A", location_type: "farm", planting_date: "2026-99-99" }],
  })));
  assert.throws(() => parseGreenTechAssistantImport(JSON.stringify({
    schema: valid.schema, version: 1,
    sites: [{ code: "A", name: "A" }, { code: "a", name: "Duplicate" }],
  })));

console.log("GreenTech external-LLM JSON import contract verified.");
