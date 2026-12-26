import { createPixiRenderer as createSharedPixiRenderer } from "../ecosystem-core/explorer-2d-pixi.js";

const PUBLIC_PALETTE = {
  publicCore: 0xc58a3e,
  microbiology: 0x16a6c6,
  plants: 0xe1b86d,
  ecology: 0x3b8a93,
  bioprocesses: 0xc58a3e,
  biomaterials: 0xd5c6a5,
  instrumentation: 0x68a9c7,
  digital: 0x9a92bd,
  physical: 0xe1b86d
};
const PUBLIC_LINE_WIDTHS = {
  hub: 1.5,
  primary: 1.5,
  verified: 1.2,
  cross: 1.05,
  generation: (generation) => Math.max(0.45, generation === 1 ? 1.5 : generation === 2 ? 1.15 : 0.85)
};

// The public site inherits the Academy renderer’s native hierarchy visibility.
// Only the public palette, anchor scale and cross-universe context rules differ.
// Keep one deterministic growth path at every zoom: the overview must not flatten
// hierarchy filaments and then snap them into curves when the camera crosses a threshold.
// Directional bends stay subtle, so primary axes can remain taut without looking mechanical.
export function createPixiRenderer(canvas) {
  return createSharedPixiRenderer(canvas, {
    palette: PUBLIC_PALETTE,
    lineWidths: PUBLIC_LINE_WIDTHS,
    hierarchyRevealScaleMultipliers: [0, 1.10, 1.40, 1.80, 2.30, 2.90, 3.70, 4.70, 5.80],
    hierarchyRevealFadeSpan: 0.24,
    maxOverviewCrossEdgeScale: 1.18,
    nodeRadiusScale: 0.78,
    nodeHaloScale: 1.55,
    labelScale: 1.2,
    hideOverviewVisualOnlyEdges: true,
    showOverviewSecondaryTendrils: false,
    showSecondaryTendrils: false,
    routeRootRelationsAlongRing: false,
    routeCrossRelationsAlongRing: false,
    backgroundColor: 0x071b36,
    fieldGlowColor: 0x102b49,
    starColor: 0xf3eee3,
    accentColor: 0xc58a3e,
    textColor: 0xf3eee3,
    contentLinkColor: 0x16a6c6,
    colorRootLabels: true,
    highlightHubSubpages: true,
    centerRootLabelAbove: true,
    fullRootLabels: true
  });
}
