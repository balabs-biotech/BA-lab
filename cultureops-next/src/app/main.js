import { filterCultures } from "../domain/cultures/culture-catalog.js";
import { createListCultures } from "../application/cultures/list-cultures.js";
import { createGetCultureDetail } from "../application/cultures/get-culture-detail.js";
import { filterBatches } from "../domain/batches/batch-catalog.js";
import { createListBatches } from "../application/batches/list-batches.js";
import { createGetBatchDetail } from "../application/batches/get-batch-detail.js";
import { filterExperimentCatalog, compareProtocolParameters, getExperimentDetail } from "../domain/experiments/experiment-catalog.js";
import { createListExperimentCatalog } from "../application/experiments/list-experiment-catalog.js";
import { createSupabaseExperimentCatalogRepository } from "../infrastructure/experiments/supabase-experiment-catalog-repository.js";
import { createSupabaseBatchRepository } from "../infrastructure/batches/supabase-batch-repository.js";
import { createCultureOpsAuthGateway } from "../infrastructure/auth/supabase-auth-gateway.js";
import { createSupabaseCultureCatalogRepository } from "../infrastructure/cultures/supabase-culture-catalog-repository.js";
import { createSupabaseClient } from "../infrastructure/supabase/client.js";

const root = document.querySelector("#app");
if (!root) throw new Error("CultureOps Next: application root #app is missing.");

const state = {
  view: "loading",
  session: null,
  organization: null,
  cultures: [],
  batches: [],
  batchQuery: "",
  batchStatus: "all",
  batchDetail: null,
  experimentCatalog: [], experimentQuery: "", experimentKind: "all", protocolDetailId: null, experimentDetailId: null,
  cultureDetail: null,
  query: "",
  materialState: "all",
  message: "",
  messageType: "info"
};

let authRevision = 0;
let authSubscription = null;
let authGateway;
let listCultures;
let getCultureDetail;
let listBatches;
let getBatchDetail;
let listExperimentCatalog;
let detailRevision = 0;

function escapeHtml(value) {
  return String(value ?? "").replace(/[&<>"']/g, char => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
  })[char]);
}

const materialStateLabels = {
  active: "Actif",
  archived: "Archivé",
  depleted: "Épuisé",
  discarded: "Écarté"
};

function formatMaterialState(value) {
  return materialStateLabels[value] ?? "État inconnu";
}

function formatDate(value) {
  if (!value) return "—";
  const date = new Date(value);
  return Number.isNaN(date.getTime())
    ? "—"
    : new Intl.DateTimeFormat("fr-FR", { dateStyle: "medium" }).format(date);
}

function renderLoading(message = "Vérification de la session…") {
  root.innerHTML = `
    <main class="loading-state" role="status" aria-live="polite">
      <span class="loader" aria-hidden="true"></span>
      <p>${escapeHtml(message)}</p>
    </main>`;
}

function renderAuth() {
  root.innerHTML = `
    <main class="auth-layout">
      <section class="auth-panel" aria-labelledby="auth-title">
        <a class="brand auth-brand" href="#" aria-label="BA Labs CultureOps">
          <span class="brand-mark">Y</span>
          <span><strong>BA LABS</strong><small>CULTURE OPS</small></span>
        </a>
        <p class="eyebrow">ESPACE BIOLOGIQUE · MYCOLOGY</p>
        <h1 id="auth-title">Accès à CultureOps</h1>
        <p class="auth-intro">Connectez-vous avec votre compte BA Labs. Votre espace organisationnel sera vérifié avant le chargement des données.</p>
        ${state.message ? `<p class="auth-message ${state.messageType}" role="status">${escapeHtml(state.message)}</p>` : ""}
        <form id="auth-form">
          <label for="auth-email">Adresse email</label>
          <input id="auth-email" name="email" type="email" autocomplete="email" required placeholder="vous@exemple.com">
          <label for="auth-password">Mot de passe</label>
          <input id="auth-password" name="password" type="password" autocomplete="current-password" required placeholder="Votre mot de passe">
          <div class="auth-actions">
            <button class="primary-button" type="submit" name="intent" value="signin">Se connecter</button>
            <button class="secondary-button" type="submit" name="intent" value="signup">Créer un compte</button>
          </div>
        </form>
        <p class="auth-footnote">Les accès aux données restent contrôlés par les politiques de sécurité Supabase de votre organisation.</p>
      </section>
      <aside class="auth-aside">
        <span class="auth-index">BA LABS / CULTURE OPS / 01</span>
        <div class="auth-orbit" aria-hidden="true"><span></span><span></span><span></span><i></i></div>
        <p>Observer. Documenter. Comprendre les systèmes vivants.</p>
      </aside>
    </main>`;

  root.querySelector("#auth-form")?.addEventListener("submit", async event => {
    event.preventDefault();
    const form = event.currentTarget;
    const email = form.elements.email.value.trim();
    const password = form.elements.password.value;
    const intent = event.submitter?.value ?? "signin";
    const buttons = [...form.querySelectorAll("button")];
    buttons.forEach(button => { button.disabled = true; });
    state.message = intent === "signup" ? "Création du compte…" : "Connexion…";
    state.messageType = "info";
    renderAuth();

    try {
      if (intent === "signup") {
        if (password.length < 6) throw new Error("Le mot de passe doit comporter au moins 6 caractères.");
        const result = await authGateway.signUp({
          email,
          password,
          emailRedirectTo: window.location.href
        });
        if (!result?.session) {
          state.message = "Compte créé. Vérifiez votre email de confirmation, puis connectez-vous.";
          state.messageType = "success";
          renderAuth();
          return;
        }
        return;
      }

      await authGateway.signIn({ email, password });
      // The Supabase auth listener owns the transition to the authenticated view.
    } catch (error) {
      state.message = error.message || "Authentification impossible.";
      state.messageType = "error";
      renderAuth();
    }
  });
}

function renderCatalog() {
  const visible = filterCultures(state.cultures, {
    query: state.query,
    materialState: state.materialState === "all" ? "" : state.materialState
  });

  root.innerHTML = `
    <div class="app-shell">
      <aside class="sidebar">
        <a class="brand" href="#" aria-label="BA Labs CultureOps">
          <span class="brand-mark">Y</span>
          <span><strong>BA LABS</strong><small>CULTURE OPS</small></span>
        </a>
        <div class="workspace-label">ESPACE DE TRAVAIL</div>
        <nav class="primary-nav" aria-label="Navigation principale">
          <a class="nav-item active" href="#cultures"><span class="nav-symbol">◈</span> Cultures <span class="nav-count">${state.cultures.length}</span></a>
          <a class="nav-item" href="#production" id="production-nav"><span class="nav-symbol">▤</span> Production</a>
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">⌁</span> Observations</span>
          <a class="nav-item" href="#protocoles" id="protocols-nav"><span class="nav-symbol">≋</span> Expériences & protocoles</a>
        </nav>
        <div class="sidebar-bottom">
          <span class="connection-dot"></span>
          <span>Connecté · ${escapeHtml(state.organization?.code ?? "BA-LABS")}</span>
          <small>${escapeHtml(state.session?.user?.email ?? "")}</small>
          <button class="signout-button" id="sign-out" type="button">Se déconnecter</button>
        </div>
      </aside>

      <main class="main-panel">
        <header class="topbar">
          <div class="breadcrumb">BA LABS <span>/</span> MYCOLOGY <span>/</span> CULTURES</div>
          <div class="topbar-right"><span class="sector-tag">MYCOLOGY</span><span class="avatar">BL</span></div>
        </header>

        <section class="page-content">
          <div class="page-heading">
            <div>
              <p class="eyebrow">COLLECTION BIOLOGIQUE <span>·</span> 01</p>
              <h1>Catalogue des cultures</h1>
              <p class="intro">Registre des cultures et de leurs matériels associés, dans votre organisation.</p>
            </div>
            <span class="live-stamp">DONNÉES SUPABASE · LECTURE SEULE</span>
          </div>

          <div class="summary-grid" aria-label="Résumé du catalogue">
            <article class="summary-card"><span class="summary-label">CULTURES RÉFÉRENCÉES</span><strong>${state.cultures.length.toString().padStart(2,"0")}</strong><span class="summary-note">Dans l'espace Mycology</span></article>
            <article class="summary-card"><span class="summary-label">MATÉRIELS ACTIFS</span><strong>${state.cultures.filter(c => c.materialState === "active").length.toString().padStart(2,"0")}</strong><span class="summary-note">Liés aux cultures visibles</span></article>
            <article class="summary-card"><span class="summary-label">MATÉRIELS ARCHIVÉS</span><strong>${state.cultures.filter(c => c.materialState === "archived").length.toString().padStart(2,"0")}</strong><span class="summary-note">Liés aux cultures visibles</span></article>
          </div>

          <section class="catalog-panel" aria-labelledby="catalog-title">
            <div class="catalog-header">
              <div><p class="eyebrow">REGISTRE</p><h2 id="catalog-title">Toutes les cultures</h2></div>
              <span class="result-count">${visible.length} résultat(s)</span>
            </div>
            <div class="filters">
              <label class="search-field"><span aria-hidden="true">⌕</span><input id="culture-search" type="search" placeholder="Rechercher un code, un type ou un matériel…" value="${escapeHtml(state.query)}" autocomplete="off"></label>
              <label class="filter-field"><span>ÉTAT DU MATÉRIEL</span><select id="material-state"><option value="all" ${state.materialState==="all"?"selected":""}>Tous</option><option value="active" ${state.materialState==="active"?"selected":""}>Actif</option><option value="archived" ${state.materialState==="archived"?"selected":""}>Archivé</option><option value="depleted" ${state.materialState==="depleted"?"selected":""}>Épuisé</option><option value="discarded" ${state.materialState==="discarded"?"selected":""}>Écarté</option></select></label>
            </div>
            <div class="table-wrap">
              <table>
                <thead><tr><th>CODE CULTURE</th><th>TYPE DE CULTURE</th><th>MATÉRIEL LIÉ</th><th>ÉTAT DU MATÉRIEL</th><th>GÉNÉRATION</th><th>CRÉATION</th></tr></thead>
                <tbody>
                  ${visible.length ? visible.map(c => `<tr><td class="code-cell"><button class="culture-open" type="button" data-culture-id="${escapeHtml(c.id)}" aria-label="Ouvrir la fiche ${escapeHtml(c.code)}">${escapeHtml(c.code)} <span aria-hidden="true">↗</span></button></td><td class="name-cell">${escapeHtml(c.cultureTypeLabel)}</td><td>${escapeHtml(c.materialCode)}</td><td><span class="status-pill status-${escapeHtml(c.materialState)}">${escapeHtml(formatMaterialState(c.materialState))}</span></td><td>${c.generation == null ? "—" : escapeHtml(c.generation)}</td><td class="date-cell">${escapeHtml(formatDate(c.createdAt))}</td></tr>`).join("") : '<tr><td colspan="6" class="empty-state">Aucune culture ne correspond à ces filtres.</td></tr>'}
                </tbody>
              </table>
            </div>
            <footer class="catalog-footer"><span>Lecture seule · aucune donnée modifiée.</span><span>Accès filtré par les politiques RLS Supabase.</span></footer>
          </section>
        </section>
      </main>
    </div>`;

  root.querySelector("#production-nav")?.addEventListener("click", event => { event.preventDefault(); void openProductionCatalog(); });
  root.querySelectorAll(".culture-open").forEach(button => {
    button.addEventListener("click", () => void openCultureDetail(button.dataset.cultureId));
  });
  root.querySelector("#culture-search")?.addEventListener("input", event => {
    state.query = event.currentTarget.value;
    const cursor = event.currentTarget.selectionStart;
    renderCatalog();
    const input = root.querySelector("#culture-search");
    input.focus();
    input.setSelectionRange(cursor, cursor);
  });
  root.querySelector("#material-state")?.addEventListener("change", event => {
    state.materialState = event.currentTarget.value;
    renderCatalog();
  });
  root.querySelector("#sign-out")?.addEventListener("click", async event => {
    event.currentTarget.disabled = true;
    try {
      await authGateway.signOut();
    } catch (error) {
      state.message = error.message || "Déconnexion impossible.";
      state.messageType = "error";
      event.currentTarget.disabled = false;
    }
  });
}


function renderCultureDetail() {
  const detail = state.cultureDetail;
  if (!detail) return renderCatalog();
  const culture = detail.culture;
  const activityLabels = { event: "Événement", observation: "Observation", measurement: "Mesure" };
  const activityIcons = { event: "↗", observation: "◉", measurement: "⌁" };
  const activityMarkup = detail.activity.length
    ? detail.activity.map(item => {
        const value = item.value ? `<p class="activity-value">${escapeHtml(item.value)}</p>` : "";
        const detailParts = [];
        if (item.details?.sampleCode) detailParts.push(`Échantillon : ${item.details.sampleCode}`);
        if (item.details?.method) detailParts.push(`Méthode : ${item.details.method}`);
        if (item.details?.instrument) detailParts.push(`Instrument : ${item.details.instrument}`);
        if (item.quality) detailParts.push(`Qualité : ${item.quality}`);
        const details = detailParts.length
          ? `<p class="activity-detail">${escapeHtml(detailParts.join(" · "))}</p>`
          : "";
        return `<article class="activity-item">
          <span class="activity-icon" aria-hidden="true">${activityIcons[item.kind] ?? "•"}</span>
          <div class="activity-main"><div class="activity-meta"><strong>${escapeHtml(activityLabels[item.kind] ?? item.kind)} · ${escapeHtml(item.label ?? item.code)}${item.label && item.label !== item.code ? ` <small>${escapeHtml(item.code)}</small>` : ""}</strong><time>${escapeHtml(formatDate(item.occurredAt))}</time></div>${value}${details}</div>
        </article>`;
      }).join("")
    : '<p class="detail-empty">Aucune activité enregistrée pour cette culture.</p>';

  root.innerHTML = `
    <div class="app-shell">
      <aside class="sidebar">
        <a class="brand" href="#" aria-label="BA Labs CultureOps"><span class="brand-mark">Y</span><span><strong>BA LABS</strong><small>CULTURE OPS</small></span></a>
        <div class="workspace-label">ESPACE DE TRAVAIL</div>
        <nav class="primary-nav" aria-label="Navigation principale">
          <a class="nav-item active" href="#cultures" id="back-to-catalog"><span class="nav-symbol">◈</span> Cultures <span class="nav-count">${state.cultures.length}</span></a>
          <a class="nav-item" href="#production" id="production-nav"><span class="nav-symbol">▤</span> Production</a>
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">⌁</span> Observations</span>
          <a class="nav-item" href="#protocoles" id="protocols-nav"><span class="nav-symbol">≋</span> Expériences & protocoles</a>
        </nav>
        <div class="sidebar-bottom"><span class="connection-dot"></span><span>Connecté · ${escapeHtml(state.organization?.code ?? "BA-LABS")}</span><small>${escapeHtml(state.session?.user?.email ?? "")}</small><button class="signout-button" id="sign-out" type="button">Se déconnecter</button></div>
      </aside>
      <main class="main-panel">
        <header class="topbar"><div class="breadcrumb">BA LABS <span>/</span> MYCOLOGY <span>/</span> <button class="breadcrumb-back" id="breadcrumb-back" type="button">CULTURES</button> <span>/</span> ${escapeHtml(culture.code)}</div><div class="topbar-right"><span class="sector-tag">MYCOLOGY</span><span class="avatar">BL</span></div></header>
        <section class="page-content detail-content">
          <button class="back-link" id="detail-back" type="button">← Retour au catalogue</button>
          <div class="page-heading detail-heading">
            <div><p class="eyebrow">FICHE CULTURE <span>·</span> MYCOLOGY</p><h1>${escapeHtml(culture.code)}</h1><p class="intro">${escapeHtml(culture.cultureTypeLabel)} · Créée le ${escapeHtml(formatDate(culture.createdAt))}</p></div>
            <span class="status-pill status-${escapeHtml(detail.material.state)}">${escapeHtml(formatMaterialState(detail.material.state))}</span>
          </div>
          <div class="detail-grid">
            <section class="detail-card detail-overview">
              <div class="detail-card-heading"><p class="eyebrow">IDENTITÉ BIOLOGIQUE</p><h2>Informations générales</h2></div>
              <dl class="detail-facts">
                <div><dt>Code culture</dt><dd>${escapeHtml(culture.code)}</dd></div>
                <div><dt>Type</dt><dd>${escapeHtml(culture.cultureTypeLabel)}</dd></div>
                <div><dt>Matériel associé</dt><dd>${escapeHtml(detail.material.code)}</dd></div>
                <div><dt>Type de matériel</dt><dd>${escapeHtml(detail.material.type ?? "—")}</dd></div>
                <div><dt>Génération</dt><dd>${detail.material.generation == null ? "—" : escapeHtml(detail.material.generation)}</dd></div>
                <div><dt>Démarrage</dt><dd>${escapeHtml(formatDate(culture.startedAt))}</dd></div>
                <div><dt>Expérience</dt><dd>${detail.experiment ? escapeHtml(detail.experiment.code + " · " + detail.experiment.name) : "—"}</dd></div>
                <div><dt>Protocole appliqué</dt><dd>${detail.protocol ? escapeHtml(detail.protocol.code + " · " + detail.protocol.name + " · v" + detail.protocol.version) : "—"}</dd></div>
              </dl>
              ${culture.metadata?.notes ? `<div class="detail-notes"><span>NOTES</span><p>${escapeHtml(culture.metadata.notes)}</p></div>` : ""}
            </section>
            <section class="detail-card lineage-card">
              <div class="detail-card-heading"><p class="eyebrow">FILIATION</p><h2>Lignée biologique</h2></div>
              <div class="lineage-node parent-node"><span class="lineage-caption">CULTURE PARENTE</span>${detail.lineage.parent ? `<button type="button" class="lineage-link" data-culture-id="${escapeHtml(detail.lineage.parent.id)}">${escapeHtml(detail.lineage.parent.code)} <span>↗</span></button>` : '<strong class="lineage-none">Origine non renseignée</strong>'}</div>
              <div class="lineage-current"><span class="lineage-dot"></span><strong>${escapeHtml(culture.code)}</strong><small>Culture consultée</small></div>
              <div class="lineage-children"><span class="lineage-caption">CULTURES DÉRIVÉES · ${detail.lineage.children.length}</span>
                ${detail.lineage.children.length ? detail.lineage.children.map(child => `<button type="button" class="lineage-link child-link" data-culture-id="${escapeHtml(child.id)}">${escapeHtml(child.code)} <span>↗</span></button>`).join("") : '<p class="lineage-none">Aucune culture dérivée référencée.</p>'}
              </div>
            </section>
          </div>
          <section class="detail-card activity-card">
            <div class="detail-card-heading activity-heading"><div><p class="eyebrow">JOURNAL SCIENTIFIQUE</p><h2>Historique et observations</h2></div><span class="result-count">${detail.activity.length} entrée(s)</span></div>
            <div class="activity-list">${activityMarkup}</div>
            <footer class="catalog-footer"><span>Historique en lecture seule.</span><span>Événements, observations et mesures associés à cette culture.</span></footer>
          </section>
        </section>
      </main>
    </div>`;

  root.querySelector("#production-nav")?.addEventListener("click", event => { event.preventDefault(); void openProductionCatalog(); });
  for (const id of ["detail-back", "breadcrumb-back", "back-to-catalog"]) {
    root.querySelector(`#${id}`)?.addEventListener("click", event => {
      event.preventDefault();
      state.cultureDetail = null;
      state.view = "catalog";
      renderCatalog();
    });
  }
  root.querySelectorAll(".lineage-link[data-culture-id]").forEach(button => {
    button.addEventListener("click", () => void openCultureDetail(button.dataset.cultureId));
  });
  root.querySelector("#sign-out")?.addEventListener("click", async event => {
    event.currentTarget.disabled = true;
    try { await authGateway.signOut(); }
    catch (error) {
      state.message = error.message || "Déconnexion impossible.";
      state.messageType = "error";
      event.currentTarget.disabled = false;
    }
  });
}



function renderStructuredData(label, value) {
  if (!value || (typeof value === "object" && !Array.isArray(value) && Object.keys(value).length === 0)) return "";
  let serialized;
  try { serialized = JSON.stringify(value, null, 2); } catch { serialized = String(value); }
  return '<details class="registry-json"><summary>' + escapeHtml(label) + '</summary><pre>' + escapeHtml(serialized) + '</pre></details>';
}

function renderUnitJournal(journal = []) {
  if (!journal.length) return '<p class="detail-empty">Aucun événement, observation ou mesure rattaché à cette unité.</p>';
  const labels = { event: "Événement", observation: "Observation", measurement: "Mesure" };
  return '<div class="unit-journal">' + journal.map(entry => {
    const value = entry.value == null ? "" : escapeHtml(entry.value) + (entry.unitCode ? " " + escapeHtml(entry.unitCode) : "");
    const normalized = entry.normalizedValue == null ? "" : '<small>Normalisé : ' + escapeHtml(entry.normalizedValue) + (entry.normalizedUnitCode ? " " + escapeHtml(entry.normalizedUnitCode) : "") + '</small>';
    const detail = entry.detail && Object.keys(entry.detail).length ? renderStructuredData("Détails", entry.detail) : "";
    return '<article class="unit-journal-entry"><span class="unit-journal-kind">' + labels[entry.kind] + '</span><div><strong>' + escapeHtml(entry.label) + '</strong>' + (value ? '<p>' + value + '</p>' : '') + normalized + (entry.qualityState ? '<small>Qualité : ' + escapeHtml(entry.qualityState) + '</small>' : '') + '<time>' + escapeHtml(formatDate(entry.occurredAt)) + '</time>' + detail + '</div></article>';
  }).join("") + '</div>';
}

function renderUnitLink(unit) {
  if (unit.batch) return `<button class="registry-link registry-batch-open" type="button" data-batch-id="${escapeHtml(unit.batch.id)}">Lot ${escapeHtml(unit.batch.code)} ↗</button>`;
  if (unit.culture) return `<button class="registry-link registry-culture-open" type="button" data-culture-id="${escapeHtml(unit.culture.id)}">Culture ${escapeHtml(unit.culture.code)} ↗</button>`;
  return "<span>Sans rattachement lot/culture</span>";
}



function renderExperimentDetail() {
  const experiment = getExperimentDetail(state.experimentCatalog,state.experimentDetailId);
  if (!experiment) { state.experimentDetailId=null; return renderExperimentCatalog(); }
  const units = experiment.units.length ? experiment.units.map(unit => '<article class="experiment-detail-unit"><div class="experiment-unit-heading"><strong>'+escapeHtml(unit.code)+'</strong><span>'+(unit.replicate==null?'Répétition non précisée':'Répétition '+escapeHtml(unit.replicate))+'</span><span>'+escapeHtml(unit.treatment??"Traitement non précisé")+'</span></div>'+renderStructuredData("Métadonnées de l’unité",unit.metadata)+'<div class="experiment-unit-links">'+renderUnitLink(unit)+'</div>'+'<section class="unit-journal-section"><h4>JOURNAL SCIENTIFIQUE · '+unit.journal.length+' entrée(s)</h4>'+renderUnitJournal(unit.journal)+'</section>'+(unit.appliedProtocols.length?'<div class="registry-applied-protocols"><span>PROTOCOLES APPLIQUÉS</span>'+unit.appliedProtocols.map(p=>'<small>'+escapeHtml(p.code)+' · v'+escapeHtml(p.version)+' · '+escapeHtml(p.source==="lot"?"lot":"culture")+'</small>').join("")+'</div>':'')+'</article>').join("") : '<p class="detail-empty">Aucune unité expérimentale n’est rattachée à cet essai.</p>';
  root.innerHTML = `<div class="app-shell"><aside class="sidebar"><a class="brand" href="#"><span class="brand-mark">Y</span><span><strong>BA LABS</strong><small>CULTURE OPS</small></span></a><div class="workspace-label">ESPACE DE TRAVAIL</div><nav class="primary-nav" aria-label="Navigation principale"><a class="nav-item" href="#cultures" id="cultures-nav"><span class="nav-symbol">◈</span> Cultures</a><a class="nav-item" href="#production" id="production-nav"><span class="nav-symbol">▤</span> Production</a><a class="nav-item active" href="#protocoles" id="protocols-nav"><span class="nav-symbol">≋</span> Expériences & protocoles</a></nav><div class="sidebar-bottom"><span class="connection-dot"></span><span>Connecté · ${escapeHtml(state.organization?.code??"BA-LABS")}</span><small>${escapeHtml(state.session?.user?.email??"")}</small><button class="signout-button" id="sign-out" type="button">Se déconnecter</button></div></aside><main class="main-panel"><header class="topbar"><div class="breadcrumb">BA LABS <span>/</span> MYCOLOGY <span>/</span> EXPÉRIENCES <span>/</span> ${escapeHtml(experiment.code)}</div><div class="topbar-right"><span class="sector-tag">MYCOLOGY</span><span class="avatar">BL</span></div></header><section class="page-content detail-content"><button class="back-link" id="experiment-back" type="button">← Retour au registre scientifique</button><div class="page-heading detail-heading"><div><p class="eyebrow">DOSSIER EXPÉRIMENTAL · ${escapeHtml(experiment.project?.code??"SANS PROJET")}</p><h1>${escapeHtml(experiment.name)}</h1><p class="intro">${escapeHtml(experiment.code)} · ${experiment.project?escapeHtml(experiment.project.name):"Aucun projet associé"} · Créée le ${escapeHtml(formatDate(experiment.createdAt))}</p></div><span class="live-stamp">DOSSIER EN LECTURE SEULE</span></div><div class="detail-grid"><section class="detail-card"><div class="detail-card-heading"><p class="eyebrow">CONCEPTION</p><h2>Plan expérimental</h2></div>${renderStructuredData("Données structurées",experiment.design)||'<p class="detail-empty">Aucun plan expérimental renseigné.</p>'}</section><section class="detail-card"><div class="detail-card-heading"><p class="eyebrow">UNITÉS</p><h2>${experiment.unitCount} unité(s) expérimentale(s)</h2></div><p class="protocol-history-note">Répétitions, traitements, métadonnées et rattachements connus.</p></section></div><section class="detail-card experiment-units-card"><div class="detail-card-heading"><p class="eyebrow">DISPOSITIF</p><h2>Unités expérimentales</h2></div><div class="experiment-detail-units">${units}</div></section></section></main></div>`;
  root.querySelector("#experiment-back")?.addEventListener("click",()=>{state.experimentDetailId=null;renderExperimentCatalog();});
  root.querySelector("#cultures-nav")?.addEventListener("click",e=>{e.preventDefault();state.experimentDetailId=null;state.view="catalog";renderCatalog();});
  root.querySelector("#production-nav")?.addEventListener("click",e=>{e.preventDefault();state.experimentDetailId=null;void openProductionCatalog();});
  root.querySelector("#protocols-nav")?.addEventListener("click",e=>{e.preventDefault();state.experimentDetailId=null;renderExperimentCatalog();});
  root.querySelectorAll(".registry-batch-open").forEach(button=>button.addEventListener("click",()=>void openBatchDetail(button.dataset.batchId)));
  root.querySelectorAll(".registry-culture-open").forEach(button=>button.addEventListener("click",()=>void openCultureDetail(button.dataset.cultureId)));
  root.querySelector("#sign-out")?.addEventListener("click",async e=>{e.currentTarget.disabled=true;try{await authGateway.signOut();}catch(error){state.message=error.message||"Déconnexion impossible.";state.messageType="error";e.currentTarget.disabled=false;}});
}

function renderProtocolDetail() {
  const protocol = state.experimentCatalog.find(row => row.kind === "protocol" && row.id === state.protocolDetailId);
  if (!protocol) { state.protocolDetailId = null; return renderExperimentCatalog(); }
  const versions = protocol.versions;
  const versionMarkup = versions.length ? versions.map((version,index) => {
    const older = versions[index + 1];
    const changes = older ? compareProtocolParameters(older.parameters,version.parameters) : [];
    const changeMarkup = older
      ? changes.length
        ? '<ul class="protocol-change-list">'+changes.map(change=>'<li><strong>'+escapeHtml(change.key)+'</strong><span>'+escapeHtml(change.previous===undefined?"Absent":JSON.stringify(change.previous))+' → '+escapeHtml(change.current===undefined?"Retiré":JSON.stringify(change.current))+'</span></li>').join("")+'</ul>'
        : '<p class="detail-empty">Aucun changement de paramètre détecté par rapport à la version précédente.</p>'
      : '<p class="detail-empty">Première version disponible dans cet historique.</p>';
    return '<article class="protocol-history-item"><div class="protocol-history-marker"></div><div class="protocol-history-content"><div class="protocol-history-heading"><h3>Version '+escapeHtml(version.version)+'</h3><time>'+escapeHtml(formatDate(version.createdAt))+'</time></div><div class="protocol-version-body">'+(version.content?'<p>'+escapeHtml(version.content)+'</p>':'<p class="detail-empty">Contenu opératoire non renseigné.</p>')+'</div>'+renderStructuredData("Paramètres de cette version",version.parameters)+'<details class="protocol-diff"><summary>Évolution des paramètres</summary>'+changeMarkup+'</details></div></article>';
  }).join("") : '<p class="detail-empty">Aucune version enregistrée pour ce protocole.</p>';
  const usageMarkup = protocol.usages.length ? protocol.usages.map(usage => '<article class="protocol-usage-row"><div><strong>v'+escapeHtml(usage.version)+'</strong><span>'+escapeHtml(usage.experimentCode??"Expérience non identifiée")+' · '+escapeHtml(usage.unitCode??"Unité non identifiée")+'</span></div>'+(usage.source==="lot" ? '<button class="protocol-usage-batch" type="button" data-batch-id="'+escapeHtml(usage.referenceId)+'">Lot '+escapeHtml(usage.referenceCode??"—")+' ↗</button>' : '<button class="protocol-usage-culture" type="button" data-culture-id="'+escapeHtml(usage.referenceId)+'">Culture '+escapeHtml(usage.referenceCode??"—")+' ↗</button>')+'</article>').join("") : '<p class="detail-empty">Aucune utilisation de cette version n’a été retrouvée dans les unités expérimentales chargées.</p>';
  root.innerHTML = `<div class="app-shell"><aside class="sidebar"><a class="brand" href="#"><span class="brand-mark">Y</span><span><strong>BA LABS</strong><small>CULTURE OPS</small></span></a><div class="workspace-label">ESPACE DE TRAVAIL</div><nav class="primary-nav" aria-label="Navigation principale"><a class="nav-item" href="#cultures" id="cultures-nav"><span class="nav-symbol">◈</span> Cultures</a><a class="nav-item" href="#production" id="production-nav"><span class="nav-symbol">▤</span> Production</a><a class="nav-item active" href="#protocoles" id="protocols-nav"><span class="nav-symbol">≋</span> Expériences & protocoles</a></nav><div class="sidebar-bottom"><span class="connection-dot"></span><span>Connecté · ${escapeHtml(state.organization?.code??"BA-LABS")}</span><small>${escapeHtml(state.session?.user?.email??"")}</small><button class="signout-button" id="sign-out" type="button">Se déconnecter</button></div></aside><main class="main-panel"><header class="topbar"><div class="breadcrumb">BA LABS <span>/</span> MYCOLOGY <span>/</span> PROTOCOLES <span>/</span> ${escapeHtml(protocol.code)}</div><div class="topbar-right"><span class="sector-tag">MYCOLOGY</span><span class="avatar">BL</span></div></header><section class="page-content detail-content"><button class="back-link" id="protocol-back" type="button">← Retour au registre scientifique</button><div class="page-heading detail-heading"><div><p class="eyebrow">FICHE OPÉRATOIRE · ${escapeHtml(protocol.type??"PROTOCOLE")}</p><h1>${escapeHtml(protocol.name)}</h1><p class="intro">${escapeHtml(protocol.code)} · ${escapeHtml(protocol.description??"Aucune description renseignée")}</p></div><span class="live-stamp">HISTORIQUE EN LECTURE SEULE</span></div><section class="detail-card protocol-history-card"><div class="detail-card-heading"><p class="eyebrow">VERSIONNEMENT</p><h2>${versions.length} version(s) · chronologie des enregistrements</h2><p class="protocol-history-note">La version la plus récente ci-dessous est déterminée par sa date d'enregistrement. Aucun statut « courant » n'est supposé.</p></div><div class="protocol-history">${versionMarkup}</div></section><section class="detail-card protocol-usage-card"><div class="detail-card-heading"><p class="eyebrow">TRAÇABILITÉ INVERSÉE</p><h2>Utilisations recensées</h2><p class="protocol-history-note">Liens établis à partir des versions explicitement rattachées aux lots et cultures des unités expérimentales.</p></div><div class="protocol-usage-list">${usageMarkup}</div></section></section></main></div>`;
  root.querySelector("#protocol-back")?.addEventListener("click",()=>{state.protocolDetailId=null;renderExperimentCatalog();});
  root.querySelectorAll(".protocol-usage-batch").forEach(button=>button.addEventListener("click",()=>void openBatchDetail(button.dataset.batchId)));
  root.querySelectorAll(".protocol-usage-culture").forEach(button=>button.addEventListener("click",()=>void openCultureDetail(button.dataset.cultureId)));
  root.querySelector("#cultures-nav")?.addEventListener("click",e=>{e.preventDefault();state.protocolDetailId=null;state.view="catalog";renderCatalog();});
  root.querySelector("#production-nav")?.addEventListener("click",e=>{e.preventDefault();state.protocolDetailId=null;void openProductionCatalog();});
  root.querySelector("#protocols-nav")?.addEventListener("click",e=>{e.preventDefault();state.protocolDetailId=null;renderExperimentCatalog();});
  root.querySelector("#sign-out")?.addEventListener("click",async e=>{e.currentTarget.disabled=true;try{await authGateway.signOut();}catch(error){state.message=error.message||"Déconnexion impossible.";state.messageType="error";e.currentTarget.disabled=false;}});
}

function renderExperimentCatalog() {
  const visible = filterExperimentCatalog(state.experimentCatalog, {kind:state.experimentKind,query:state.experimentQuery});
  const experiments = visible.filter(row=>row.kind==="experiment");
  const protocols = visible.filter(row=>row.kind==="protocol");
  const cards = rows => rows.length ? rows.map(row => row.kind==="experiment" ? `
    <article class="registry-card registry-experiment-card"><div class="registry-card-head"><span class="registry-code">${escapeHtml(row.code)}</span><span class="registry-count">${row.unitCount} unité(s)</span></div><h3>${escapeHtml(row.name)}</h3><p class="registry-description">Créée le ${escapeHtml(formatDate(row.createdAt))}${row.project ? " · Projet " + escapeHtml(row.project.code + " — " + row.project.name) : ""}</p><button class="experiment-open" type="button" data-experiment-id="${escapeHtml(row.id)}">Ouvrir le dossier expérimental ↗</button>
    ${renderStructuredData("Plan expérimental",row.design)}
    ${row.units.length ? `<div class="registry-units">${row.units.map(unit=>`<div class="registry-unit"><strong>${escapeHtml(unit.code)}</strong><span>${unit.replicate==null?"Répétition —":"Répétition "+escapeHtml(unit.replicate)}</span><span>${escapeHtml(unit.treatment??"Traitement —")}</span>${renderStructuredData("Métadonnées de l’unité",unit.metadata)}${unit.appliedProtocols.length?'<div class="registry-applied-protocols"><span>PROTOCOLES APPLIQUÉS</span>'+unit.appliedProtocols.map(protocol=>'<small>'+escapeHtml(protocol.code)+' · v'+escapeHtml(protocol.version)+' · '+escapeHtml(protocol.source==="lot"?"lot":"culture")+'</small>').join("")+'</div>':""}${renderUnitLink(unit)}</div>`).join("")}</div>` : '<p class="detail-empty">Aucune unité expérimentale.</p>'}</article>` : `
    <article class="registry-card registry-protocol-card"><div class="registry-card-head"><span class="registry-code">${escapeHtml(row.code)}</span><span class="registry-count">${row.versionCount} version(s)</span></div><h3>${escapeHtml(row.name)}</h3><p class="registry-description">${escapeHtml(row.description??row.type??"Aucune description renseignée")}</p><button class="protocol-open" type="button" data-protocol-id="${escapeHtml(row.id)}">Ouvrir la fiche protocole ↗</button>
    <div class="registry-versions">${row.versions.length?row.versions.map(v=>`<details class="registry-version"><summary><strong>v${escapeHtml(v.version)}</strong><span>${escapeHtml(formatDate(v.createdAt))}</span></summary>${v.content?`<p>${escapeHtml(v.content)}</p>`:"<p>Contenu non renseigné.</p>"}${renderStructuredData("Paramètres structurés",v.parameters)}</details>`).join(""):'<p class="detail-empty">Aucune version enregistrée.</p>'}</div></article>`).join("") : '<p class="detail-empty">Aucune entrée ne correspond aux filtres.</p>';
  root.innerHTML = `<div class="app-shell"><aside class="sidebar"><a class="brand" href="#"><span class="brand-mark">Y</span><span><strong>BA LABS</strong><small>CULTURE OPS</small></span></a><div class="workspace-label">ESPACE DE TRAVAIL</div><nav class="primary-nav" aria-label="Navigation principale"><a class="nav-item" href="#cultures" id="cultures-nav"><span class="nav-symbol">◈</span> Cultures <span class="nav-count">${state.cultures.length}</span></a><a class="nav-item" href="#production" id="production-nav"><span class="nav-symbol">▤</span> Production <span class="nav-count">${state.batches.length}</span></a><a class="nav-item active" href="#protocoles" aria-current="page"><span class="nav-symbol">≋</span> Expériences & protocoles</a></nav><div class="sidebar-bottom"><span class="connection-dot"></span><span>Connecté · ${escapeHtml(state.organization?.code??"BA-LABS")}</span><small>${escapeHtml(state.session?.user?.email??"")}</small><button class="signout-button" id="sign-out" type="button">Se déconnecter</button></div></aside>
  <main class="main-panel"><header class="topbar"><div class="breadcrumb">BA LABS <span>/</span> MYCOLOGY <span>/</span> REGISTRES SCIENTIFIQUES</div><div class="topbar-right"><span class="sector-tag">MYCOLOGY</span><span class="avatar">BL</span></div></header><section class="page-content"><div class="page-heading"><div><p class="eyebrow">DOCUMENTATION EXPÉRIMENTALE <span>·</span> 03</p><h1>Expériences & protocoles</h1><p class="intro">Référentiel des essais, unités expérimentales et versions opératoires de votre organisation.</p></div><span class="live-stamp">DONNÉES SUPABASE · LECTURE SEULE</span></div>
  <div class="summary-grid"><article class="summary-card"><span class="summary-label">EXPÉRIENCES</span><strong>${state.experimentCatalog.filter(x=>x.kind==="experiment").length}</strong><span class="summary-note">Essais référencés</span></article><article class="summary-card"><span class="summary-label">UNITÉS EXPÉRIMENTALES</span><strong>${state.experimentCatalog.filter(x=>x.kind==="experiment").reduce((n,x)=>n+x.unitCount,0)}</strong><span class="summary-note">Toutes expériences</span></article><article class="summary-card"><span class="summary-label">PROTOCOLES</span><strong>${state.experimentCatalog.filter(x=>x.kind==="protocol").length}</strong><span class="summary-note">Versions conservées</span></article></div>
  <section class="catalog-panel"><div class="catalog-header"><div><p class="eyebrow">EXPLORATION</p><h2>Référentiel scientifique</h2></div><span class="result-count">${visible.length} entrée(s)</span></div><div class="filters"><label class="search-field"><span>⌕</span><input id="experiment-search" type="search" placeholder="Rechercher un code, un nom, un type…" value="${escapeHtml(state.experimentQuery)}"></label><label class="filter-field"><span>CATÉGORIE</span><select id="experiment-kind"><option value="all" ${state.experimentKind==="all"?"selected":""}>Tout</option><option value="experiment" ${state.experimentKind==="experiment"?"selected":""}>Expériences</option><option value="protocol" ${state.experimentKind==="protocol"?"selected":""}>Protocoles</option></select></label></div>
  <div class="registry-section"><div class="registry-section-title"><h2>Expériences</h2><span>${experiments.length}</span></div><div class="registry-grid">${cards(experiments)}</div></div><div class="registry-section"><div class="registry-section-title"><h2>Protocoles & versions</h2><span>${protocols.length}</span></div><div class="registry-grid">${cards(protocols)}</div></div><footer class="catalog-footer"><span>Consultation uniquement · aucune donnée modifiée.</span><span>Résultats filtrés par organisation et protégés par RLS.</span></footer></section></section></main></div>`;
  root.querySelector("#cultures-nav")?.addEventListener("click",e=>{e.preventDefault();state.view="catalog";renderCatalog();});
  root.querySelector("#production-nav")?.addEventListener("click",e=>{e.preventDefault();void openProductionCatalog();});
  root.querySelector("#experiment-search")?.addEventListener("input",e=>{state.experimentQuery=e.currentTarget.value;const p=e.currentTarget.selectionStart;renderExperimentCatalog();const input=root.querySelector("#experiment-search");input.focus();input.setSelectionRange(p,p);});
  root.querySelector("#experiment-kind")?.addEventListener("change",e=>{state.experimentKind=e.currentTarget.value;renderExperimentCatalog();});
  root.querySelectorAll(".protocol-open").forEach(button=>button.addEventListener("click",()=>{state.protocolDetailId=button.dataset.protocolId;renderProtocolDetail();}));
  root.querySelectorAll(".experiment-open").forEach(button=>button.addEventListener("click",()=>{state.experimentDetailId=button.dataset.experimentId;renderExperimentDetail();}));
  root.querySelectorAll(".registry-batch-open").forEach(button=>button.addEventListener("click",()=>void openBatchDetail(button.dataset.batchId)));
  root.querySelectorAll(".registry-culture-open").forEach(button=>button.addEventListener("click",()=>void openCultureDetail(button.dataset.cultureId)));
  root.querySelector("#sign-out")?.addEventListener("click",async e=>{e.currentTarget.disabled=true;try{await authGateway.signOut();}catch(error){state.message=error.message||"Déconnexion impossible.";state.messageType="error";e.currentTarget.disabled=false;}});
}

function renderProductionCatalog() {
  const visible = filterBatches(state.batches, { query: state.batchQuery, status: state.batchStatus });
  const statusLabel = value => ({ active: "Actif", completed: "Terminé", planned: "Planifié", cancelled: "Annulé" }[value] ?? value ?? "—");
  root.innerHTML = `
    <div class="app-shell">
      <aside class="sidebar">
        <a class="brand" href="#" aria-label="BA Labs CultureOps"><span class="brand-mark">Y</span><span><strong>BA LABS</strong><small>CULTURE OPS</small></span></a>
        <div class="workspace-label">ESPACE DE TRAVAIL</div>
        <nav class="primary-nav" aria-label="Navigation principale">
          <a class="nav-item" href="#cultures" id="cultures-nav"><span class="nav-symbol">◈</span> Cultures <span class="nav-count">${state.cultures.length}</span></a>
          <a class="nav-item active" href="#production" aria-current="page"><span class="nav-symbol">▤</span> Production <span class="nav-count">${state.batches.length}</span></a>
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">⌁</span> Observations</span>
          <a class="nav-item" href="#protocoles" id="protocols-nav"><span class="nav-symbol">≋</span> Expériences & protocoles</a>
        </nav>
        <div class="sidebar-bottom"><span class="connection-dot"></span><span>Connecté · ${escapeHtml(state.organization?.code ?? "BA-LABS")}</span><small>${escapeHtml(state.session?.user?.email ?? "")}</small><button class="signout-button" id="sign-out" type="button">Se déconnecter</button></div>
      </aside>
      <main class="main-panel">
        <header class="topbar"><div class="breadcrumb">BA LABS <span>/</span> PRODUCTION <span>/</span> LOTS</div><div class="topbar-right"><span class="sector-tag">PRODUCTION</span><span class="avatar">BL</span></div></header>
        <section class="page-content">
          <div class="page-heading"><div><p class="eyebrow">ATELIER BIOLOGIQUE <span>·</span> 02</p><h1>Suivi de production</h1><p class="intro">Registre des lots, de leurs étapes et de leurs quantités dans votre organisation.</p></div><span class="live-stamp">DONNÉES SUPABASE · LECTURE SEULE</span></div>
          <div class="summary-grid">
            <article class="summary-card"><span class="summary-label">LOTS RÉFÉRENCÉS</span><strong>${state.batches.length.toString().padStart(2,"0")}</strong><span class="summary-note">Tous statuts confondus</span></article>
            <article class="summary-card"><span class="summary-label">LOTS EN COURS</span><strong>${state.batches.filter(b=>b.status==="active").length.toString().padStart(2,"0")}</strong><span class="summary-note">Statut actif dans Supabase</span></article>
            <article class="summary-card"><span class="summary-label">LOTS TERMINÉS</span><strong>${state.batches.filter(b=>b.status==="completed").length.toString().padStart(2,"0")}</strong><span class="summary-note">Statut terminé dans Supabase</span></article>
          </div>
          <section class="catalog-panel" aria-labelledby="batch-catalog-title">
            <div class="catalog-header"><div><p class="eyebrow">REGISTRE</p><h2 id="batch-catalog-title">Tous les lots</h2></div><span class="result-count">${visible.length} résultat(s)</span></div>
            <div class="filters">
              <label class="search-field"><span aria-hidden="true">⌕</span><input id="batch-search" type="search" placeholder="Rechercher un code, un nom, un type ou une étape…" value="${escapeHtml(state.batchQuery)}" autocomplete="off"></label>
              <label class="filter-field"><span>STATUT DU LOT</span><select id="batch-status"><option value="all" ${state.batchStatus==="all"?"selected":""}>Tous</option><option value="active" ${state.batchStatus==="active"?"selected":""}>Actif</option><option value="planned" ${state.batchStatus==="planned"?"selected":""}>Planifié</option><option value="completed" ${state.batchStatus==="completed"?"selected":""}>Terminé</option><option value="cancelled" ${state.batchStatus==="cancelled"?"selected":""}>Annulé</option></select></label>
            </div>
            <div class="table-wrap"><table><thead><tr><th>CODE LOT</th><th>NOM</th><th>TYPE</th><th>STATUT</th><th>ÉTAPE ACTUELLE</th><th>ÉTAPES</th><th>QUANTITÉ PRÉVUE</th><th>DÉMARRAGE</th></tr></thead>
              <tbody>${visible.length ? visible.map(b=>`<tr><td class="code-cell"><button class="batch-open" type="button" data-batch-id="${escapeHtml(b.id)}">${escapeHtml(b.code)} <span aria-hidden="true">↗</span></button></td><td class="name-cell">${escapeHtml(b.name)}</td><td>${escapeHtml(b.type)}</td><td><span class="status-pill">${escapeHtml(statusLabel(b.status))}</span></td><td>${escapeHtml(b.currentStage ?? "—")}</td><td>${b.completedStageCount}/${b.stageCount}</td><td>${b.quantityPlanned == null ? "—" : escapeHtml(b.quantityPlanned)} ${escapeHtml(b.quantityUnitCode ?? "")}</td><td class="date-cell">${escapeHtml(formatDate(b.startedAt ?? b.plannedAt))}</td></tr>`).join("") : '<tr><td colspan="8" class="empty-state">Aucun lot ne correspond à ces filtres.</td></tr>'}</tbody>
            </table></div>
            <footer class="catalog-footer"><span>Lecture seule · aucune donnée modifiée.</span><span>Lots et étapes filtrés par les politiques RLS Supabase.</span></footer>
          </section>
        </section>
      </main>
    </div>`;
  root.querySelector("#cultures-nav")?.addEventListener("click", event=>{event.preventDefault();state.view="catalog";renderCatalog();});
  root.querySelectorAll(".batch-open").forEach(button=>button.addEventListener("click",()=>void openBatchDetail(button.dataset.batchId)));
  root.querySelector("#batch-search")?.addEventListener("input",event=>{state.batchQuery=event.currentTarget.value;const pos=event.currentTarget.selectionStart;renderProductionCatalog();const input=root.querySelector("#batch-search");input.focus();input.setSelectionRange(pos,pos);});
  root.querySelector("#batch-status")?.addEventListener("change",event=>{state.batchStatus=event.currentTarget.value;renderProductionCatalog();});
  root.querySelector("#sign-out")?.addEventListener("click",async event=>{event.currentTarget.disabled=true;try{await authGateway.signOut();}catch(error){state.message=error.message||"Déconnexion impossible.";state.messageType="error";event.currentTarget.disabled=false;}});
}


function renderBatchDetail() {
  const detail = state.batchDetail;
  if (!detail) return renderProductionCatalog();
  const batch = detail.batch;
  const statusLabel = value => ({active:"Actif",completed:"Terminé",planned:"Planifié",cancelled:"Annulé"}[value] ?? value ?? "—");
  const quantity = (value, unit) => value == null ? "—" : `${escapeHtml(value)} ${escapeHtml(unit ?? "")}`.trim();
  const stageRows = detail.stages.length ? detail.stages.map(stage => `
    <article class="activity-item"><span class="activity-icon">▤</span><div class="activity-main">
      <div class="activity-meta"><strong>${escapeHtml(stage.sequence)} · ${escapeHtml(stage.code)}</strong><span class="status-pill">${escapeHtml(statusLabel(stage.status))}</span></div>
      <p class="activity-detail">Prévu : ${escapeHtml(formatDate(stage.plannedStartAt))} · Début : ${escapeHtml(formatDate(stage.startedAt))} · Fin : ${escapeHtml(formatDate(stage.completedAt))}</p>
      ${stage.notes ? `<p class="activity-value">${escapeHtml(stage.notes)}</p>` : ""}
    </div></article>`).join("") : '<p class="detail-empty">Aucune étape enregistrée.</p>';
  const inputRows = detail.inputs.length ? detail.inputs.map(input => `
    <tr><td>${escapeHtml(input.role)}</td><td>${quantity(input.quantity,input.unitCode)}</td><td>${escapeHtml(input.linkedBatch?.code ?? input.linkedMaterial?.code ?? "Référence non résolue")}</td></tr>`).join("") : '<tr><td colspan="3" class="empty-state">Aucune entrée matière référencée.</td></tr>';
  const qcRows = detail.qcChecks.length ? detail.qcChecks.map(check => `
    <tr><td>${escapeHtml(check.label)}</td><td>${escapeHtml(check.status)}</td><td>${escapeHtml(check.measuredValue ?? check.valueText ?? "—")} ${escapeHtml(check.unitCode ?? "")}</td><td>${escapeHtml(formatDate(check.checkedAt))}</td></tr>`).join("") : '<tr><td colspan="4" class="empty-state">Aucun contrôle qualité enregistré.</td></tr>';
  const componentRows = detail.substrate?.components.length ? detail.substrate.components.map(component => `
    <tr><td>${escapeHtml(component.name)}</td><td>${escapeHtml(component.role)}</td><td>${quantity(component.quantity,component.unitCode)}</td><td>${component.percentage == null ? "—" : `${escapeHtml(component.percentage)} %`}</td><td>${escapeHtml(component.supplierLot ?? "—")}</td></tr>`).join("") : '<tr><td colspan="5" class="empty-state">Aucun composant de substrat détaillé.</td></tr>';
  const activityRows = detail.activity.length ? detail.activity.map(item => `
    <article class="activity-item">
      <span class="activity-icon">${item.kind === "event" ? "↻" : "◉"}</span>
      <div class="activity-main">
        <div class="activity-meta"><strong>${escapeHtml(item.label ?? item.code ?? item.kind)}</strong>${item.label && item.label !== item.code ? ` <small>${escapeHtml(item.code)}</small>` : ""}<span>${escapeHtml(formatDate(item.occurredAt))}</span></div>
        <p class="activity-value">${escapeHtml(item.value ?? (item.kind === "event" ? "Événement de lot" : "Enregistrement scientifique"))}</p>
        <p class="activity-detail">${escapeHtml(item.sourceType)} · Qualité : ${escapeHtml(item.quality ?? "non renseignée")}${item.details.method ? " · Méthode : " + escapeHtml(item.details.method) : ""}${item.details.instrument ? " · Instrument : " + escapeHtml(item.details.instrument) : ""}${item.details.sampleCode ? " · Échantillon : " + escapeHtml(item.details.sampleCode) : ""}</p>
      </div>
    </article>`).join("") : '<p class="detail-empty">Aucun événement ni relevé scientifique associé à ce lot.</p>';
  root.innerHTML = `
    <div class="app-shell">
      <aside class="sidebar">
        <a class="brand" href="#" aria-label="BA Labs CultureOps"><span class="brand-mark">Y</span><span><strong>BA LABS</strong><small>CULTURE OPS</small></span></a>
        <div class="workspace-label">ESPACE DE TRAVAIL</div>
        <nav class="primary-nav" aria-label="Navigation principale">
          <a class="nav-item" href="#cultures" id="cultures-nav"><span class="nav-symbol">◈</span> Cultures</a>
          <a class="nav-item active" href="#production" id="production-nav"><span class="nav-symbol">▤</span> Production</a>
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">⌁</span> Observations</span>
          <a class="nav-item" href="#protocoles" id="protocols-nav"><span class="nav-symbol">≋</span> Expériences & protocoles</a>
        </nav>
        <div class="sidebar-bottom"><span class="connection-dot"></span><span>Connecté · ${escapeHtml(state.organization?.code ?? "BA-LABS")}</span><small>${escapeHtml(state.session?.user?.email ?? "")}</small><button class="signout-button" id="sign-out" type="button">Se déconnecter</button></div>
      </aside>
      <main class="main-panel">
        <header class="topbar"><div class="breadcrumb">BA LABS <span>/</span> PRODUCTION <span>/</span> <button id="batch-back" class="breadcrumb-back" type="button">LOTS</button> <span>/</span> ${escapeHtml(batch.code)}</div><div class="topbar-right"><span class="sector-tag">PRODUCTION</span><span class="avatar">BL</span></div></header>
        <section class="page-content detail-content">
          <button class="back-link" id="batch-back-link" type="button">← Retour aux lots</button>
          <div class="page-heading detail-heading"><div><p class="eyebrow">FICHE DE PRODUCTION <span>·</span> LOT</p><h1>${escapeHtml(batch.code)}</h1><p class="intro">${escapeHtml(batch.name)} · ${escapeHtml(batch.type)}</p></div><span class="status-pill">${escapeHtml(statusLabel(batch.status))}</span></div>
          <div class="summary-grid">
            <article class="summary-card"><span class="summary-label">QUANTITÉ PRÉVUE</span><strong>${escapeHtml(batch.quantityPlanned ?? "—")}</strong><span class="summary-note">${escapeHtml(batch.quantityUnitCode ?? "")}</span></article>
            <article class="summary-card"><span class="summary-label">QUANTITÉ RÉALISÉE</span><strong>${escapeHtml(batch.quantityActual ?? "—")}</strong><span class="summary-note">${escapeHtml(batch.quantityUnitCode ?? "")}</span></article>
            <article class="summary-card"><span class="summary-label">ÉTAPES TERMINÉES</span><strong>${detail.stages.filter(s=>s.status==="completed").length}/${detail.stages.length}</strong><span class="summary-note">Chronologie du lot</span></article>
          </div>
          <div class="detail-grid">
            <section class="detail-card"><div class="detail-card-heading"><p class="eyebrow">IDENTITÉ DU LOT</p><h2>Informations générales</h2></div>
              <dl class="detail-facts"><div><dt>Code</dt><dd>${escapeHtml(batch.code)}</dd></div><div><dt>Nom</dt><dd>${escapeHtml(batch.name)}</dd></div><div><dt>Type</dt><dd>${escapeHtml(batch.type)}</dd></div><div><dt>Étape actuelle</dt><dd>${escapeHtml(batch.currentStage ?? "—")}</dd></div><div><dt>Planification</dt><dd>${escapeHtml(formatDate(batch.plannedAt))}</dd></div><div><dt>Démarrage</dt><dd>${escapeHtml(formatDate(batch.startedAt))}</dd></div><div><dt>Clôture</dt><dd>${escapeHtml(formatDate(batch.completedAt))}</dd></div><div><dt>Culture liée</dt><dd>${escapeHtml(batch.culture?.code ?? "Non renseignée")}</dd></div><div><dt>Type de culture</dt><dd>${escapeHtml(batch.culture?.cultureType ?? "—")}</dd></div><div><dt>Matériel lié</dt><dd>${escapeHtml(batch.material?.code ?? "Non renseigné")}</dd></div><div><dt>Type de matériel</dt><dd>${escapeHtml(batch.material?.type ?? "—")}</dd></div><div><dt>État du matériel</dt><dd>${escapeHtml(batch.material?.state ?? "—")}</dd></div><div><dt>Génération</dt><dd>${escapeHtml(batch.material?.generation ?? "—")}</dd></div></dl>
            </section>
            <section class="detail-card"><div class="detail-card-heading"><p class="eyebrow">SUBSTRAT</p><h2>${escapeHtml(detail.substrate?.label ?? detail.substrate?.family ?? "Profil non renseigné")}</h2></div>
              ${detail.substrate ? `<dl class="detail-facts"><div><dt>Famille</dt><dd>${escapeHtml(detail.substrate.family)}</dd></div><div><dt>Humidité cible</dt><dd>${escapeHtml(detail.substrate.targetMoisturePct ?? "—")} %</dd></div><div><dt>Humidité mesurée</dt><dd>${escapeHtml(detail.substrate.measuredMoisturePct ?? "—")} %</dd></div><div><dt>Masse sèche initiale</dt><dd>${escapeHtml(detail.substrate.initialDryMassKg ?? "—")} kg</dd></div><div><dt>Masse humide initiale</dt><dd>${escapeHtml(detail.substrate.initialWetMassKg ?? "—")} kg</dd></div><div><dt>pH</dt><dd>${escapeHtml(detail.substrate.ph ?? "—")}</dd></div><div><dt>Conductivité</dt><dd>${escapeHtml(detail.substrate.ecMsCm ?? "—")} mS/cm</dd></div><div><dt>État du relevé</dt><dd>${escapeHtml(detail.substrate.recordStatus)}</dd></div></dl>${detail.substrate.preparationNotes ? `<p class="activity-detail">${escapeHtml(detail.substrate.preparationNotes)}</p>` : ""}` : '<p class="detail-empty">Aucun profil de substrat enregistré.</p>'}
            </section>
          </div>
          <section class="detail-card activity-card"><div class="detail-card-heading"><div><p class="eyebrow">PROCESSUS</p><h2>Chronologie des étapes</h2></div><span class="result-count">${detail.stages.length} étape(s)</span></div><div class="activity-list">${stageRows}</div></section>
          <section class="detail-card activity-card"><div class="detail-card-heading"><div><p class="eyebrow">FORMULATION</p><h2>Composition du substrat</h2></div><span class="result-count">${detail.substrate?.components.length ?? 0} composant(s)</span></div><div class="table-wrap"><table><thead><tr><th>COMPOSANT</th><th>RÔLE</th><th>QUANTITÉ</th><th>PROPORTION</th><th>LOT FOURNISSEUR</th></tr></thead><tbody>${componentRows}</tbody></table></div></section>
          <section class="detail-card activity-card"><div class="detail-card-heading"><div><p class="eyebrow">MATIÈRES</p><h2>Entrées du lot</h2></div><span class="result-count">${detail.inputs.length} entrée(s)</span></div><div class="table-wrap"><table><thead><tr><th>RÔLE</th><th>QUANTITÉ</th><th>RÉFÉRENCE LIÉE</th></tr></thead><tbody>${inputRows}</tbody></table></div></section>
          <section class="detail-card activity-card"><div class="detail-card-heading"><div><p class="eyebrow">CONFORMITÉ</p><h2>Contrôles qualité</h2></div><span class="result-count">${detail.qcChecks.length} contrôle(s)</span></div><div class="table-wrap"><table><thead><tr><th>CONTRÔLE</th><th>STATUT</th><th>VALEUR</th><th>DATE</th></tr></thead><tbody>${qcRows}</tbody></table></div></section>
          <section class="detail-card activity-card"><div class="detail-card-heading"><div><p class="eyebrow">JOURNAL SCIENTIFIQUE</p><h2>Événements et observations</h2></div><span class="result-count">${detail.activity.length} entrée(s)</span></div><div class="activity-list">${activityRows}</div></section>
          <footer class="catalog-footer"><span>Dossier en lecture seule · aucune donnée modifiée.</span><span>Sources : lots, étapes, entrées, substrat, contrôles et observations Supabase.</span></footer>
        </section>
      </main>
    </div>`;
  for (const id of ["batch-back","batch-back-link","production-nav"]) root.querySelector(`#${id}`)?.addEventListener("click",event=>{event.preventDefault();state.batchDetail=null;renderProductionCatalog();});
  root.querySelector("#cultures-nav")?.addEventListener("click",event=>{event.preventDefault();state.batchDetail=null;renderCatalog();});
  root.querySelector("#sign-out")?.addEventListener("click",async event=>{event.currentTarget.disabled=true;try{await authGateway.signOut();}catch(error){state.message=error.message||"Déconnexion impossible.";state.messageType="error";event.currentTarget.disabled=false;}});
}

async function openBatchDetail(batchId) {
  if (!state.organization?.id || !batchId) return;
  const revision = ++detailRevision;
  const authAtStart = authRevision;
  renderLoading("Chargement du dossier de production…");
  try {
    const detail = await getBatchDetail.execute({organizationId:state.organization.id,batchId,isCurrent:()=>revision===detailRevision && authAtStart===authRevision});
    if (revision!==detailRevision || authAtStart!==authRevision) return;
    state.batchDetail=detail;
    renderBatchDetail();
  } catch(error) {
    if (revision!==detailRevision || authAtStart!==authRevision) return;
    state.message=error.message||"Impossible de charger le dossier du lot.";
    state.messageType="error";
    renderProductionCatalog();
  }
}

async function openProductionCatalog() {
  if (!state.organization?.id) return;
  const revision = authRevision;
  state.view = "loading";
  renderLoading("Chargement sécurisé des lots…");
  try {
    const batches = await listBatches.execute({ organizationId: state.organization.id, isCurrent: () => revision === authRevision });
    if (revision !== authRevision) return;
    state.batches = batches;
    state.view = "production";
    renderProductionCatalog();
  } catch (error) {
    if (revision !== authRevision) return;
    state.view = "catalog";
    state.message = error.message || "Impossible de charger les lots.";
    state.messageType = "error";
    renderCatalog();
  }
}


async function openExperimentCatalog() {
  if (!state.organization?.id) return;
  const request=++detailRevision, authRequest=authRevision;
  renderLoading("Chargement des expériences et protocoles…");
  try {
    const rows=await listExperimentCatalog.execute({organizationId:state.organization.id,isCurrent:()=>request===detailRevision&&authRequest===authRevision});
    if(request!==detailRevision||authRequest!==authRevision)return;
    state.experimentCatalog=rows;state.experimentQuery="";state.experimentKind="all";state.view="experiments";renderExperimentCatalog();
  } catch(error) {
    if(request!==detailRevision||authRequest!==authRevision)return;
    state.message=error.message||"Impossible de charger le registre scientifique.";state.messageType="error";state.view="catalog";renderCatalog();
  }
}

async function openCultureDetail(cultureId) {
  if (!cultureId || !state.organization?.id) return;
  const request = ++detailRevision;
  const authRequest = authRevision;
  renderLoading("Ouverture de la fiche culture…");
  try {
    const detail = await getCultureDetail.execute({
      organizationId: state.organization.id,
      cultureId,
      domain: "mycology",
      isCurrent: () => request === detailRevision && authRequest === authRevision
    });
    if (request !== detailRevision || authRequest !== authRevision) return;
    if (!detail) throw new Error("Cette culture est introuvable ou n'est plus accessible.");
    state.cultureDetail = detail;
    state.view = "detail";
    renderCultureDetail();
  } catch (error) {
    if (request !== detailRevision || authRequest !== authRevision) return;
    state.view = "catalog";
    state.message = error.message || "Impossible de charger cette fiche culture.";
    state.messageType = "error";
    renderCatalog();
  }
}

async function reconcileSession(session) {
  const revision = ++authRevision;
  state.session = session;
  state.organization = null;
  state.cultures = [];
  state.batches = [];
  state.experimentCatalog = [];
  state.batchDetail = null;
  state.batchQuery = "";
  state.batchStatus = "all";
  state.cultureDetail = null;
  detailRevision++;
  state.query = "";
  state.materialState = "all";

  if (!session?.user?.id) {
    state.view = "auth";
    renderAuth();
    return;
  }

  state.view = "loading";
  renderLoading("Vérification de l'organisation BA-LABS…");
  try {
    const organization = await authGateway.claimOrganization();
    if (revision !== authRevision) return;
    state.organization = organization;
    renderLoading("Chargement sécurisé du catalogue…");
    const cultures = await listCultures.execute({
      organizationId: organization.id,
      domain: "mycology",
      isCurrent: () => revision === authRevision
    });
    if (revision !== authRevision) return;
    state.cultures = cultures;
    state.view = "catalog";
    renderCatalog();
  } catch (error) {
    if (revision !== authRevision) return;
    state.view = "error";
    state.session = null;
    state.organization = null;
    state.cultures = [];
    state.message = error.message || "Impossible de charger votre espace.";
    state.messageType = "error";
    renderAuth();
  }
}

async function start() {
  renderLoading();
  try {
    const supabase = createSupabaseClient();
    authGateway = createCultureOpsAuthGateway(supabase);
    const cultureRepository = createSupabaseCultureCatalogRepository(supabase);
    listCultures = createListCultures(cultureRepository);
    getCultureDetail = createGetCultureDetail(cultureRepository);
    const experimentRepository = createSupabaseExperimentCatalogRepository(supabase);
    listExperimentCatalog = createListExperimentCatalog(experimentRepository);
    const batchRepository = createSupabaseBatchRepository(supabase);
    listBatches = createListBatches(batchRepository);
    getBatchDetail = createGetBatchDetail(batchRepository);

    authSubscription = authGateway.onAuthStateChange((event, session) => {
      // INITIAL_SESSION is handled by the explicit getSession() below.
      // TOKEN_REFRESHED does not change the user's organization or catalogue.
      if (event === "INITIAL_SESSION" || event === "TOKEN_REFRESHED") return;
      void reconcileSession(session);
    });

    const session = await authGateway.getSession();
    await reconcileSession(session);
  } catch (error) {
    state.message = error.message || "Initialisation de CultureOps impossible.";
    state.messageType = "error";
    renderAuth();
  }
}

window.addEventListener("pagehide", () => {
  authSubscription?.unsubscribe?.();
}, { once: true });

root.addEventListener("click", event => { const link=event.target.closest("#protocols-nav"); if(!link)return; event.preventDefault(); void openExperimentCatalog(); });

start();
