import { filterCultures } from "../domain/cultures/culture-catalog.js";
import { createListCultures } from "../application/cultures/list-cultures.js";
import { createGetCultureDetail } from "../application/cultures/get-culture-detail.js";
import { filterBatches } from "../domain/batches/batch-catalog.js";
import { createListBatches } from "../application/batches/list-batches.js";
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
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">≋</span> Protocoles</span>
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
        const details = item.details && Object.keys(item.details).length
          ? `<p class="activity-detail">${escapeHtml(Object.entries(item.details).map(([key,val]) => `${key}: ${typeof val === "string" ? val : JSON.stringify(val)}`).join(" · "))}</p>`
          : "";
        return `<article class="activity-item">
          <span class="activity-icon" aria-hidden="true">${activityIcons[item.kind] ?? "•"}</span>
          <div class="activity-main"><div class="activity-meta"><strong>${escapeHtml(activityLabels[item.kind] ?? item.kind)} · ${escapeHtml(item.code)}</strong><time>${escapeHtml(formatDate(item.occurredAt))}</time></div>${value}${details}</div>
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
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">≋</span> Protocoles</span>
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
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">≋</span> Protocoles</span>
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
              <tbody>${visible.length ? visible.map(b=>`<tr><td class="code-cell">${escapeHtml(b.code)}</td><td class="name-cell">${escapeHtml(b.name)}</td><td>${escapeHtml(b.type)}</td><td><span class="status-pill">${escapeHtml(statusLabel(b.status))}</span></td><td>${escapeHtml(b.currentStage ?? "—")}</td><td>${b.completedStageCount}/${b.stageCount}</td><td>${b.quantityPlanned == null ? "—" : escapeHtml(b.quantityPlanned)} ${escapeHtml(b.quantityUnitCode ?? "")}</td><td class="date-cell">${escapeHtml(formatDate(b.startedAt ?? b.plannedAt))}</td></tr>`).join("") : '<tr><td colspan="8" class="empty-state">Aucun lot ne correspond à ces filtres.</td></tr>'}</tbody>
            </table></div>
            <footer class="catalog-footer"><span>Lecture seule · aucune donnée modifiée.</span><span>Lots et étapes filtrés par les politiques RLS Supabase.</span></footer>
          </section>
        </section>
      </main>
    </div>`;
  root.querySelector("#cultures-nav")?.addEventListener("click", event=>{event.preventDefault();state.view="catalog";renderCatalog();});
  root.querySelector("#batch-search")?.addEventListener("input",event=>{state.batchQuery=event.currentTarget.value;const pos=event.currentTarget.selectionStart;renderProductionCatalog();const input=root.querySelector("#batch-search");input.focus();input.setSelectionRange(pos,pos);});
  root.querySelector("#batch-status")?.addEventListener("change",event=>{state.batchStatus=event.currentTarget.value;renderProductionCatalog();});
  root.querySelector("#sign-out")?.addEventListener("click",async event=>{event.currentTarget.disabled=true;try{await authGateway.signOut();}catch(error){state.message=error.message||"Déconnexion impossible.";state.messageType="error";event.currentTarget.disabled=false;}});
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
    listBatches = createListBatches(createSupabaseBatchRepository(supabase));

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

start();
