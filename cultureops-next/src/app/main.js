import { filterCultures } from "../domain/cultures/culture-catalog.js";
import { demoCultureRepository } from "../infrastructure/cultures/demo-culture-repository.js";

const root = document.querySelector("#app");
if (!root) throw new Error("CultureOps Next: application root #app is missing.");

const state = { cultures: [], query: "", materialState: "all" };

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

function render() {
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
          <a class="nav-item disabled" href="#production" aria-disabled="true"><span class="nav-symbol">▤</span> Production</a>
          <a class="nav-item disabled" href="#observations" aria-disabled="true"><span class="nav-symbol">⌁</span> Observations</a>
          <a class="nav-item disabled" href="#protocols" aria-disabled="true"><span class="nav-symbol">≋</span> Protocoles</a>
        </nav>
        <div class="sidebar-bottom">
          <span class="connection-dot"></span>
          <span>Prototype isolé</span>
          <small>v0.1 · Données de démonstration</small>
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
              <p class="intro">Un registre clair des souches, de leur état et de leur traçabilité.</p>
            </div>
            <span class="demo-stamp">DONNÉES DE DÉMONSTRATION</span>
          </div>

          <div class="summary-grid" aria-label="Résumé du catalogue">
            <article class="summary-card"><span class="summary-label">CULTURES RÉFÉRENCÉES</span><strong>${state.cultures.length.toString().padStart(2,"0")}</strong><span class="summary-note">Dans cet aperçu</span></article>
            <article class="summary-card"><span class="summary-label">MATÉRIELS ACTIFS</span><strong>${state.cultures.filter(c => c.materialState === "active").length.toString().padStart(2,"0")}</strong><span class="summary-note">Liés aux cultures</span></article>
            <article class="summary-card"><span class="summary-label">MATÉRIELS ARCHIVÉS</span><strong>${state.cultures.filter(c => c.materialState === "archived").length.toString().padStart(2,"0")}</strong><span class="summary-note">Liés aux cultures</span></article>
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
                <thead><tr><th>CODE CULTURE</th><th>TYPE DE CULTURE</th><th>MATÉRIEL LIÉ</th><th>ÉTAT DU MATÉRIEL</th><th>CRÉATION</th></tr></thead>
                <tbody>
                  ${visible.length ? visible.map(c => `<tr><td class="code-cell">${escapeHtml(c.code)}</td><td class="name-cell">${escapeHtml(c.cultureTypeLabel)}</td><td>${escapeHtml(c.materialCode)}</td><td><span class="status-pill status-${escapeHtml(c.materialState)}">${formatMaterialState(c.materialState)}</span></td><td class="date-cell">${escapeHtml(c.createdAt)}</td></tr>`).join("") : '<tr><td colspan="5" class="empty-state">Aucune culture ne correspond à ces filtres.</td></tr>'}
                </tbody>
              </table>
            </div>
            <footer class="catalog-footer"><span>Les données affichées sont fictives.</span><span>Le raccordement Supabase viendra après validation du contrat de lecture.</span></footer>
          </section>
        </section>
      </main>
    </div>`;

  root.querySelector("#culture-search")?.addEventListener("input", event => {
    state.query = event.currentTarget.value;
    const cursor = event.currentTarget.selectionStart;
    render();
    const input = root.querySelector("#culture-search");
    input.focus();
    input.setSelectionRange(cursor, cursor);
  });
  root.querySelector("#material-state")?.addEventListener("change", event => {
    state.materialState = event.currentTarget.value;
    render();
  });
}

async function start() {
  root.innerHTML = '<div class="loading-state"><span class="loader"></span><p>Préparation du catalogue…</p></div>';
  try {
    state.cultures = await demoCultureRepository.list();
    render();
  } catch {
    root.innerHTML = '<section class="fatal-state" role="alert"><h1>Catalogue indisponible</h1><p>Impossible de charger les données de démonstration.</p></section>';
  }
}

start();
