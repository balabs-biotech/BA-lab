/* BA Labs CultureOps — isolated PixiJS sector scenes.
   These scenes are procedural visual metaphors, never scientific measurements.
   The existing SVG/HTML scene remains underneath as a zero-dependency fallback.
   PixiJS is lazy-loaded only after the sector visual enters the viewport. */
(() => {
  "use strict";
  const host = document.querySelector(".ba-sector-visual");
  if (!host || host.dataset.pixiSceneReady === "true") return;
  const domain = document.body.dataset.domain || "laboratory";
  if (!["mycology", "agronomy", "laboratory"].includes(domain)) return;
  host.dataset.pixiSceneReady = "true";

  const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
  const compact = window.matchMedia?.("(max-width: 640px)")?.matches;
  const saveData = navigator.connection?.saveData === true;
  const palette = {
    mycology: { main: 0xbe7658, soft: 0xd69a78, faint: 0x9b9a8f },
    agronomy: { main: 0xb5d38b, soft: 0xc6df9c, faint: 0x91b77e },
    laboratory: { main: 0x78b8e8, soft: 0xa8d4eb, faint: 0x7399ad }
  }[domain];

  const originalHostPosition = host.style.position;
  const root = document.createElement("div");
  root.className = "cultureops-pixi-scene";
  root.setAttribute("aria-hidden", "true");
  Object.assign(root.style, {
    position: "absolute", inset: "0", zIndex: "2", overflow: "hidden",
    pointerEvents: "none", opacity: compact ? ".48" : ".64",
    contain: "strict"
  });
  host.style.position = "relative";
  host.insertBefore(root, host.firstChild);

  let app = null;
  let resizeObserver = null;
  let intersectionObserver = null;
  let stopped = false;
  let mounting = false;
  let inViewport = false;
  let width = 1, height = 1;
  let pulseNodes = [];
  let signalLayer = null;
  let tickTime = 0;
  let pixiPromise = null;

  const loadPixi = () => {
    if (!pixiPromise) {
      pixiPromise = import("https://cdn.jsdelivr.net/npm/pixi.js@8.17.1/dist/pixi.min.mjs")
        .catch(error => { pixiPromise = null; throw error; });
    }
    return pixiPromise;
  };

  function drawPath(graphics, points, scaleX, scaleY, alpha = .45, strokeWidth = 1.1) {
    if (points.length < 2) return;
    graphics.moveTo(points[0][0] * scaleX, points[0][1] * scaleY);
    for (let i = 1; i < points.length; i++) {
      graphics.lineTo(points[i][0] * scaleX, points[i][1] * scaleY);
    }
    graphics.stroke({ color: palette.main, width: strokeWidth, alpha });
  }

  function buildScene(PIXI) {
    app.stage.removeChildren().forEach(child => child.destroy({ children: true }));
    const scene = new PIXI.Container();
    const structure = new PIXI.Graphics();
    const signals = new PIXI.Graphics();
    scene.addChild(structure, signals);
    app.stage.addChild(scene);
    signalLayer = signals;
    pulseNodes = [];

    width = Math.max(1, root.clientWidth);
    height = Math.max(1, root.clientHeight);
    const sx = width / 260, sy = height / 200;
    const point = (x, y) => ({ x: x * sx, y: y * sy, phase: (x * 13 + y * 7) * .071 });

    if (domain === "mycology") {
      // Abstract hyphal topology: branching filaments and anastomosis-like bridges.
      const paths = [
        [[8,34],[44,48],[76,69],[112,91],[146,112],[190,139],[250,162]],
        [[12,164],[50,145],[82,124],[116,103],[148,80],[184,55],[248,28]],
        [[55,8],[66,40],[88,68],[116,103],[140,133],[164,169],[190,194]],
        [[205,5],[190,38],[169,66],[148,80],[119,110],[96,143],[70,190]],
        [[5,102],[40,102],[76,98],[116,103],[153,101],[196,92],[255,91]],
        [[34,190],[61,161],[78,124],[82,91],[76,69],[66,40]],
        [[248,190],[214,163],[190,139],[184,110],[184,55]]
      ];
      paths.forEach((path, i) => drawPath(structure, path, sx, sy, i < 3 ? .43 : .25, i < 3 ? 1.35 : .8));
      [[76,69,116,103],[148,80,184,110],[82,124,116,103],[190,139,148,112],[66,40,88,68]].forEach(([x1,y1,x2,y2]) => {
        structure.moveTo(x1*sx,y1*sy).bezierCurveTo((x1+x2)*.5*sx,(y1-12)*sy,(x1+x2)*.5*sx,(y2+12)*sy,x2*sx,y2*sy)
          .stroke({ color: palette.soft, width: 1, alpha: .32 });
      });
      pulseNodes = [[76,69],[116,103],[148,80],[184,110],[82,124],[190,139],[66,40],[214,163]].map(([x,y]) => point(x,y));
    } else if (domain === "agronomy") {
      // Root/rhizosphere topology with a trunk, branching roots and water-flow nodes.
      const paths = [
        [[130,4],[130,40],[130,76],[130,110],[130,150],[130,196]],
        [[130,76],[104,88],[82,111],[60,137],[32,160],[8,174]],
        [[130,76],[158,90],[178,113],[202,134],[230,150],[254,164]],
        [[130,110],[106,128],[94,151],[80,177],[67,198]],
        [[130,110],[154,130],[168,153],[182,176],[198,197]],
        [[82,111],[64,104],[46,91],[28,78]],
        [[178,113],[198,102],[218,86],[244,74]],
        [[104,88],[94,62],[78,43],[60,28]],
        [[158,90],[170,64],[190,44],[211,27]]
      ];
      paths.forEach((path, i) => drawPath(structure, path, sx, sy, i === 0 ? .5 : .31, i === 0 ? 1.55 : .95));
      [[130,76],[130,110],[82,111],[178,113],[94,151],[168,153],[46,91],[218,86]].forEach(([x,y]) => {
        structure.circle(x*sx,y*sy,2.2).fill({ color: palette.soft, alpha: .58 });
      });
      pulseNodes = [[130,40],[130,76],[130,110],[94,151],[168,153],[60,137],[202,134],[78,43],[190,44]].map(([x,y]) => point(x,y));
    } else {
      // Instrumentation topology: calibrated rings, orbital paths and process conduits.
      const cx = 130*sx, cy = 100*sy;
      [28,48,72].forEach((r, i) => {
        structure.circle(cx,cy,r*Math.min(sx,sy)).stroke({
          color: i === 1 ? palette.main : palette.soft,
          width: i === 1 ? 1.25 : .8,
          alpha: i === 1 ? .42 : .22
        });
      });
      [[130,8,130,48],[130,152,130,192],[38,100,82,100],[178,100,222,100],
       [65,35,96,66],[164,134,196,165],[194,34,165,65],[95,135,64,166]].forEach(([x1,y1,x2,y2],i) => {
        structure.moveTo(x1*sx,y1*sy).lineTo(x2*sx,y2*sy).stroke({
          color: palette.main, width: 1, alpha: i%2 ? .24 : .42
        });
      });
      [[130,28],[178,100],[130,172],[82,100],[96,66],[165,65],[164,134],[95,135]].forEach(([x,y]) => {
        structure.circle(x*sx,y*sy,3.1).stroke({ color: palette.soft, width: 1, alpha: .62 });
      });
      pulseNodes = [[130,28],[178,100],[130,172],[82,100],[96,66],[165,65],[164,134],[95,135]].map(([x,y]) => point(x,y));
    }
    return signals;
  }

  async function mount() {
    if (stopped || reduced || saveData || mounting || app || !root.isConnected) return;
    mounting = true;
    try {
      const PIXI = await loadPixi();
      if (stopped || !root.isConnected) return;
      const bounds = root.getBoundingClientRect();
      if (bounds.width < 2 || bounds.height < 2) return;
      app = new PIXI.Application();
      await app.init({
        width: Math.round(bounds.width),
        height: Math.round(bounds.height),
        backgroundAlpha: 0,
        antialias: true,
        autoDensity: true,
        resolution: Math.min(window.devicePixelRatio || 1, compact ? 1 : 1.25),
        autoStart: false,
        preference: "webgl"
      });
      if (stopped || !root.isConnected) { app.destroy(true, { children:true }); app = null; return; }
      app.canvas.setAttribute("aria-hidden", "true");
      Object.assign(app.canvas.style, { display: "block", width: "100%", height: "100%" });
      root.appendChild(app.canvas);
      buildScene(PIXI);
      app.ticker.maxFPS = compact ? 20 : 30;
      app.ticker.add(ticker => {
        tickTime += ticker.deltaTime * .018;
        if (!signalLayer) return;
        signalLayer.clear();
        pulseNodes.forEach((node, index) => {
          const pulse = .55 + (Math.sin(tickTime + node.phase) + 1) * .19;
          const radius = (compact ? 1.4 : 1.8) + pulse * .9;
          signalLayer.circle(node.x,node.y,radius).fill({ color: index % 3 === 0 ? palette.soft : palette.main, alpha: pulse });
        });
      });
      resizeObserver = new ResizeObserver(() => {
        if (!app || stopped) return;
        const rect = root.getBoundingClientRect();
        if (rect.width < 2 || rect.height < 2) return;
        app.renderer.resize(Math.round(rect.width), Math.round(rect.height));
        buildScene(PIXI);
      });
      resizeObserver.observe(root);
      if (!document.hidden && inViewport) app.ticker.start();
      else app.ticker.stop();
    } catch (error) {
      // Keep the original SVG/CSS illustration and tsParticles layer intact.
      console.info("CultureOps: scène PixiJS indisponible; rendu de secours conservé.", error);
      cleanup();
    } finally {
      mounting = false;
    }
  }

  const onVisibility = () => {
    if (!app) return;
    if (document.hidden || !inViewport) app.ticker.stop();
    else app.ticker.start();
  };
  document.addEventListener("visibilitychange", onVisibility);
  const cleanup = () => {
    if (stopped) return;
    stopped = true;
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("pagehide", cleanup);
    intersectionObserver?.disconnect();
    resizeObserver?.disconnect();
    if (app) { try { app.destroy(true, { children:true }); } catch (_) {} app = null; }
    signalLayer = null;
    root.remove();
    if (originalHostPosition) host.style.position = originalHostPosition;
    else host.style.removeProperty("position");
  };
  window.addEventListener("pagehide", cleanup, { once: true });

  if (reduced || saveData) {
    cleanup();
    return;
  }
  if ("IntersectionObserver" in window) {
    intersectionObserver = new IntersectionObserver(entries => {
      inViewport = entries.some(entry => entry.isIntersecting);
      if (inViewport) {
        if (!app) void mount();
        else if (!document.hidden) app.ticker.start();
      } else if (app) {
        app.ticker.stop();
      }
    }, { rootMargin: "100px" });
    intersectionObserver.observe(host);
  } else {
    inViewport = true;
    void mount();
  }
})();
