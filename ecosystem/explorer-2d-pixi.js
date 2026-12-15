import { createPixiRenderer as createAcademyPixiRenderer } from "../ecosystem-core/explorer-2d-pixi.js";

const PUBLIC_PALETTE = {
  publicCore: 0xb18fc2,
  microbiology: 0x79a991,
  plants: 0x86a96f,
  ecology: 0x9da77b,
  bioprocesses: 0xc88773,
  biomaterials: 0xb18fc2,
  instrumentation: 0x80aeb8,
  digital: 0x7e9db5,
  physical: 0xb5b58d
};
const PUBLIC_LINE_WIDTHS = {
  hub: 1.5,
  primary: 1.5,
  verified: 1.2,
  cross: 0.55,
  generation: (generation) => Math.max(0.45, generation === 1 ? 1.5 : generation === 2 ? 1.15 : 0.85)
};

// The public site uses the Academy renderer itself. Only taxonomy colours,
// hierarchy thickness is supplied by this adapter; the Academy's full fractal depth stays visible.
export function createPixiRenderer(canvas) {
  return createAcademyPixiRenderer(canvas, {
    palette: PUBLIC_PALETTE,
    lineWidths: PUBLIC_LINE_WIDTHS,
    maxOverviewEdgeDepth: 2,
    maxOverviewCrossEdgeScale: 3.2
  });
}
