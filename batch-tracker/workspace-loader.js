/* CultureOps workspace bootstrap. Shared entry point for all three domains. */
(() => {
  "use strict";

  const root = document.getElementById("workspace-root");
  const domain = document.body.dataset.domain;
  const messages = {
    unavailable: "Le service de données est indisponible. Vérifiez la connexion puis rechargez la page.",
    workspace: "L’interface n’a pas pu être chargée. Vérifiez la connexion puis rechargez la page.",
    language: "Le module de langues n’a pas pu être chargé. Rechargez la page.",
    engine: "Le moteur de CultureOps n’a pas pu être chargé. Rechargez la page."
  };
  const domainModules = {
    mycology: [
      ["mycology-lineage-visuals.js?v=20261117-pixi-graph-controls-159", "BA Labs: liste de filiation disponible sans graphe PixiJS.", true],
      ["mycology-activity-timeline.js?v=20261117-mycology-activity-163", "BA Labs: historique textuel disponible sans chronologie PixiJS.", true],
      ["smart-entry.js?v=20261029-assisted-entry-1", "Le module de saisie assistée n’a pas pu être chargé.", false]
    ],
    agronomy: [
      ["environmental-data.js?v=20261027-sentinel-fallback-fix-1", "Le module de contexte environnemental n’a pas pu être chargé.", false]
    ],
    laboratory: [
      ["laboratory-process-visuals.js?v=20261117-lab-process-map-161", "BA Labs: schéma de procédé optionnel indisponible.", true],
      ["smart-entry.js?v=20261029-assisted-entry-1", "Le module de saisie assistée n’a pas pu être chargé.", false]
    ]
  };

  function showError(message) {
    root.innerHTML = "<main class='container'><section class='card' role='alert'><h1>CultureOps</h1><p>" +
      message + "</p></section></main>";
  }

  function loadScript(src, { optional = false, errorMessage = "" } = {}) {
    return new Promise((resolve, reject) => {
      const script = document.createElement("script");
      script.src = src;
      script.onload = resolve;
      script.onerror = () => {
        if (optional) {
          console.info(errorMessage || "Module optionnel indisponible : " + src);
          resolve();
        } else {
          reject(new Error(errorMessage || "Script unavailable: " + src));
        }
      };
      document.body.appendChild(script);
    });
  }

  async function boot() {
    if (!window.supabase || typeof window.supabase.createClient !== "function") {
      showError(messages.unavailable);
      return;
    }

    window.BA_LABS_DOMAIN = domain;
    try {
      const response = await fetch("../workspace.html?v=20261127-legacy-domain-admin-7");
      if (!response.ok) throw new Error("workspace_unavailable");
      root.innerHTML = await response.text();

      await Promise.all([
        loadScript("../workspace-visuals.js?v=20261117-sector-interaction-160", { optional: true }),
        loadScript("../workspace-interactions.js?v=20261116-origin-reactive-1", { optional: true })
      ]);
      await loadScript("../i18n.js?v=20261126-bal-json-i18n-1", { errorMessage: messages.language });
      await loadScript("../tracker.js?v=20261127-domain-inheritance-2", { errorMessage: messages.engine });

      const modules = domainModules[domain];
      if (!modules) throw new Error("unknown_workspace_domain");
      for (const [src, errorMessage, optional] of modules) {
        await loadScript("../" + src, { optional, errorMessage });
        if (domain === "agronomy" && src.startsWith("environmental-data.js")) {
          await loadScript("../greentech-climate-signature.js?v=20261117-climate-signature-162", {
            optional: true,
            errorMessage: "BA Labs: synthèse graphique météo optionnelle indisponible."
          });
        }
      }

      await loadScript("../bal-json-import.js?v=20261128-bal-json-schema-13", {
        errorMessage: "La passerelle BAL-JSON n’a pas pu être chargée."
      });
    } catch (error) {
      console.error("CultureOps bootstrap failed:", error);
      const message = error.message === "workspace_unavailable" ? messages.workspace :
        error.message === "unknown_workspace_domain" ? "Espace CultureOps non reconnu." :
        error.message || messages.engine;
      showError(message);
    }
  }

  void boot();
})();
