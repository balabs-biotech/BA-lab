/**
 * Explicit demo adapter for interface work.
 * The shape mirrors the verified culture/material relationship without reading
 * or changing production records.
 */
const demoCultures = [
  { id: "demo-001", code: "PLEU-001", cultureTypeCode: "broth", cultureTypeLabel: "Broth", materialCode: "LC-001", materialState: "active", generation: 2, createdAt: "2026-11-28" },
  { id: "demo-002", code: "GAN-002", cultureTypeCode: "agar", cultureTypeLabel: "Agar", materialCode: "AG-002", materialState: "archived", generation: 1, createdAt: "2026-11-21" },
  { id: "demo-003", code: "PLEU-003", cultureTypeCode: "grain_spawn", cultureTypeLabel: "Grain spawn", materialCode: "GS-003", materialState: "depleted", generation: 3, createdAt: "2026-11-30" }
];

export const demoCultureRepository = {
  async list() {
    return demoCultures.map(culture => ({ ...culture }));
  }
};
