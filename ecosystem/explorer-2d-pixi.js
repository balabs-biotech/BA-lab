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

// The public site uses the shared biological renderer with its own taxonomy,
// filament hierarchy and overview-depth settings.
export function createPixiRenderer(canvas) {
  return createSharedPixiRenderer(canvas, {
    palette: PUBLIC_PALETTE,
    lineWidths: PUBLIC_LINE_WIDTHS,
    maxOverviewEdgeDepth: 0,
    overviewRevealScale: 1.18,
    hierarchyRevealScales: [0, 1.18, 1.62, 2.2, 2.95, 3.9, 5.1, 6.6, 8.2],
    hierarchyRevealFadeSpan: 0.24,
    maxOverviewCrossEdgeScale: 1.18,
    minOverviewEdgeAlpha: 0.10,
    verifiedEdgeAlpha: 0.88,
    overviewLineAlphaScale: 1.35,
    anastomosisStrokeAlpha: 0.14,
    minAnastomosisAlpha: 0.06,
    nodeRadiusScale: 0.78,
    nodeHaloScale: 1.55,
    showOverviewLocalAnastomoses: false,
    showOverviewAnastomoses: false,
    hideOverviewVisualOnlyEdges: true,
    showOverviewSecondaryTendrils: false,
    straightenOverviewHierarchy: true,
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
