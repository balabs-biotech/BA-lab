/**
 * Explicit demo adapter for interface work.
 * Replace with the Supabase adapter only after schema and RLS contracts are verified.
 */
const demoCultures = [
  { id: "demo-001", code: "PLEU-001", name: "Pleurotus ostreatus", status: "active", type: "Culture liquide", updatedAt: "2026-11-28" },
  { id: "demo-002", code: "GAN-002", name: "Ganoderma lucidum", status: "archived", type: "Souche mère", updatedAt: "2026-11-21" },
  { id: "demo-003", code: "TRI-003", name: "Trichoderma harzianum", status: "active", type: "Culture sur gélose", updatedAt: "2026-11-30" }
];

export const demoCultureRepository = {
  async list() {
    return demoCultures.map(culture => ({ ...culture }));
  }
};
