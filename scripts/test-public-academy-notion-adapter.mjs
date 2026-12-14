import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createPublicMycologyNetwork } from "../ecosystem/explorer-2d-graph.js";

const languages = ["fr", "en", "ar", "pt"];
const universeIds = [
  "microbiology", "plants", "ecology", "bioprocesses",
  "biomaterials", "instrumentation", "digital", "physical"
];
const mycologyPages = {
  fr: [
    ["myco-resources", "Ressources fongiques", "3e273152f1718172bb0be5342cc16e0e"],
    ["myco-culture", "Culture & multiplication", "3e273152f171817c82bdee3cf1c68bb8"],
    ["myco-applications", "Applications mycologiques", "3e273152f1718144bb67d07e93c3aa2d"]
  ],
  en: [
    ["myco-resources", "Fungal resources", "40173152f1718111a73ced2825985454"],
    ["myco-culture", "Culture and propagation", "40173152f17181478c7bd4091e648053"],
    ["myco-applications", "Mycological applications", "40173152f17181969ca9ec1b3dfe5435"]
  ],
  ar: [
    ["myco-resources", "الموارد الفطرية", "40173152f171814b88a0dbb38a75acdd"],
    ["myco-culture", "الزراعة والإكثار", "40173152f1718101afcbdb364eb5d44a"],
    ["myco-applications", "التطبيقات الفطرية", "40173152f17181afb288feda1d2c3e5c"]
  ],
  pt: [
    ["myco-resources", "Recursos fúngicos", "40173152f171812fb8d5de62178f6aef"],
    ["myco-culture", "Cultura e propagação", "40173152f171811f89bddf90ecd97465"],
    ["myco-applications", "Aplicações micológicas", "40173152f17181a99780d3ca1ee77cdb"]
  ]
};
const hubUrls = {
  fr: "https://app.notion.com/p/3e273152f1718161b154d8b8fc50f063",
  en: "https://app.notion.com/p/40173152f17181019838de83de8173f3",
  ar: "https://app.notion.com/p/40173152f171813ba690d5064844f54a",
  pt: "https://app.notion.com/p/40173152f171814dad1adcd7559c7823"
};

for (const lang of languages) {
  const manifest = JSON.parse(readFileSync(new URL(`../ecosystem/notion-tree.${lang}.json`, import.meta.url), "utf8"));
  assert.deepEqual(manifest.domains.map((domain) => domain.id), universeIds, `${lang}: the canonical eight universes and order must remain stable`);
  const children = mycologyPages[lang].map(([id, title, notionId]) => ({
    id, title, notionId, url: `https://app.notion.com/p/${notionId}`, children: []
  }));
  const graph = createPublicMycologyNetwork(manifest.domains, {
    id: "mycology-center",
    title: "🍄 Mycology",
    url: hubUrls[lang],
    children
  });

  const mycologySubpages = graph.nodes.filter((node) => node.rootId === "mycology-center" && node.parent === "mycology-center");
  assert.equal(mycologySubpages.length, 3, `${lang}: the three real MYCOLOGIE subpages must be rendered beneath the mycology center`);
  assert.deepEqual(new Set(mycologySubpages.map((node) => node.data.notionId)), new Set(children.map((page) => page.notionId)));
  assert.ok(mycologySubpages.every((node) => node.data.url === `https://app.notion.com/p/${node.data.notionId}`), `${lang}: every mycology subpage must retain its direct Notion destination`);

  const roots = universeIds.map((id) => graph.byId.get(id));
  assert.ok(roots.every(Boolean), `${lang}: all eight universe roots must exist`);
  assert.equal(graph.stats.universeCount, 8, `${lang}: MYCOLOGIE must not be counted as a ninth universe`);
  assert.ok(roots.every((root) => graph.edges.some((edge) => edge.hubLink && edge.a.id === "mycology-center" && edge.b.id === root.id)), `${lang}: every universe must remain connected to the mycology core`);

  const angles = roots.map((root) => Math.atan2(root.y, root.x)).sort((a, b) => a - b);
  const gaps = angles.map((angle, index) => (angles[(index + 1) % angles.length] - angle + Math.PI * 2) % (Math.PI * 2));
  assert.ok(Math.max(...gaps) - Math.min(...gaps) > 0.12, `${lang}: the public graph must use the Academy's asymmetric biological anchor field, not an evenly spaced radial ring`);

  const notionNodes = graph.nodes.filter((node) => node.data?.notionId);
  assert.equal(new Set(notionNodes.map((node) => node.data.notionId)).size, notionNodes.length, `${lang}: each Notion page must have one canonical graph identity`);
  assert.ok(notionNodes.every((node) => node.data.url === `https://app.notion.com/p/${node.data.notionId}`), `${lang}: every rendered Notion page must open its own canonical Notion URL`);
  console.log(`✓ ${lang}: mycology subpages + eight Academy-aligned universes + ${notionNodes.length} Notion pages`);
}
