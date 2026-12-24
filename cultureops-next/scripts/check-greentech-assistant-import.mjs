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
    assert.match(prompt, /"version": 2/);
    assert.match(prompt, /"field_notes"/);
    assert.match(prompt, /site_code/);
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


{
  const v2 = {
    schema: valid.schema,
    version: 2,
    sites: [{ code: "FERME-02", name: "Verger", location_type: "farm" }],
    field_notes: [{
      site_code: "FERME-02",
      title: "Sol humide après arrosage",
      description: "Le sol est encore humide le lendemain de l’arrosage.",
      category: "soil",
      observed_at: "2026-12-22",
    }],
  };
  const parsed = parseGreenTechAssistantImport(JSON.stringify(v2));
  assert.equal(parsed.fieldNotes.length, 1);
  assert.equal(parsed.fieldNotes[0].siteCode, "FERME-02");
  assert.equal(parsed.fieldNotes[0].category, "soil");
  assert.equal(parsed.fieldNotes[0].observedAt, "2026-12-22");
}

{
  const notesOnly = {
    schema: valid.schema, version: 2, sites: [],
    field_notes: [{
      site_code: "EXISTING-01", title: "Observation",
      description: "Une feuille est tombée près du rang.",
      category: "crop", observed_at: null,
    }],
  };
  assert.equal(parseGreenTechAssistantImport(JSON.stringify(notesOnly)).sites.length, 0);
}

for (const invalid of [
  { schema: valid.schema, version: 2, sites: [], field_notes: [] },
  { schema: valid.schema, version: 2, sites: [{ code: "A", name: "A" }] },
  { schema: valid.schema, version: 2, sites: [{ code: "A", name: "A" }], field_notes: [{ site_code: "A", title: "X", description: "Y", category: "diagnosis" }] },
  { schema: valid.schema, version: 2, sites: [{ code: "A", name: "A" }], field_notes: [{ site_code: "A", title: "X", description: "Y".repeat(4001) }] },
  { schema: valid.schema, version: 2, sites: [{ code: "A", name: "A" }], field_notes: [{ site_code: "A", title: "X", description: "Y", observed_at: "2026-99-99" }] },
  { schema: valid.schema, version: 2, sites: [{ code: "A", name: "A" }], field_notes: Array.from({ length: 101 }, () => ({ site_code: "A", title: "X", description: "Y" })) },
]) {
  assert.throws(() => parseGreenTechAssistantImport(JSON.stringify(invalid)));
}

{
  const blankOptionals = parseGreenTechAssistantImport(JSON.stringify({
    schema: valid.schema, version: 1,
    sites: [{ code: "EMPTY-01", name: "Serre", latitude: "", longitude: "", area_ha: "" }],
  }));
  assert.equal(blankOptionals.sites[0].latitude, null);
  assert.equal(blankOptionals.sites[0].longitude, null);
  assert.equal(Object.hasOwn(blankOptionals.sites[0].metadata, "area_ha"), false);
}

assert.throws(() => parseGreenTechAssistantImport(JSON.stringify({
  schema: valid.schema, version: 2, sites: [],
  field_notes: [{
    site_code: "S".repeat(81), title: "Note", description: "Observation",
  }],
})));

{
  const integralDecimalVersion = JSON.stringify({
    schema: valid.schema, version: 2, sites: [{ code: "S1", name: "Serre" }], field_notes: [],
  }).replace('"version":2', '"version":2.0');
  assert.equal(parseGreenTechAssistantImport(integralDecimalVersion).version, 2);
}



{
  const draft = parseGreenTechAssistantImport(JSON.stringify({
    schema: valid.schema, version: 2,
    sites: [{ code: "NEW-01", name: "Nouvelle ferme" }],
    field_notes: [
      { site_code: "NEW-01", title: "Note nouvelle", description: "Observation" },
      { site_code: "EXISTING-01", title: "Note existante", description: "Observation" },
    ],
  }));
  const { validateGreenTechAssistantReferences } = await import("../apps/web/greentech/assistant-import.mjs");
  assert.deepEqual(validateGreenTechAssistantReferences(draft, [
    { code: "EXISTING-01", name: "Ferme existante" },
  ]), []);
}

{
  const { validateGreenTechAssistantReferences } = await import("../apps/web/greentech/assistant-import.mjs");
  const unknown = parseGreenTechAssistantImport(JSON.stringify({
    schema: valid.schema, version: 2, sites: [],
    field_notes: [{ site_code: "MISSING-01", title: "Note", description: "Observation" }],
  }));
  assert.deepEqual(validateGreenTechAssistantReferences(unknown, []), [
    { type: "unknown_site_reference", code: "MISSING-01" },
  ]);

  const collision = parseGreenTechAssistantImport(JSON.stringify({
    schema: valid.schema, version: 2,
    sites: [{ code: "EXISTING-01", name: "Autre ferme" }],
    field_notes: [{ site_code: "EXISTING-01", title: "Note", description: "Observation" }],
  }));
  assert.deepEqual(validateGreenTechAssistantReferences(collision, [
    { code: "EXISTING-01", name: "Ferme existante" },
  ]), [{ type: "site_code_collision", code: "EXISTING-01" }]);
}

console.log("GreenTech external-LLM JSON import contract verified.");
