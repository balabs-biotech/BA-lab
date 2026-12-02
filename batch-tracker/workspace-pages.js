/* BA Labs CultureOps — horizontal, page-based workspace navigation.
   Existing cards and form nodes are moved, never cloned, so their event handlers,
   IDs, data state and Supabase bindings remain intact. */
(() => {
  "use strict";
  const main = document.querySelector("#main.container");
  const nav = document.getElementById("sectionNavigation");
  if (!main || !nav || main.dataset.pageNavigation === "ready") return;
  const cards = {
    overview: document.getElementById("overviewCard"),
    cultures: document.getElementById("trackerCard"),
    plants: document.getElementById("plantCard"),
    production: document.getElementById("batchCard"),
    observations: document.getElementById("measurementCard"),
    analytics: document.getElementById("statisticsCard")
  };
  if (Object.values(cards).some(card => !card)) return;
  main.dataset.pageNavigation = "ready";
  // Adapted from the Vengeance UI Spotlight Navbar pattern using native pointer events and CSS.
  if (!nav.dataset.spotlightBound) {
    nav.dataset.spotlightBound = "true";
    nav.addEventListener("pointermove", event => {
      if (event.pointerType !== "mouse") return;
      const link = event.target.closest("a");
      if (!link || !nav.contains(link)) return;
      const rect = link.getBoundingClientRect();
      link.style.setProperty("--nav-spotlight-x", (event.clientX - rect.left) + "px");
      link.style.setProperty("--nav-spotlight-y", (event.clientY - rect.top) + "px");
    });
    nav.addEventListener("pointerout", event => {
      const link = event.target.closest("a");
      if (!link || link.contains(event.relatedTarget)) return;
      link.style.removeProperty("--nav-spotlight-x");
      link.style.removeProperty("--nav-spotlight-y");
    });
  }

  const domain = document.body.dataset.domain || "laboratory";
  const sectorNames = { mycology:"MYCOLOGIE", agronomy:"GREENTECH", laboratory:"LABORATOIRE" };
  const toolbarStatus = main.querySelector(".toolbar-status");
  if (toolbarStatus && !toolbarStatus.querySelector(".workspace-sector-badge")) {
    const sectorBadge = document.createElement("span");
    sectorBadge.className = "workspace-sector-badge";
    sectorBadge.textContent = sectorNames[domain] || "LABORATORY";
    sectorBadge.setAttribute("aria-label", "Univers actif : " + sectorBadge.textContent);
    toolbarStatus.appendChild(sectorBadge);
  }
  if (domain !== "agronomy") {
    cards.plants.hidden = true;
    cards.plants.setAttribute("aria-hidden", "true");
  }

  // Every page/sector gets its own documentary photograph; no hero asset is shared.
  const heroCovers = {
    mycology: {
      overview:"../../ecosystem/assets/cultureops-myco-overview.jpg",
      cultures:"../../ecosystem/assets/cultureops-myco-cultures.jpg",
      production:"../../ecosystem/assets/cultureops-myco-production.jpg",
      observations:"../../ecosystem/assets/cultureops-myco-observations.jpg",
      analytics:"../../ecosystem/assets/cultureops-myco-analytics.jpg"
    },
    agronomy: {
      overview:"../../ecosystem/assets/cultureops-greentech-overview.jpg",
      cultures:"../../ecosystem/assets/cultureops-greentech-cultures.jpg",
      production:"../../ecosystem/assets/cultureops-greentech-production.jpg",
      observations:"../../ecosystem/assets/cultureops-greentech-observations.jpg",
      analytics:"../../ecosystem/assets/cultureops-greentech-analytics.jpg"
    },
    laboratory: {
      overview:"../../ecosystem/assets/cultureops-lab-overview.jpg",
      cultures:"../../ecosystem/assets/cultureops-lab-cultures.jpg",
      production:"../../ecosystem/assets/cultureops-lab-production.jpg",
      observations:"../../ecosystem/assets/cultureops-lab-observations.jpg",
      analytics:"../../ecosystem/assets/cultureops-lab-analytics.jpg"
    }
  };
  const sectorCovers = heroCovers[domain] || heroCovers.laboratory;
  const pageDefinitions = [
    { id:"overview", title:"Vue générale", eyebrow:"01 / PILOTAGE", description:"L’essentiel de votre activité biologique, au même endroit.", cover:sectorCovers.overview, nodes:["overview"] },
    { id:"cultures", title:"Cultures", eyebrow:"02 / CULTURES", description:domain === "mycology" ? "Souches fongiques, générations et filiation biologique." : domain === "agronomy" ? "Cultures végétales, variétés, substrats et conditions de serre." : "Cultures de laboratoire, matières biologiques et protocoles expérimentaux.", cover:sectorCovers.cultures, nodes:domain === "agronomy" ? ["cultures","plants"] : ["cultures"] },
    { id:"production", title:"Production & lots", eyebrow:"03 / PRODUCTION", description:"Suivez les étapes, les mouvements, les quantités et la qualité.", cover:sectorCovers.production, nodes:["production"] },
    { id:"observations", title:"Observations", eyebrow:"04 / MESURES", description:"Consignez les mesures, les observations et leur historique.", cover:sectorCovers.observations, nodes:["observations"] },
    { id:"analytics", title:"Analyses & statistiques", eyebrow:"05 / ANALYSE", description:"Prenez du recul sur vos données et vos indicateurs.", cover:sectorCovers.analytics, nodes:["analytics"] }
  ];
  // Spatial map: Production is the operational hub; the other four views are
  // explicit neighbouring spaces. No page target or underlying data node changes.
  const spatialNeighbors = {
    overview: { down:"production" },
    cultures: { right:"production" },
    production: { up:"overview", left:"cultures", right:"observations", down:"analytics" },
    observations: { left:"production" },
    analytics: { up:"production" }
  };
  const pageRoot = document.createElement("div");
  pageRoot.className = "workspace-pages";
  pageRoot.id = "workspacePages";
  pageRoot.setAttribute("aria-label", "Pages de l’espace de travail");

  const makeBrandMark = () => `<span class="workspace-page-brand" aria-hidden="true"><svg viewBox="0 0 48 48" focusable="false"><path d="M24 42V27M24 27C18 25 12 20 7 9M24 27C30 25 36 20 41 9M24 27C17 25 10 27 5 35M24 27C31 25 38 27 43 35" fill="none" stroke="currentColor" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M24 27 24 7" fill="none" stroke="currentColor" stroke-width="4.5" stroke-linecap="round"/></svg></span>`;
  const viewCompositionRules = {
    cultures: { label:"Registre et inspecteur des cultures", selectors:[".culture-catalog"] },
    plants: { label:"Registre des cultures végétales", selectors:[".overview-section-heading","#plantCultureList"] },
    production: { label:"Registre et comparaison des lots", selectors:["h3","#batchList",".batch-compare-panel"] },
    observations: { label:"Passerelle et historique des observations", selectors:["#balJsonImportPanel",".measurement-history-heading","#measurementHistory",".observation-details"] },
    analytics: { label:"Filtres et synthèse analytique", selectors:[".statistics-filters","#statisticsStatus","#statisticsSummary"] }
  };
  function composeWorkspaceView(card, pageId) {
    const rule = viewCompositionRules[pageId];
    if (!rule || card.dataset.viewComposition === "ready") return;
    const mainPane = document.createElement("div");
    mainPane.className = "workspace-view-main";
    const inspector = document.createElement("aside");
    inspector.className = "workspace-view-inspector";
    inspector.setAttribute("aria-label", rule.label);
    const headerDescription = [...card.children].find(node => node.classList.contains("muted"));
    const headerNodes = new Set([...card.children].filter(node =>
      node.classList.contains("section-kicker") || node.classList.contains("entry-intro") ||
      node.tagName === "H2" || node === headerDescription
    ));
    [...card.children].filter(node => !headerNodes.has(node)).forEach(node => {
      const isInspector = rule.selectors.some(selector => selector === "h3" ? node.matches("h3") : node.matches(selector) || node.querySelector(selector));
      (isInspector ? inspector : mainPane).appendChild(node);
    });
    card.append(mainPane, inspector);
    card.classList.add("workspace-view-composed");
    card.dataset.viewComposition = "ready";
  }
  const pageNodes = new Map();
  pageDefinitions.forEach(def => {
    const page = document.createElement("section");
    page.className = "workspace-page";
    page.id = `page-${def.id}`;
    page.dataset.page = def.id;
    page.hidden = true;
    page.setAttribute("role", "tabpanel");
    page.setAttribute("aria-labelledby", "tab-" + def.id);
    page.setAttribute("tabindex", "-1");
    const hero = document.createElement("header");
    hero.className = "workspace-page-hero";
    hero.dataset.page = def.id;
    const coverUrl = new URL(def.cover, document.baseURI).href;
    hero.style.setProperty("--workspace-page-cover", `url("${coverUrl}")`);
    hero.innerHTML = `<div class="workspace-page-hero-copy"><span class="workspace-page-eyebrow">${def.eyebrow}</span><h2>${def.title}</h2><p>${def.description}</p></div>${makeBrandMark()}<span class="workspace-page-index">${String(pageDefinitions.indexOf(def)+1).padStart(2,"0")} <i>/ 05</i></span>`;
    const content = document.createElement("div");
    content.className = "workspace-page-content";
    def.nodes.forEach(key => {
      const node = cards[key];
      pageNodes.set(key, page);
      if (key !== "overview") composeWorkspaceView(node, key === "plants" ? "plants" : def.id);
      content.appendChild(node);
    });
    const controls = document.createElement("footer");
    controls.className = "workspace-page-controls workspace-spatial-controls";
    controls.setAttribute("aria-label", "Navigation spatiale");
    const position = document.createElement("span");
    position.className = "workspace-page-count";
    position.textContent = "ESPACE " + String(pageDefinitions.indexOf(def)+1).padStart(2,"0") + " / 05";
    const controlLabel = document.createElement("span");
    controlLabel.className = "workspace-spatial-label";
    controlLabel.textContent = "NAVIGATION";
    const pad = document.createElement("div");
    pad.className = "workspace-direction-pad";
    pad.setAttribute("role", "group");
    pad.setAttribute("aria-label", "Espaces voisins");
    const directionGlyphs = { up:"↑", left:"←", right:"→", down:"↓" };
    for (const direction of ["up","left","right","down"]) {
      const targetId = spatialNeighbors[def.id]?.[direction];
      if (!targetId) continue;
      const targetDef = pageDefinitions.find(item => item.id === targetId);
      const button = document.createElement("button");
      button.type = "button";
      button.className = "workspace-direction-button";
      button.dataset.spatialTarget = targetId;
      button.dataset.spatialDirection = direction;
      button.setAttribute("aria-label", "Aller à " + targetDef.title);
      button.title = targetDef.title;
      button.textContent = directionGlyphs[direction];
      pad.appendChild(button);
    }
    controls.append(position, controlLabel, pad);
    page.append(hero, content, controls);
    pageRoot.appendChild(page);
  });

  const authCard = document.getElementById("authCard");
  const resultCard = document.getElementById("resultCard");
  const insertionPoint = authCard || main.querySelector(".app-hero");
  insertionPoint?.after(pageRoot);
  if (resultCard && resultCard.parentElement === main) pageRoot.after(resultCard);

  nav.replaceChildren();
  nav.setAttribute("role", "tablist");
  nav.setAttribute("aria-label", "Pages de CultureOps");
  pageDefinitions.forEach((def, index) => {
    const link = document.createElement("a");
    link.href = `#page-${def.id}`;
    link.dataset.pageTarget = def.id;
    link.id = "tab-" + def.id;
    link.setAttribute("role", "tab");
    link.setAttribute("aria-controls", `page-${def.id}`);
    link.innerHTML = `<span class="nav-number">${String(index+1).padStart(2,"0")}</span><span class="nav-label">${def.id === "production" ? "Production" : def.id === "analytics" ? "Analyses" : def.title}</span>`;
    nav.appendChild(link);
  });

  let activeIndex = 0;
  const pages = [...pageRoot.querySelectorAll(".workspace-page")];
  const links = [...nav.querySelectorAll("[data-page-target]")];
  const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
  const isAuthenticated = () => document.body.classList.contains("workspace-authenticated");

  function showPage(index, options = {}) {
    const next = Math.max(0, Math.min(pages.length - 1, index));
    const direction = options.direction || (next >= activeIndex ? "right" : "left");
    const vectors = {
      left: { exitX:"12px", exitY:"0px", enterX:"-14px", enterY:"0px" },
      right: { exitX:"-12px", exitY:"0px", enterX:"14px", enterY:"0px" },
      up: { exitX:"0px", exitY:"12px", enterX:"0px", enterY:"-14px" },
      down: { exitX:"0px", exitY:"-12px", enterX:"0px", enterY:"14px" }
    };
    const vector = vectors[direction] || vectors.right;
    document.documentElement.dataset.cultureopsDirection = direction;
    document.documentElement.style.setProperty("--cultureops-exit-x", vector.exitX);
    document.documentElement.style.setProperty("--cultureops-exit-y", vector.exitY);
    document.documentElement.style.setProperty("--cultureops-enter-x", vector.enterX);
    document.documentElement.style.setProperty("--cultureops-enter-y", vector.enterY);
    // Keyboard navigation is immediate; spatial motion is reserved for pointer/touch commands.
    if (!options.skipViewTransition && !options.keyboard && typeof document.startViewTransition === "function" && !reduceMotion) {
      const transitionOptions = { ...options, direction, skipViewTransition: true };
      document.startViewTransition(() => showPage(next, transitionOptions));
      return;
    }
    activeIndex = next;
    pages.forEach((page, i) => {
      page.hidden = i !== next;
      page.classList.toggle("is-active", i === next);
      page.setAttribute("aria-hidden", String(i !== next));
    });
    links.forEach((link, i) => {
      if (i === next) { link.setAttribute("aria-current","page"); link.setAttribute("aria-selected","true"); link.setAttribute("tabindex","0"); }
      else { link.removeAttribute("aria-current"); link.setAttribute("aria-selected","false"); link.setAttribute("tabindex","-1"); }
    });
    pageRoot.dataset.activePage = pageDefinitions[next].id;
    const activeLink = links[next];
    if (activeLink) {
      const navBox = nav.getBoundingClientRect();
      const linkBox = activeLink.getBoundingClientRect();
      if (linkBox.left < navBox.left || linkBox.right > navBox.right) {
        nav.scrollTo({ left: activeLink.offsetLeft - nav.offsetLeft - (nav.clientWidth - activeLink.clientWidth) / 2, behavior: reduceMotion ? "auto" : "smooth" });
      }
    }
    pageRoot.querySelectorAll(".workspace-page-count").forEach(node => {
      node.textContent = `ESPACE ${String(next+1).padStart(2,"0")} / 05`;
    });
    const prev = pages[next].querySelector(".workspace-page-prev");
    const forward = pages[next].querySelector(".workspace-page-next");
    if (prev) prev.disabled = next === 0;
    if (forward) forward.disabled = next === pages.length - 1;
    if (options.updateHash !== false && isAuthenticated()) {
      const hash = `#page-${pageDefinitions[next].id}`;
      if (location.hash !== hash) history.replaceState(null, "", hash);
    }
    if (options.focus) pages[next].querySelector(".workspace-page-hero h2")?.focus?.();
    // Keep the workspace viewport stable between page changes. Scrolling the
    // document back to the tab bar on every click made the interface feel like
    // navigating between website sections rather than switching app views.
    if (options.scroll === true) {
      const top = nav.getBoundingClientRect().top + window.scrollY;
      window.scrollTo({ top: Math.max(0, top - 12), behavior: reduceMotion ? "auto" : "smooth" });
    }
  }

  nav.addEventListener("click", event => {
    const link = event.target.closest("[data-page-target]");
    if (!link) return;
    event.preventDefault();
    showPage(pageDefinitions.findIndex(def => def.id === link.dataset.pageTarget));
  });
  // Tabs follow the expected keyboard model: arrows move and activate, while
  // Home/End jump to the first/last page. Stop the legacy focus-only handler.
  nav.addEventListener("keydown", event => {
    const current = event.target.closest("[data-page-target]");
    if (!current) return;
    const rtl = getComputedStyle(nav).direction === "rtl";
    let next = null;
    if (event.key === "Home") next = 0;
    else if (event.key === "End") next = links.length - 1;
    else if (event.key === "ArrowRight") next = activeIndex + (rtl ? -1 : 1);
    else if (event.key === "ArrowLeft") next = activeIndex + (rtl ? 1 : -1);
    if (next === null) return;
    event.preventDefault();
    event.stopPropagation();
    showPage(next, { scroll:false });
    links[activeIndex]?.focus();
  });
  pageRoot.addEventListener("click", event => {
    const spatialButton = event.target.closest("[data-spatial-target]");
    if (spatialButton) {
      const next = pageDefinitions.findIndex(def => def.id === spatialButton.dataset.spatialTarget);
      if (next >= 0) showPage(next, { direction:spatialButton.dataset.spatialDirection, scroll:false });
      return;
    }
    const button = event.target.closest("[data-page-step]");
    if (!button || button.disabled) return;
    showPage(activeIndex + Number(button.dataset.pageStep));
  });
  window.addEventListener("popstate", () => {
    const index = pageDefinitions.findIndex(def => `#page-${def.id}` === location.hash);
    if (index >= 0) showPage(index, { updateHash:false, scroll:false });
  });

  // Touch swipes are accepted only on the page header/footer, so vertical
  // document scrolling and all form/chart gestures remain native.
  let touchStart = null;
  pageRoot.addEventListener("pointerdown", event => {
    if (event.pointerType !== "touch" && event.pointerType !== "pen") return;
    if (!event.target.closest(".workspace-page-hero,.workspace-page-controls")) return;
    if (event.target.closest("button,a,input,textarea,select,[contenteditable=true]")) return;
    touchStart = { x:event.clientX, y:event.clientY, id:event.pointerId };
  }, { passive:true });
  pageRoot.addEventListener("pointerup", event => {
    if (!touchStart || touchStart.id !== event.pointerId) return;
    const dx = event.clientX - touchStart.x;
    const dy = event.clientY - touchStart.y;
    touchStart = null;
    if (Math.max(Math.abs(dx),Math.abs(dy)) < 64) return;
    let direction;
    if (Math.abs(dx) > Math.abs(dy) * 1.25) {
      const rtl = getComputedStyle(pageRoot).direction === "rtl";
      direction = (dx < 0) !== rtl ? "right" : "left";
    } else if (Math.abs(dy) > Math.abs(dx) * 1.25) {
      direction = dy < 0 ? "down" : "up";
    } else return;
    const targetId = spatialNeighbors[pageDefinitions[activeIndex].id]?.[direction];
    const next = pageDefinitions.findIndex(def => def.id === targetId);
    if (next >= 0) showPage(next, { direction, scroll:false });
  }, { passive:true });
  pageRoot.addEventListener("pointercancel", () => { touchStart = null; }, { passive:true });

  document.addEventListener("keydown", event => {
    if (!isAuthenticated() || !(event.target instanceof Element)) return;
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.target.closest("input,textarea,select,[contenteditable=true],button,a")) return;
    const direction = { ArrowUp:"up", ArrowDown:"down", ArrowLeft:"left", ArrowRight:"right" }[event.key];
    if (!direction) return;
    const targetId = spatialNeighbors[pageDefinitions[activeIndex].id]?.[direction];
    const next = pageDefinitions.findIndex(def => def.id === targetId);
    if (next < 0) return;
    event.preventDefault();
    showPage(next, { direction, keyboard:true, scroll:false });
  });

  const reveal = () => {
    if (!isAuthenticated()) return;
    const requested = pageDefinitions.findIndex(def => `#page-${def.id}` === location.hash);
    showPage(requested >= 0 ? requested : activeIndex, { updateHash: !location.hash.startsWith("#page-"), scroll:false });
  };
  const observer = new MutationObserver(reveal);
  observer.observe(document.body, { attributes:true, attributeFilter:["class"] });
  observer.observe(nav, { attributes:true, attributeFilter:["hidden"] });
  reveal();
})();