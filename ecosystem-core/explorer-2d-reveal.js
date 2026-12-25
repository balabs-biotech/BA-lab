// Public explorer reveal schedule: one hierarchy generation at a time.
// Thresholds are camera scales indexed by the child node's Notion depth.
export function hierarchyRevealAlpha(scale, depth, thresholds, fadeSpan = 0.24) {
  if (!Array.isArray(thresholds) || !Number.isFinite(scale) || !Number.isInteger(depth) || depth < 0) return 0;
  const threshold = thresholds[Math.min(depth, thresholds.length - 1)];
  if (!Number.isFinite(threshold)) return 0;
  if (depth === 0 || threshold <= 0) return 1;
  const start = Math.max(0, threshold - fadeSpan * 0.5);
  return Math.max(0, Math.min(1, (scale - start) / fadeSpan));
}


// Cross-territory and synthetic filaments are contextual: only a selected
// universe root may expose links touching that territory.
export function edgeBelongsToSelectedUniverse(edge, selected) {
  if (!edge || !selected || selected.level !== 0 || typeof selected.id !== "string") return false;
  return edge.a?.rootId === selected.id || edge.b?.rootId === selected.id;
}
