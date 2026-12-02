import { filterCultures } from "../domain/cultures/culture-catalog.js";
import { createListCultures } from "../application/cultures/list-cultures.js";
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
  query: "",
  materialState: "all",
  message: "",
  messageType: "info"
};

let authRevision = 0;
let authSubscription = null;
let authGateway;
let listCultures;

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
          <span class="nav-item disabled" aria-disabled="true"><span class="nav-symbol">▤</span> Production</span>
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
                  ${visible.length ? visible.map(c => `<tr><td class="code-cell">${escapeHtml(c.code)}</td><td class="name-cell">${escapeHtml(c.cultureTypeLabel)}</td><td>${escapeHtml(c.materialCode)}</td><td><span class="status-pill status-${escapeHtml(c.materialState)}">${escapeHtml(formatMaterialState(c.materialState))}</span></td><td>${c.generation == null ? "—" : escapeHtml(c.generation)}</td><td class="date-cell">${escapeHtml(formatDate(c.createdAt))}</td></tr>`).join("") : '<tr><td colspan="6" class="empty-state">Aucune culture ne correspond à ces filtres.</td></tr>'}
                </tbody>
              </table>
            </div>
            <footer class="catalog-footer"><span>Lecture seule · aucune donnée modifiée.</span><span>Accès filtré par les politiques RLS Supabase.</span></footer>
          </section>
        </section>
      </main>
    </div>`;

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

async function reconcileSession(session) {
  const revision = ++authRevision;
  state.session = session;
  state.organization = null;
  state.cultures = [];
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

    authSubscription = authGateway.onAuthStateChange((_event, session) => {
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
