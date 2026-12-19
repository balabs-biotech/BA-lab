import { createPixiRenderer as createSharedPixiRenderer } from "../ecosystem-core/explorer-2d-pixi.js";

const PUBLIC_PALETTE = {
  publicCore: 0xc18a54,
  microbiology: 0x789fbb,
  plants: 0xb39a67,
  ecology: 0x719a91,
  bioprocesses: 0xb87958,
  biomaterials: 0xc5b89d,
  instrumentation: 0x8da9bd,
  digital: 0x9b91b7,
  physical: 0xd0b57d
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
    maxOverviewEdgeDepth: 1,
    overviewRevealScale: 1.18,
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
    backgroundColor: 0x0c1424,
    fieldGlowColor: 0x17263a,
    starColor: 0xded9cc,
    accentColor: 0xc18a54,
    textColor: 0xe8e4d9,
    contentLinkColor: 0x89aebc,
    colorRootLabels: true,
    highlightHubSubpages: true,
    centerRootLabelAbove: true,
    fullRootLabels: true
  });
}
