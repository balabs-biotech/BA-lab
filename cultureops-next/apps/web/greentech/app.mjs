import { createClient } from "https://esm.sh/@supabase/supabase-js@2.57.4";
import { createGreenTechAuth } from "./auth.mjs";
import { createGreenTechI18n } from "./i18n.mjs";
import { buildSatelliteWindow, buildWeatherWindow, createGreenTechData } from "./data.mjs";

const SUPABASE_URL = "https://axcouwiodqsauwnsiotn.supabase.co";
const SUPABASE_PUBLISHABLE_KEY = "sb_publishable_8H4XRh8V07Hlo0WwdfOXwg_2RXRX992";
const $ = (selector) => document.querySelector(selector);
const i18n = createGreenTechI18n();
const nodes = {
  message: $("#auth-message"), form: $("#auth-form"), identity: $("#auth-identity"),
  account: $("#auth-account"), logout: $("#auth-logout"), connection: $("#connection-state"),
  workspaceTitle: $("#workspace-status-title"), workspaceCopy: $("#workspace-status-copy"),
  siteStatus: $("#sites-status"), siteList: $("#sites-list"), siteSummary: $("#site-summary"),
  siteForm: $("#site-form"), weatherSite: $("#weather-site"), weatherLoad: $("#weather-load"),
  weatherStatus: $("#weather-status"), weatherResults: $("#weather-results"),
  siteMetric: $("#metric-sites"), observationMetric: $("#metric-observations"),
  weatherStart: $("#weather-start"), weatherEnd: $("#weather-end"),
  satelliteSite: $("#satellite-site"), satelliteStart: $("#satellite-start"), satelliteEnd: $("#satellite-end"),
  satelliteCloud: $("#satellite-cloud"), satelliteSearch: $("#satellite-search"), satelliteStatus: $("#satellite-status"),
  satelliteScenes: $("#satellite-scenes"), ndviStatus: $("#ndvi-status"), ndviOutput: $("#ndvi-output"),
};
const VARIABLE_LABELS = Object.freeze({
  air_temperature_mean: "Température moyenne de l’air",
  air_temperature_min: "Température minimale de l’air",
  air_temperature_max: "Température maximale de l’air",
  precipitation_corrected: "Précipitations corrigées",
  solar_radiation_all_sky: "Rayonnement solaire global",
  uv_index_daily_mean: "Indice UV moyen quotidien",
  relative_humidity_mean: "Humidité relative moyenne",
  wind_speed_mean: "Vitesse moyenne du vent",
});

const el = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

let activeOrganizationId = "";
let sites = [];
let selectedSiteId = "";
let siteRequest = 0;
let weatherRequest = 0;
let data;
let auth;

function clearWorkspace() {
  nodes.siteStatus.textContent = i18n.t("sites.login");
  nodes.siteList.replaceChildren();
  nodes.siteForm.hidden = true;
  nodes.siteForm.reset();
  nodes.weatherSite.replaceChildren(new Option("Aucun site disponible", ""));
  nodes.weatherSite.disabled = true;
  nodes.weatherLoad.disabled = true;
  nodes.weatherStatus.textContent = i18n.t("weather.login");
  nodes.weatherResults.replaceChildren();
  nodes.satelliteSite.replaceChildren(new Option("Aucun site disponible", ""));
  nodes.satelliteSite.disabled = true;
  nodes.satelliteSearch.disabled = true;
  nodes.satelliteScenes.replaceChildren();
  nodes.satelliteStatus.textContent = i18n.t("satellite.login");
  nodes.ndviStatus.textContent = i18n.t("satellite.login");
  nodes.ndviOutput.replaceChildren();
  satelliteRequest++;
  ndviRequest++;
  if (ndviObjectUrl) URL.revokeObjectURL(ndviObjectUrl);
  ndviObjectUrl = "";
  nodes.siteMetric.textContent = "—";
  nodes.observationMetric.textContent = "—";
  nodes.siteSummary.replaceChildren(
    el("div", "empty-cross", "⌖"),
    el("strong", "", i18n.t("workspace.secure")),
    el("p", "", i18n.t("sites.login")),
  );
  nodes.workspaceTitle.textContent = i18n.t("workspace.secure");
  nodes.workspaceCopy.textContent = i18n.t("workspace.login");
}

function renderAuth(state) {
  const authMessageKeys = { initializing: "auth.checking", checking: "auth.checking", signing_in: "auth.signingIn", signing_out: "auth.signingOut", signed_out: "auth.signedOut", authenticated: "auth.authenticated", error: "auth.error" };
  nodes.message.textContent = i18n.t(authMessageKeys[state.status] || "auth.error");
  nodes.message.dataset.state = state.status;
  nodes.form.hidden = state.status === "authenticated";
  nodes.identity.hidden = state.status !== "authenticated";
  nodes.account.textContent = state.status === "authenticated"
    ? `${state.email || i18n.t("auth.account")}` : "";
  const busy = ["initializing", "checking", "signing_in", "signing_out"].includes(state.status);
  nodes.form.querySelector('button[type="submit"]').disabled = busy;
  nodes.logout.disabled = busy;
  nodes.connection.textContent = state.status === "authenticated" ? i18n.t("auth.session")
    : state.status === "error" ? i18n.t("auth.unavailable") : i18n.t("auth.required");

  if (state.status === "authenticated" && state.organizationId !== activeOrganizationId) {
    activeOrganizationId = state.organizationId;
    nodes.workspaceTitle.textContent = i18n.t("workspace.connected");
    nodes.workspaceCopy.textContent = i18n.t("workspace.loaded");
    nodes.siteForm.hidden = false;
    void refreshSites(state.organizationId);
  } else if (state.status !== "authenticated" && activeOrganizationId) {
    activeOrganizationId = "";
    sites = [];
    selectedSiteId = "";
    siteRequest++;
    weatherRequest++;
    clearWorkspace();
  }
}

function renderSites(records) {
  sites = records;
  nodes.siteMetric.textContent = String(records.length);
  nodes.siteStatus.textContent = records.length
    ? i18n.t("sites.count", { count: records.length })
    : i18n.t("sites.empty");
  nodes.siteList.replaceChildren();
  nodes.weatherSite.replaceChildren(new Option("Choisir un site géoréférencé", ""));
  nodes.satelliteSite.replaceChildren(new Option("Choisir un site géoréférencé", ""));
  let firstMappable = "";

  for (const site of records) {
    const mapped = site.latitude !== null && site.longitude !== null &&
      Number.isFinite(Number(site.latitude)) && Number.isFinite(Number(site.longitude));
    const card = el("article", "site-record");
    const details = el("div");
    details.append(el("strong", "", site.name));
    details.append(el("small", "", `${site.code} · ${site.location_type || "Site"} · ${mapped
      ? `${Number(site.latitude).toFixed(5)}, ${Number(site.longitude).toFixed(5)}`
      : "Coordonnées non renseignées"}`));
    const choose = el("button", "", mapped ? "Voir la météo" : "Coordonnées requises");
    choose.type = "button";
    choose.disabled = !mapped;
    choose.addEventListener("click", () => {
      nodes.weatherSite.value = site.id;
      nodes.satelliteSite.value = site.id;
      selectedSiteId = site.id;
      void loadWeather(site.id);
      $("#observations").scrollIntoView({ behavior: "smooth", block: "start" });
    });
    const coordinateToggle = el("button", "", mapped ? "Modifier coordonnées" : "Renseigner coordonnées");
    coordinateToggle.type = "button";
    coordinateToggle.addEventListener("click", () => { coordinateForm.hidden = !coordinateForm.hidden; });
    const actions = el("div", "site-actions");
    actions.append(choose, coordinateToggle);
    const coordinateForm = document.createElement("form");
    coordinateForm.className = "coordinate-form";
    coordinateForm.hidden = true;
    const latitudeLabel = el("label", "", "Latitude");
    const latitudeInput = document.createElement("input");
    latitudeInput.name = "latitude";
    latitudeInput.type = "number";
    latitudeInput.min = "-90";
    latitudeInput.max = "90";
    latitudeInput.step = "any";
    latitudeInput.required = true;
    latitudeInput.value = mapped ? String(site.latitude) : "";
    latitudeLabel.append(latitudeInput);
    const longitudeLabel = el("label", "", "Longitude");
    const longitudeInput = document.createElement("input");
    longitudeInput.name = "longitude";
    longitudeInput.type = "number";
    longitudeInput.min = "-180";
    longitudeInput.max = "180";
    longitudeInput.step = "any";
    longitudeInput.required = true;
    longitudeInput.value = mapped ? String(site.longitude) : "";
    longitudeLabel.append(longitudeInput);
    const saveCoordinates = el("button", "auth-submit", "Confirmer les coordonnées");
    saveCoordinates.type = "submit";
    const feedback = el("p", "coordinate-feedback", "");
    feedback.setAttribute("role", "status");
    coordinateForm.append(latitudeLabel, longitudeLabel, saveCoordinates, feedback);
    coordinateForm.addEventListener("submit", async (event) => {
      event.preventDefault();
      const fields = new FormData(coordinateForm);
      saveCoordinates.disabled = true;
      feedback.textContent = i18n.t("coordinates.saving");
      try {
        await data.updateSiteCoordinates(activeOrganizationId, site.id, {
          latitude: fields.get("latitude"), longitude: fields.get("longitude"),
        });
        coordinateForm.hidden = true;
        await refreshSites(activeOrganizationId);
        nodes.siteStatus.textContent = i18n.t("coordinates.saved");
      } catch (error) {
        feedback.textContent = error instanceof TypeError ? error.message
          : i18n.t("coordinates.error");
      } finally {
        saveCoordinates.disabled = false;
      }
    });
    card.append(details, actions, coordinateForm);
    nodes.siteList.append(card);
    const option = new Option(`${site.name} · ${site.code}${mapped ? "" : " (sans coordonnées)"}`, site.id);
    option.disabled = !mapped;
    nodes.weatherSite.add(option);
    const satelliteOption = new Option(`${site.name} · ${site.code}`, site.id);
    satelliteOption.disabled = !mapped;
    nodes.satelliteSite.add(satelliteOption);
    if (mapped && !firstMappable) firstMappable = site.id;
  }

  nodes.siteSummary.replaceChildren(
    el("div", "empty-cross", "⌖"),
    el("strong", "", records.length ? `${records.length} site(s) dans votre registre` : "Aucun site enregistré"),
    el("p", "", records.length
      ? "Les sites proviennent de public.locations et restent isolés par organisation."
      : "Enregistrez un site ci-dessous. Les coordonnées ne sont jamais déduites automatiquement."),
  );
  selectedSiteId = firstMappable;
  nodes.weatherSite.value = firstMappable;
  nodes.weatherSite.disabled = !firstMappable;
  nodes.weatherLoad.disabled = !firstMappable;
  nodes.satelliteSite.value = firstMappable;
  nodes.satelliteSite.disabled = !firstMappable;
  nodes.satelliteSearch.disabled = !firstMappable;
  if (firstMappable) void loadWeather(firstMappable);
  else nodes.weatherStatus.textContent = records.length
    ? i18n.t("sites.noCoordinates")
    : i18n.t("sites.addFirst");
}

async function refreshSites(organizationId) {
  const request = ++siteRequest;
  nodes.siteStatus.textContent = i18n.t("sites.loading");
  try {
    const records = await data.loadSites(organizationId);
    if (request !== siteRequest || organizationId !== activeOrganizationId) return;
    renderSites(records);
  } catch {
    if (request === siteRequest) nodes.siteStatus.textContent =
      i18n.t("sites.loadError");
  }
}

function renderWeather(observations) {
  nodes.observationMetric.textContent = String(observations.length);
  nodes.weatherResults.replaceChildren();
  if (!observations.length) {
    nodes.weatherResults.append(el("p", "", i18n.t("weather.empty")));
    return;
  }
  const table = el("table", "weather-table");
  const thead = document.createElement("thead");
  const header = document.createElement("tr");
  for (const label of ["DATE", "VARIABLE", "VALEUR", "RÉSOLUTION", "QUALITÉ", "SOURCE"]) header.append(el("th", "", label));
  thead.append(header);
  table.append(thead);
  const tbody = document.createElement("tbody");
  for (const item of observations) {
    const row = document.createElement("tr");
    const date = item.observed_at
      ? new Date(item.observed_at).toLocaleDateString("fr-FR", { timeZone: "UTC" }) : "—";
    const metadata = item.metadata && typeof item.metadata === "object" ? item.metadata : {};
    const hasValue = item.value !== null && item.value !== undefined && item.value !== "" && Number.isFinite(Number(item.value));
    const value = hasValue
      ? `${new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 2 }).format(Number(item.value))} ${item.unit_code || ""}`.trim() : "—";
    const variable = VARIABLE_LABELS[item.variable_code] || item.variable_code || "—";
    const resolution = item.spatial_resolution_m !== null && item.spatial_resolution_m !== undefined && Number.isFinite(Number(item.spatial_resolution_m))
      ? `≈ ${new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 0 }).format(Number(item.spatial_resolution_m) / 1000)} km` : "—";
    for (const text of [date, variable, value, resolution, item.quality_flag || "non renseignée",
      metadata.source_parameter || item.provider_code || "—"]) row.append(el("td", "", text));
    tbody.append(row);
  }
  table.append(tbody);
  nodes.weatherResults.append(table);
}

async function loadWeather(siteId) {
  const site = sites.find(item => item.id === siteId);
  if (!site || site.latitude === null || site.longitude === null) return;
  const request = ++weatherRequest;
  nodes.weatherStatus.textContent = i18n.t("weather.loading");
  nodes.weatherLoad.disabled = true;
  try {
    const result = await data.loadWeather(siteId, {
      startDate: nodes.weatherStart.value,
      endDate: nodes.weatherEnd.value,
    });
    if (request !== weatherRequest || siteId !== selectedSiteId) return;
    renderWeather(result.observations);
    if (result.refreshError) {
      nodes.weatherStatus.textContent = result.observations.length
        ? `Cache disponible : ${result.observations.length} observation(s). Actualisation indisponible ; données enregistrées affichées.`
        : "NASA POWER est indisponible et aucune donnée en cache n’a été trouvée.";
    } else {
      nodes.weatherStatus.textContent = `${result.observations.length} observation(s) · ${result.refresh?.cached ? "cache vérifié" : "actualisation terminée"} · NASA POWER / POWER DAILY AGRO · temps solaire local source, horodatage UTC · estimations sur grille, pas des mesures locales.`;
    }
  } catch {
    if (request !== weatherRequest) return;
    nodes.weatherStatus.textContent = i18n.t("weather.error");
    nodes.weatherResults.replaceChildren();
    nodes.observationMetric.textContent = "—";
  } finally {
    if (request === weatherRequest) nodes.weatherLoad.disabled = !selectedSiteId;
  }
}


function initWeatherDates() {
  const window = buildWeatherWindow();
  nodes.weatherStart.value = window.startDate;
  nodes.weatherEnd.value = window.endDate;
}

function initSatelliteDates() {
  const window = buildSatelliteWindow();
  nodes.satelliteStart.value = window.startDate;
  nodes.satelliteEnd.value = window.endDate;
}

async function loadSatelliteScenes() {
  const siteId = nodes.satelliteSite.value;
  if (!siteId) return;
  const request = ++satelliteRequest;
  nodes.satelliteSearch.disabled = true;
  nodes.satelliteStatus.textContent = i18n.t("satellite.searching")
  nodes.satelliteScenes.replaceChildren();
  try {
    const catalogue = await data.searchSatellite(siteId, {
      startDate: nodes.satelliteStart.value,
      endDate: nodes.satelliteEnd.value,
    }, {
      maxCloudCover: Number(nodes.satelliteCloud.value),
      limit: 10,
    });
    if (request !== satelliteRequest || siteId !== nodes.satelliteSite.value) return;
    nodes.satelliteStatus.textContent = `${catalogue.scenes_found} scène(s) Sentinel-2 L2A · ${catalogue.provider} · couverture nuageuse maximale ${catalogue.max_cloud_cover_percent}%.`;
    if (!catalogue.scenes.length) {
      nodes.satelliteScenes.append(el("p", "", i18n.t("satellite.empty")));
      return;
    }
    for (const scene of catalogue.scenes) {
      const date = scene.acquired_at ? scene.acquired_at.slice(0, 10) : "";
      const card = el("article", "scene-record");
      const details = el("div");
      const cloud = scene.cloud_cover_percent !== null && scene.cloud_cover_percent !== undefined && Number.isFinite(Number(scene.cloud_cover_percent))
        ? `${Number(scene.cloud_cover_percent).toFixed(1)} % de couverture nuageuse`
        : i18n.t("satellite.cloudUnknown");
      details.append(el("strong", "", date || scene.id || "Acquisition Sentinel-2"));
      details.append(el("small", "", `${scene.platform || scene.constellation || "Sentinel-2"} · ${cloud} · ${scene.id || "identifiant indisponible"}`));
      const actions = el("div", "scene-actions");
      if (scene.browser_url && scene.browser_url.startsWith("https://browser.dataspace.copernicus.eu/")) {
        const link = el("a", "", i18n.t("satellite.open"));
        link.href = scene.browser_url;
        link.target = "_blank";
        link.rel = "noopener noreferrer";
        actions.append(link);
      }
      const preview = el("button", "", i18n.t("satellite.ndvi"));
      preview.type = "button";
      preview.disabled = !date;
      preview.addEventListener("click", () => void loadNdviPreview(siteId, date, preview));
      actions.append(preview);
      card.append(details, actions);
      nodes.satelliteScenes.append(card);
    }
  } catch (error) {
    if (request !== satelliteRequest) return;
    nodes.satelliteStatus.textContent = error instanceof TypeError
      ? error.message
      : i18n.t("satellite.error");
  } finally {
    if (request === satelliteRequest) nodes.satelliteSearch.disabled = !nodes.satelliteSite.value;
  }
}

async function loadNdviPreview(siteId, date, trigger) {
  const request = ++ndviRequest;
  trigger.disabled = true;
  nodes.ndviStatus.textContent = i18n.t("ndvi.calculating", { date });
  nodes.ndviOutput.replaceChildren();
  try {
    const result = await data.previewNdvi(siteId, date, "ndvi");
    if (request !== ndviRequest || siteId !== nodes.satelliteSite.value) return;
    if (ndviObjectUrl) URL.revokeObjectURL(ndviObjectUrl);
    ndviObjectUrl = URL.createObjectURL(result.blob);
    const image = document.createElement("img");
    image.src = ndviObjectUrl;
    image.alt = `Aperçu NDVI Sentinel-2 pour le ${date}`;
    const stats = el("div", "ndvi-stats");
    stats.append(el("span", "", i18n.t("ndvi.mean")));
    stats.append(el("strong", "", Number.isFinite(result.stats.mean_ndvi)
      ? Number(result.stats.mean_ndvi).toFixed(3) : "—"));
    stats.append(el("span", "", `Pixels valides : ${Number.isFinite(result.stats.valid_pixel_percent) ? result.stats.valid_pixel_percent + " %" : "—"}`));
    stats.append(el("span", "", `Nuages scène : ${Number.isFinite(result.stats.cloud_cover_scene_percent) ? result.stats.cloud_cover_scene_percent + " %" : "—"}`));
    stats.append(el("span", "", `Masque nuages SCL : ${result.stats.cloud_mask_applied ? "appliqué" : "non disponible"}`));
    stats.append(el("small", "", result.source || "Sentinel-2 L2A · Earth Search"));
    nodes.ndviOutput.append(image, stats);
    nodes.ndviStatus.textContent = `Aperçu calculé · acquisition ${result.acquiredAt || date}. Fenêtre de contexte autour du point du site, non parcellaire.`;
  } catch (error) {
    if (request !== ndviRequest) return;
    nodes.ndviStatus.textContent = `Aperçu indisponible : ${error.message || "erreur de traitement Sentinel-2"}.`;
  } finally {
    trigger.disabled = false;
  }
}

if (!window.crypto?.subtle || !nodes.form || !nodes.message || !window.fetch) {
  nodes.message.textContent = "Ce navigateur ne permet pas d’établir une session sécurisée.";
  nodes.message.dataset.state = "error";
} else {
  const client = createClient(SUPABASE_URL, SUPABASE_PUBLISHABLE_KEY, {
    auth: { persistSession: false, autoRefreshToken: true, detectSessionInUrl: false },
  });
  data = createGreenTechData(client, { supabaseUrl: SUPABASE_URL, publishableKey: SUPABASE_PUBLISHABLE_KEY });
  initWeatherDates();
  initSatelliteDates();
  auth = createGreenTechAuth(client, renderAuth);

  nodes.form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const fields = new FormData(nodes.form);
    await auth.signIn(String(fields.get("email") || ""), String(fields.get("password") || ""));
    if (auth.getState().status === "authenticated") nodes.form.reset();
  });
  nodes.logout.addEventListener("click", () => void auth.signOut());

  nodes.siteForm.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (!activeOrganizationId) return;
    const fields = new FormData(nodes.siteForm);
    const button = nodes.siteForm.querySelector('button[type="submit"]');
    button.disabled = true;
    nodes.siteStatus.textContent = i18n.t("sites.loading");
    try {
      await data.createSite(activeOrganizationId, {
        code: fields.get("code"), name: fields.get("name"),
        locationType: fields.get("locationType"),
        latitude: fields.get("latitude"), longitude: fields.get("longitude"),
      });
      nodes.siteForm.reset();
      await refreshSites(activeOrganizationId);
      nodes.siteStatus.textContent = i18n.t("site.saved", { name: fields.get("name") });
    } catch (error) {
      nodes.siteStatus.textContent = error instanceof TypeError ? error.message
        : i18n.t("site.saveError");
    } finally {
      button.disabled = false;
    }
  });

  nodes.weatherSite.addEventListener("change", () => {
    selectedSiteId = nodes.weatherSite.value;
    nodes.weatherLoad.disabled = !selectedSiteId;
    if (selectedSiteId) void loadWeather(selectedSiteId);
  });
  nodes.weatherLoad.addEventListener("click", () => {
    if (selectedSiteId) void loadWeather(selectedSiteId);
  });
  nodes.satelliteSearch.addEventListener("click", () => void loadSatelliteScenes());
  nodes.satelliteSite.addEventListener("change", () => {
    nodes.satelliteScenes.replaceChildren();
    nodes.satelliteStatus.textContent = i18n.t("satellite.select");
    nodes.satelliteSearch.disabled = !nodes.satelliteSite.value;
    nodes.ndviOutput.replaceChildren();
    if (ndviObjectUrl) URL.revokeObjectURL(ndviObjectUrl);
    ndviObjectUrl = "";
  });

  void auth.initialize().catch(() => renderAuth({
    status: "error", message: "Le service d’identité est momentanément indisponible.",
  }));
  window.addEventListener("pagehide", () => void auth.dispose(), { once: true });
}
