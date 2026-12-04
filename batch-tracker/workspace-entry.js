/* BA Labs CultureOps — shared workspace entry point. */
(() => {
  "use strict";
  const root = document.getElementById("workspace-root");
  const domain = document.body.dataset.domain;
  const messages = {
    data: "<main class='container workspace-entry-state'><section class='card workspace-entry-error' role='alert'><h1>Service de données indisponible</h1><p>La bibliothèque Supabase n’a pas pu être chargée. Vérifiez la connexion puis rechargez la page.</p></section></main>",
    interface: "<main class='container workspace-entry-state'><section class='card workspace-entry-error' role='alert'><h1>Chargement interrompu</h1><p>L’interface n’a pas pu être chargée. Vérifiez la connexion puis rechargez la page.</p></section></main>",
    language: "<main class='container workspace-entry-state'><section class='card workspace-entry-error' role='alert'><h1>Chargement interrompu</h1><p>Le module de langues n’a pas pu être chargé. Rechargez la page.</p></section></main>",
    engine: "<main class='container workspace-entry-state'><p role='alert'>Le moteur de CultureOps n’a pas pu être chargé. Rechargez la page.</p></main>"
  };
  const showError = key => { root.innerHTML = messages[key]; };
  const load = (src, optionalMessage) => new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = src;
    script.onload = resolve;
    script.onerror = () => {
      if (optionalMessage) { console.info(optionalMessage); resolve(); }
      else reject(new Error("Script unavailable: " + src));
    };
    document.body.appendChild(script);
  });
  const optional = (src, message) => load(src, message);
  if (!window.supabase || typeof window.supabase.createClient !== "function") { showError("data"); return; }
  if (!["mycology", "agronomy", "laboratory"].includes(domain)) { showError("interface"); return; }
  window.BA_LABS_DOMAIN = domain;
  fetch("../workspace.html?v=20261130-cultureops-release-1")
    .then(response => {
      if (!response.ok) throw new Error("Impossible de charger l’interface commune.");
      return response.text();
    })
    .then(async markup => {
      root.innerHTML = markup;
      await optional("../workspace-pages.js?v=20261201-visual-experience-2-1", "BA Labs: navigation horizontale indisponible; modules conservés en affichage classique.");
      void optional("../workspace-visuals.js?v=20261201-laboratory-particles-3", "BA Labs: effets visuels optionnels indisponibles.")
        .then(() => optional("../cultureops-pixi-scenes.js?v=20261201-pixi-scenes-2", "BA Labs: scènes PixiJS optionnelles indisponibles; illustrations de secours conservées."));

      void optional("../workspace-interactions.js?v=20261126-module-keyboard-1", "BA Labs: interactions réactives désactivées.");
      try {
        await load("../i18n.js?v=20261126-bal-json-i18n-1");
      } catch (error) { showError("language"); return; }
      try {
        await load("../manual-write-outbox.js?v=20261202-manual-outbox-1");
        await load("../tracker.js?v=20261202-manual-outbox-1");
      } catch (error) { showError("engine"); return; }
      const bridge = () => optional("../bal-json-import.js?v=20261130-domain-admin-panel-2", "La passerelle BAL-JSON n’a pas pu être chargée.");
      if (domain === "mycology") {
        await Promise.all([
          optional("../mycology-lineage-visuals.js?v=20261129-pixi-lifecycle-37", "BA Labs: liste de filiation disponible sans graphe PixiJS."),
          optional("../mycology-activity-timeline.js?v=20261129-pixi-lifecycle-37", "BA Labs: historique textuel disponible sans chronologie PixiJS."),
          optional("../smart-entry.js?v=20261029-assisted-entry-1", "Le module de saisie assistée n’a pas pu être chargé."),
          bridge()
        ]);
      } else if (domain === "agronomy") {
        let environmentalLoaded = false;
        await Promise.all([
          load("../environmental-data.js?v=20261130-observations-page-layout-1")
            .then(() => { environmentalLoaded = true; })
            .catch(() => console.error("Le module de contexte environnemental n’a pas pu être chargé.")),
          bridge()
        ]);
        if (environmentalLoaded) {
          await optional("../greentech-climate-signature.js?v=20261117-climate-signature-162", "BA Labs: synthèse graphique météo optionnelle indisponible.");
        }
      } else {
        await Promise.all([
          optional("../laboratory-process-visuals.js?v=20261117-lab-process-map-161", "BA Labs: schéma de procédé optionnel indisponible."),
          optional("../smart-entry.js?v=20261029-assisted-entry-1", "Le module de saisie assistée n’a pas pu être chargé."),
          bridge()
        ]);
      }
    })
    .catch(error => { console.error("BA Labs CultureOps entry:", error); showError("interface"); });
})();
