(() => {
  "use strict";

  const root = document.getElementById("workspace-root");
  const domain = document.body.dataset.domain;
  const version = "20261129-shared-workspace-loader-1";
  const domains = {
    mycology: {
      modules: [
        ["mycology-lineage-visuals.js?v=20261117-pixi-graph-controls-159", "BA Labs: liste de filiation disponible sans graphe PixiJS."],
        ["mycology-activity-timeline.js?v=20261117-mycology-activity-163", "BA Labs: historique textuel disponible sans chronologie PixiJS."],
        ["smart-entry.js?v=20261029-assisted-entry-1", "Le module de saisie assistée n’a pas pu être chargé.", true],
      ],
    },
    agronomy: {
      modules: [
        ["environmental-data.js?v=20261027-sentinel-fallback-fix-1", "Le module de contexte environnemental n’a pas pu être chargé.", true],
      ],
      afterModules: [
        ["greentech-climate-signature.js?v=20261117-climate-signature-162", "BA Labs: synthèse graphique météo optionnelle indisponible."],
      ],
    },
    laboratory: {
      modules: [
        ["laboratory-process-visuals.js?v=20261117-lab-process-map-161", "BA Labs: schéma de procédé optionnel indisponible."],
        ["smart-entry.js?v=20261029-assisted-entry-1", "Le module de saisie assistée n’a pas pu être chargé.", true],
      ],
    },
  };

  const fail = (message) => {
    if (root) root.innerHTML = `<main class="container"><p role="alert">${message}</p></main>`;
  };
  const appendScript = (src, onerror, waitForLoad = false) => new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = src;
    script.onload = () => resolve(true);
    script.onerror = () => {
      if (onerror) console[onerror[1] ? "error" : "info"](onerror[0]);
      if (waitForLoad) reject(new Error(onerror?.[0] || "Script unavailable"));
      else resolve(false);
    };
    document.body.appendChild(script);
  });

  if (!root || !domains[domain]) {
    fail("Espace CultureOps inconnu. Revenez au sélecteur des espaces.");
    return;
  }
  window.BA_LABS_DOMAIN = domain;
  if (!window.supabase || typeof window.supabase.createClient !== "function") {
    root.innerHTML = "<main class='container'><section class='card' role='alert'><h1>Service de données indisponible</h1><p>La bibliothèque Supabase n’a pas pu être chargée. Vérifiez la connexion puis rechargez la page.</p></section></main>";
    return;
  }

  const config = domains[domain];
  const loadOptional = (file, message, isError = false) => appendScript(`../${file}`, message ? [message, isError] : null);
  Promise.resolve()
    .then(async () => {
      const response = await fetch(`../workspace.html?v=${version}`);
      if (!response.ok) throw new Error("Impossible de charger l’interface commune.");
      root.innerHTML = await response.text();
      loadOptional("workspace-visuals.js?v=20261117-sector-interaction-160", "BA Labs: effets visuels optionnels indisponibles.");
      loadOptional("workspace-interactions.js?v=20261116-origin-reactive-1", "BA Labs: interactions réactives désactivées.");
      await appendScript("../i18n.js?v=20261126-bal-json-i18n-1", ["Le module de langues n’a pas pu être chargé. Rechargez la page.", true], true);
      await appendScript("../tracker.js?v=20261127-domain-inheritance-2", ["Le moteur de CultureOps n’a pas pu être chargé. Rechargez la page.", true], true);
      let prerequisitesLoaded = true;
      for (const [file, message, critical] of config.modules || []) {
        if (domain === "agronomy" && file.startsWith("environmental-data")) {
          prerequisitesLoaded = await appendScript(`../${file}`, [message, critical]);
        } else {
          loadOptional(file, message, critical);
        }
      }
      if (prerequisitesLoaded) {
        for (const [file, message] of config.afterModules || []) loadOptional(file, message);
      }
      loadOptional("bal-json-import.js?v=20261128-bal-json-schema-13", "La passerelle BAL-JSON n’a pas pu être chargée.");
    })
    .catch(error => {
      console.error("CultureOps workspace bootstrap:", error);
      fail(error.message || "L’interface n’a pas pu être chargée. Vérifiez la connexion puis rechargez la page.");
    });
})();
