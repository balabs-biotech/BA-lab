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
  hub: 2.1,
  primary: 2.0,
  verified: 1.65,
  cross: 0.65,
  generation: (generation) => Math.max(0.55, generation === 1 ? 1.9 : generation === 2 ? 1.45 : 1.05)
};

// The public site uses the shared biological renderer with its own taxonomy,
// filament hierarchy and overview-depth settings.
export function createPixiRenderer(canvas) {
  return createSharedPixiRenderer(canvas, {
    palette: PUBLIC_PALETTE,
    lineWidths: PUBLIC_LINE_WIDTHS,
    maxOverviewEdgeDepth: 2,
    maxOverviewCrossEdgeScale: 3.2,
    backgroundColor: 0x0c1424,
    fieldGlowColor: 0x17263a,
    starColor: 0xded9cc,
    accentColor: 0xc18a54,
    textColor: 0xe8e4d9,
    contentLinkColor: 0x89aebc,
    colorRootLabels: true,
    highlightHubSubpages: true,
    centerRootLabelAbove: true,
    organicJunctions: true
  });
}
