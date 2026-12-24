import assert from "node:assert/strict";
import { hasGreenTechSiteContextChanged } from "../apps/web/greentech/site-context.mjs";

const site = { id: "farm-1", latitude: 36.75, longitude: 5.05 };
assert.equal(hasGreenTechSiteContextChanged(site, { ...site }), false,
  "refreshing a registry with unchanged site coordinates preserves the context");
assert.equal(hasGreenTechSiteContextChanged(site, { ...site, latitude: 36.76 }), true,
  "changing latitude for the same site invalidates its environmental context");
assert.equal(hasGreenTechSiteContextChanged(site, { ...site, longitude: 5.06 }), true,
  "changing longitude for the same site invalidates its environmental context");
assert.equal(hasGreenTechSiteContextChanged(site, { ...site, latitude: "36.750", longitude: "5.050" }), false,
  "equivalent numeric coordinate representations do not cause needless invalidation");
assert.equal(hasGreenTechSiteContextChanged(site, { ...site, id: "farm-2" }), true,
  "switching site identity invalidates the environmental context");
assert.equal(hasGreenTechSiteContextChanged({ ...site, latitude: null, longitude: null }, site), true,
  "adding coordinates invalidates the previously ungeoreferenced context");
console.log("GreenTech site context invalidation contract: OK");
