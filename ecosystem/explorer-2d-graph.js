import { createVernpixiNetwork } from "../ecosystem-core/explorer-2d-network.js";

const UNIVERSE_IDS = [
  "microbiology", "plants", "ecology", "bioprocesses",
  "biomaterials", "instrumentation", "digital", "physical"
];
const ROOT_ANCHORS = [
  [0, 0],
  [-0.62, -0.34], [-0.17, -0.62], [0.39, -0.48], [0.68, 0.08],
  [0.24, 0.53], [-0.34, 0.57], [-0.70, 0.19], [0.02, -0.02]
];
const ROOT_LAYOUT_IDS = ["publicCore", ...UNIVERSE_IDS];
const PORTRAIT_ROOT_ANCHORS = [
  [0, 0],
  [-0.30, -0.58], [0, -0.22], [0.30, -0.58], [0.30, 0],
  [0.30, 0.58], [0, 0.22], [-0.30, 0.58], [-0.30, 0]
];
const hash = (value) => {
  let result = 2166136261;
  for (let i = 0; i < value.length; i += 1) result = Math.imul(result ^ value.charCodeAt(i), 16777619);
  return result >>> 0;
};
const clamp = (value, min, max) => Math.max(min, Math.min(max, value));
const countSubtree = (node) => 1 + (node.children || []).reduce((sum, child) => sum + countSubtree(child), 0);

function notionIdFromUrl(url) {
  return typeof url === "string" ? url.match(/\/p\/([a-f0-9]{32})/i)?.[1] || null : null;
}
function normalizeNotionNode(node) {
  const notionId = node.notionId || notionIdFromUrl(node.url);
  return {
    ...node,
    ...(notionId ? { notionId, url: `https://app.notion.com/p/${notionId}` } : {}),
    children: (node.children || []).map(normalizeNotionNode)
  };
}

// Reference blocks remain links to one canonical page; they never become duplicate nodes.
function canonicalizeNotionTree(tree) {
  const canonicalByNotionId = new Map();
  const collect = (items) => {
    for (const item of items || []) {
      if (item.kind !== "reference" && item.kind !== "label" && item.notionId && !canonicalByNotionId.has(item.notionId)) {
        canonicalByNotionId.set(item.notionId, item.id);
      }
      collect(item.children);
    }
  };
  collect(tree);
  const seen = new Set();
  const prune = (item, parent = null) => {
    if (item.kind === "label") {
      for (const child of item.children || []) {
        const kept = prune(child, parent);
        if (kept && parent) parent.children.push(kept);
      }
      return null;
    }
    if (item.kind === "reference") {
      const target = canonicalByNotionId.get(item.notionId);
      if (parent && target && target !== parent.id) {
        const relations = [...(parent.relations || [])];
        if (!relations.some((relation) => relation.target === target)) {
          relations.push({ target, label: "Notion reference", basis: "notion-link" });
        }
        parent.relations = relations;
      }
      return null;
    }
    if (item.notionId && seen.has(item.notionId)) {
      const target = canonicalByNotionId.get(item.notionId);
      if (parent && target && target !== parent.id) {
        const relations = [...(parent.relations || [])];
        if (!relations.some((relation) => relation.target === target)) {
          relations.push({ target, label: "Notion page link", basis: "notion-link" });
        }
        parent.relations = relations;
      }
      return null;
    }
    if (item.notionId) seen.add(item.notionId);
    const copy = { ...item, children: [] };
    for (const child of item.children || []) {
      const kept = prune(child, copy);
      if (kept) copy.children.push(kept);
    }
    return copy;
  };
  return tree.map((item) => prune(item)).filter(Boolean);
}

function addRelationIndex(index, id, entry) {
  if (!index.has(id)) index.set(id, []);
  index.get(id).push(entry);
}

/**
 * Public Notion adapter over the Academy's shared Vernpixi graph engine.
 * MYCOLOGIE is the fixed biological centre with its real Notion subpages.
 * The eight scientific universes retain independent roots and Academy anchors;
 * their hub filaments are visual links, not false Notion parent relationships.
 */
export function createPublicMycologyNetwork(sourceTree, hub, options = {}) {
  if (!Array.isArray(sourceTree) || sourceTree.length !== 8) {
    throw new Error("The public explorer requires exactly eight scientific universes.");
  }
  if (!hub || typeof hub.id !== "string" || typeof hub.url !== "string") {
    throw new Error("A valid public mycology Notion page is required.");
  }
  if (sourceTree.some((universe, index) => universe.id !== UNIVERSE_IDS[index])) {
    throw new Error("The public universe order must match the canonical eight-domain taxonomy.");
  }

  const normalizedHubChildren = (hub.children || []).map(normalizeNotionNode);
  const normalizedUniverses = sourceTree.map(normalizeNotionNode);
  const hubChildIds = new Set(normalizedHubChildren.map((node) => node.id));
  const universeRootIds = new Set(normalizedUniverses.map((node) => node.id));

  // Canonicalize all nine source branches together so a page referenced from
  // another universe still receives one graph identity and an evidence link.
  const canonicalRoot = canonicalizeNotionTree([{
    id: "__public_notion_root__",
    title: "Public Notion tree",
    children: [...normalizedHubChildren, ...normalizedUniverses]
  }])[0];
  const canonicalItems = canonicalRoot?.children || [];
  const mycologyChildren = canonicalItems.filter((node) => hubChildIds.has(node.id));
  const universes = canonicalItems.filter((node) => universeRootIds.has(node.id));
  if (universes.length !== 8) {
    throw new Error("Notion canonicalization must preserve all eight scientific universe roots.");
  }

  const hubNotionId = hub.notionId || notionIdFromUrl(hub.url);
  if (!hubNotionId) throw new Error("The mycology centre must resolve to a canonical Notion page ID.");
  const hubTree = {
    ...hub,
    notionId: hubNotionId,
    url: `https://app.notion.com/p/${hubNotionId}`,
    r: 28,
    children: mycologyChildren
  };
  const universeTrees = universes.map((universe) => ({
    ...universe,
    r: clamp(13 + Math.sqrt(Math.max(1, countSubtree(universe) - 1)) * 0.72, 15, 25)
  }));

  const network = createVernpixiNetwork([hubTree, ...universeTrees], {
    rootLayoutIds: ROOT_LAYOUT_IDS,
    rootAnchors: options.layout === "portrait" ? PORTRAIT_ROOT_ANCHORS : ROOT_ANCHORS,
    interterritoryRootIds: universeTrees.map((universe) => universe.id),
    rootTerritoryMass: options.layout === "portrait" ? 1 : undefined,
    fixedRootIds: [hub.id]
  });
  const nodes = network.nodes;
  const byId = network.byId;
  const center = byId.get(hub.id);
  if (!center) throw new Error("The shared Academy engine did not create the MYCOLOGIE centre.");
  if (Math.abs(center.x) > 1e-8 || Math.abs(center.y) > 1e-8) {
    throw new Error("The MYCOLOGIE centre must remain fixed at the origin.");
  }

  // Preserve the Academy's local biological anastomoses. Only documented
  // cross-universe Notion/content relations are excluded from this mesh here;
  // they are re-added below with their evidence and relation metadata.
  const edges = network.edges
    .filter((edge) => !edge.cross || edge.interterritory || (!edge.verified && edge.a.rootId === edge.b.rootId))
    .map((edge) => edge.cross && !edge.verified && !edge.interterritory ? { ...edge, localAnastomosis: true } : edge);
  const localAnastomoses = edges.filter((edge) => edge.cross && !edge.verified).length;
  for (const edge of edges) {
    edge.generation = edge.depth ?? Math.max(edge.a.level, edge.b.level);
    edge.fractal = !edge.localAnastomosis && !edge.interterritory;
    if (edge.generation === 1 && !edge.localAnastomosis) edge.primaryHypha = true;
  }

  // The eight universe roots are independent Notion siblings. Their connection
  // to MYCOLOGIE is a biological hub filament, never a fabricated page parent.
  universes.forEach((universe, index) => {
    const target = byId.get(universe.id);
    if (!target) throw new Error("Missing canonical universe node: " + universe.id);
    edges.push({
      a: center,
      b: target,
      depth: 0,
      generation: 1,
      hubLink: true,
      primaryHypha: true,
      inoculationIndex: index,
      seed: hash("mycology|" + universe.id)
    });
  });

  const relationIndex = new Map();
  const relationPairs = new Set();
  let explicitRelations = 0;
  let contentRelations = 0;
  for (const source of nodes) {
    for (const relation of source.data?.relations || []) {
      const target = byId.get(relation.target);
      if (!target || target.id === source.id || source.rootId === target.rootId) continue;
      const key = [source.id, target.id].sort().join("|");
      if (relationPairs.has(key)) continue;
      relationPairs.add(key);
      const basis = relation.basis === "notion-link" ? "notion-link" : "page-content";
      const entry = { target: target.id, label: relation.label, basis, evidence: relation.evidence };
      addRelationIndex(relationIndex, source.id, entry);
      addRelationIndex(relationIndex, target.id, { ...entry, target: source.id });
      edges.push({
        a: source,
        b: target,
        depth: Math.max(source.level, target.level),
        generation: Math.max(source.level, target.level) + 1,
        cross: true,
        verified: true,
        basis,
        label: relation.label,
        evidence: relation.evidence,
        seed: hash(key)
      });
      if (basis === "notion-link") explicitRelations += 1;
      else contentRelations += 1;
    }
  }

  const stats = {
    universeCount: 8,
    inoculationPoints: 8,
    mycologySubpageCount: mycologyChildren.length,
    mycologyBranchPageCount: nodes.filter((node) => node.rootId === hub.id && node.data?.notionId).length,
    nodeCount: nodes.length,
    edgeCount: edges.length,
    verifiedRelations: relationPairs.size,
    explicitRelations,
    contentRelations,
    crossUniverseConnections: relationPairs.size,
    localAnastomoses,
    interterritoryAnastomoses: network.stats.interterritoryAnastomoses,
    interterritoryConnected: network.stats.interterritoryConnected,
    canonicalNotionPageCount: nodes.filter((node) => node.data?.notionId).length
  };
  return { nodes, edges, byId, relationIndex, stats };
}
