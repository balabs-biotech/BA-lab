import { createClient } from "https://esm.sh/@supabase/supabase-js@2.57.4";
import { createGreenTechAuth } from "./auth.mjs";
import { createGreenTechI18n } from "./i18n.mjs";
import { buildSatelliteWindow, buildWeatherWindow, createGreenTechData } from "./data.mjs";
import { buildGreenTechAssistantPrompt, parseGreenTechAssistantImport, validateGreenTechAssistantReferences } from "./assistant-import.mjs";
import { buildGreenTechEnvironmentalTimeline } from "./environmental-timeline.mjs";
import { hasGreenTechSiteContextChanged } from "./site-context.mjs";

const SUPABASE_URL = "https://axcouwiodqsauwnsiotn.supabase.co";
const SUPABASE_PUBLISHABLE_KEY = "sb_publishable_8H4XRh8V07Hlo0WwdfOXwg_2RXRX992";
const $ = (selector) => document.querySelector(selector);
const i18n = createGreenTechI18n();
const nodes = {
  message: $("#auth-message"), form: $("#auth-form"), identity: $("#auth-identity"),
  account: $("#auth-account"), logout: $("#auth-logout"), connection: $("#connection-state"),
  workspaceTitle: $("#workspace-status-title"), workspaceCopy: $("#workspace-status-copy"),
  siteStatus: $("#sites-status"), siteList: $("#sites-list"), siteSummary: $("#site-summary"),
  siteForm: $("#site-form"),
  fieldNoteForm: $("#field-note-form"), fieldNoteSite: $("#field-note-site"),
  fieldNoteFilterCategory: $("#field-note-filter-category"), fieldNoteFilterOrigin: $("#field-note-filter-origin"),
  fieldNoteStatus: $("#field-note-status"), fieldNoteList: $("#field-note-list"),
  assistantPrompt: $("#assistant-prompt"), assistantCopyPrompt: $("#assistant-copy-prompt"),
  assistantJson: $("#assistant-json"), assistantValidate: $("#assistant-validate"),
  assistantImport: $("#assistant-import"), assistantPreview: $("#assistant-preview"),
  weatherSite: $("#weather-site"), weatherLoad: $("#weather-load"),
  weatherStatus: $("#weather-status"), weatherResults: $("#weather-results"),
  timelineSite: $("#timeline-site"), timelineLoad: $("#timeline-load"), timelineStatus: $("#timeline-status"), timelineList: $("#timeline-list"),
  siteMetric: $("#metric-sites"), observationMetric: $("#metric-observations"),
  weatherStart: $("#weather-start"), weatherEnd: $("#weather-end"),
  satelliteSite: $("#satellite-site"), satelliteStart: $("#satellite-start"), satelliteEnd: $("#satellite-end"),
  satelliteCloud: $("#satellite-cloud"), satelliteSearch: $("#satellite-search"), satelliteStatus: $("#satellite-status"),
  satelliteScenes: $("#satellite-scenes"), ndviStatus: $("#ndvi-status"), ndviOutput: $("#ndvi-output"),
};


const el = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
};

function showRetryStatus(node, message, onRetry) {
  const retry = el("button", "status-retry", i18n.t("common.retry"));
  retry.type = "button";
  retry.addEventListener("click", () => {
    retry.disabled = true;
    onRetry();
  });
  node.replaceChildren(document.createTextNode(message + " "), retry);
}

let activeOrganizationId = "";
let sites = [];
let selectedSiteId = "";
let activeSiteContext = null;
let siteRequest = 0;
let weatherRequest = 0;
let fieldNoteRequest = 0;
let data;
let auth;
let validatedAssistantImport = null;
let currentFieldNotes = [];
let timelineRequest = 0;
let satelliteRequest = 0;
let ndviRequest = 0;
let ndviObjectUrl = "";
let currentSatelliteSiteId = "";
let currentSatelliteScenes = [];

function syncSiteSelectors(locationId) {
  const site = sites.find((item) => item.id === locationId);
  if (!site) return null;
  const mapped = site.latitude !== null && site.longitude !== null &&
    Number.isFinite(Number(site.latitude)) && Number.isFinite(Number(site.longitude));
  const siteChanged = hasGreenTechSiteContextChanged(activeSiteContext, site);
  activeSiteContext = { id: site.id, latitude: site.latitude, longitude: site.longitude };
  if (siteChanged) {
    weatherRequest++;
    timelineRequest++;
    nodes.weatherResults.replaceChildren();
    nodes.observationMetric.textContent = "—";
    nodes.weatherStatus.textContent = mapped ? i18n.t("weather.loading") : i18n.t("sites.noCoordinates");
    nodes.timelineList.replaceChildren();
    nodes.timelineStatus.textContent = i18n.t("timeline.loading");
  }
  const satelliteSiteChanged = nodes.satelliteSite.value !== locationId;
  if (siteChanged || satelliteSiteChanged) {
    satelliteRequest++;
    if (siteChanged || currentSatelliteSiteId !== locationId) {
      currentSatelliteSiteId = "";
      currentSatelliteScenes = [];
      nodes.satelliteScenes.replaceChildren();
      nodes.satelliteStatus.textContent = i18n.t("satellite.select");
      nodes.ndviOutput.replaceChildren();
      if (ndviObjectUrl) URL.revokeObjectURL(ndviObjectUrl);
      ndviObjectUrl = "";
      ndviRequest++;
    }
  }
  nodes.fieldNoteSite.value = locationId;
  nodes.timelineSite.value = locationId;
  nodes.weatherSite.value = mapped ? locationId : "";
  nodes.satelliteSite.value = mapped ? locationId : "";
  selectedSiteId = mapped ? locationId : "";
  nodes.weatherLoad.disabled = !mapped;
  nodes.satelliteSearch.disabled = !mapped;
  return site;
}

function clearWorkspace() {
  activeSiteContext = null;
  nodes.siteStatus.textContent = i18n.t("sites.login");
  nodes.siteList.replaceChildren();
  nodes.siteForm.hidden = true;
  nodes.siteForm.reset();
  nodes.fieldNoteForm.reset();
  nodes.fieldNoteSite.replaceChildren(new Option(i18n.t("sites.empty"), ""));
  nodes.fieldNoteSite.disabled = true;
  nodes.fieldNoteList.replaceChildren();
  currentFieldNotes = [];
  fieldNoteRequest++;
  nodes.fieldNoteFilterCategory.value = "all";
  nodes.fieldNoteFilterOrigin.value = "all";
  nodes.fieldNoteStatus.textContent = i18n.t("sites.login");
  validatedAssistantImport = null;
  if (nodes.assistantImport) nodes.assistantImport.disabled = true;
  nodes.weatherSite.replaceChildren(new Option(i18n.t("sites.empty"), ""));
  nodes.weatherSite.disabled = true;
  nodes.weatherLoad.disabled = true;
  nodes.weatherStatus.textContent = i18n.t("weather.login");
  nodes.weatherResults.replaceChildren();
  nodes.timelineSite.replaceChildren(new Option(i18n.t("sites.empty"), ""));
  nodes.timelineSite.disabled = true;
  nodes.timelineLoad.disabled = true;
  nodes.timelineStatus.textContent = i18n.t("sites.login");
  nodes.timelineList.replaceChildren();
  timelineRequest++;
  nodes.satelliteSite.replaceChildren(new Option(i18n.t("satellite.noSites"), ""));
  nodes.satelliteSite.disabled = true;
  nodes.satelliteSearch.disabled = true;
  nodes.satelliteScenes.replaceChildren();
  currentSatelliteSiteId = "";
  currentSatelliteScenes = [];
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
  if (state.status === "error") {
    nodes.message.setAttribute("role", "alert");
    nodes.message.setAttribute("aria-live", "assertive");
    nodes.message.focus();
  } else {
    nodes.message.setAttribute("role", "status");
    nodes.message.setAttribute("aria-live", "polite");
  }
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
    if (validatedAssistantImport) nodes.assistantImport.disabled = false;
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
  const previousSiteId = [nodes.timelineSite.value, nodes.fieldNoteSite.value, selectedSiteId]
    .find((id) => id && records.some((site) => site.id === id)) || "";
  sites = records;
  nodes.siteMetric.textContent = String(records.length);
  nodes.siteStatus.textContent = records.length
    ? i18n.t("sites.count", { count: records.length })
    : i18n.t("sites.empty");
  nodes.siteList.replaceChildren();
  nodes.weatherSite.replaceChildren(new Option(i18n.t("site.selectMapped"), ""));
  nodes.satelliteSite.replaceChildren(new Option(i18n.t("satellite.chooseSite"), ""));
  nodes.fieldNoteSite.replaceChildren(new Option(i18n.t("sites.empty"), ""));
  nodes.timelineSite.replaceChildren(new Option(i18n.t("sites.empty"), ""));
  let firstMappable = "";

  for (const site of records) {
    const mapped = site.latitude !== null && site.longitude !== null &&
      Number.isFinite(Number(site.latitude)) && Number.isFinite(Number(site.longitude));
    const card = el("article", "site-record");
    const details = el("div");
    details.append(el("strong", "", site.name));
    details.append(el("small", "", `${site.code} · ${i18n.t(`site.type.${site.location_type}`, {}) !== `site.type.${site.location_type}` ? i18n.t(`site.type.${site.location_type}`) : i18n.t("site.type.other")} · ${mapped
      ? `${Number(site.latitude).toFixed(5)}, ${Number(site.longitude).toFixed(5)}`
      : i18n.t("satellite.coordinatesMissing")}`));
    const choose = el("button", "", mapped ? i18n.t("site.chooseWeather") : i18n.t("site.coordinatesRequired"));
    choose.type = "button";
    choose.disabled = !mapped;
    choose.addEventListener("click", () => {
      syncSiteSelectors(site.id);
      void refreshFieldNotes(site.id);
      void loadEnvironmentalTimeline(site.id);
      $("#observations").scrollIntoView({ behavior: "smooth", block: "start" });
    });
    const coordinateToggle = el("button", "", mapped ? i18n.t("site.editCoordinates") : i18n.t("site.addCoordinates"));
    coordinateToggle.type = "button";
    coordinateToggle.addEventListener("click", () => { coordinateForm.hidden = !coordinateForm.hidden; });
    const actions = el("div", "site-actions");
    actions.append(choose, coordinateToggle);
    const coordinateForm = document.createElement("form");
    coordinateForm.className = "coordinate-form";
    coordinateForm.hidden = true;
    const latitudeLabel = el("label", "", i18n.t("site.latitude"));
    const latitudeInput = document.createElement("input");
    latitudeInput.name = "latitude";
    latitudeInput.type = "number";
    latitudeInput.min = "-90";
    latitudeInput.max = "90";
    latitudeInput.step = "any";
    latitudeInput.required = true;
    latitudeInput.value = mapped ? String(site.latitude) : "";
    latitudeLabel.append(latitudeInput);
    const longitudeLabel = el("label", "", i18n.t("site.longitude"));
    const longitudeInput = document.createElement("input");
    longitudeInput.name = "longitude";
    longitudeInput.type = "number";
    longitudeInput.min = "-180";
    longitudeInput.max = "180";
    longitudeInput.step = "any";
    longitudeInput.required = true;
    longitudeInput.value = mapped ? String(site.longitude) : "";
    longitudeLabel.append(longitudeInput);
    const saveCoordinates = el("button", "auth-submit", i18n.t("site.confirmCoordinates"));
    saveCoordinates.type = "submit";
    const feedback = el("p", "coordinate-feedback", "");
    feedback.setAttribute("role", "status");
    feedback.setAttribute("aria-live", "polite");
    feedback.setAttribute("tabindex", "-1");
    coordinateForm.append(latitudeLabel, longitudeLabel, saveCoordinates, feedback);
    coordinateForm.addEventListener("submit", async (event) => {
      event.preventDefault();
      const fields = new FormData(coordinateForm);
      saveCoordinates.disabled = true;
      feedback.setAttribute("role", "status");
      feedback.setAttribute("aria-live", "polite");
      feedback.textContent = i18n.t("coordinates.saving");
      try {
        await data.updateSiteCoordinates(activeOrganizationId, site.id, {
          latitude: fields.get("latitude"), longitude: fields.get("longitude"),
        });
        coordinateForm.hidden = true;
        await refreshSites(activeOrganizationId);
        nodes.siteStatus.textContent = i18n.t("coordinates.saved");
      } catch (error) {
        feedback.setAttribute("role", "alert");
        feedback.setAttribute("aria-live", "assertive");
        feedback.textContent = error instanceof TypeError ? error.message
          : i18n.t("coordinates.error");
        feedback.focus();
      } finally {
        saveCoordinates.disabled = false;
      }
    });
    card.append(details, actions, coordinateForm);
    nodes.siteList.append(card);
    const option = new Option(`${site.name} · ${site.code}${mapped ? "" : i18n.t("site.noCoordinatesSuffix")}`, site.id);
    option.disabled = !mapped;
    nodes.weatherSite.add(option);
    nodes.fieldNoteSite.add(new Option(`${site.name} · ${site.code}`, site.id));
    nodes.timelineSite.add(new Option(`${site.name} · ${site.code}`, site.id));
    const satelliteOption = new Option(`${site.name} · ${site.code}`, site.id);
    satelliteOption.disabled = !mapped;
    nodes.satelliteSite.add(satelliteOption);
    if (mapped && !firstMappable) firstMappable = site.id;
  }

  nodes.siteSummary.replaceChildren(
    el("div", "empty-cross", "⌖"),
    el("strong", "", records.length ? i18n.t("sites.count", { count: records.length }) : i18n.t("sites.empty")),
    el("p", "", records.length
      ? i18n.t("workspace.loaded")
      : i18n.t("sites.addFirst")),
  );
  const activeSiteId = previousSiteId || firstMappable || records[0]?.id || "";
  nodes.fieldNoteSite.disabled = records.length === 0;
  nodes.timelineSite.disabled = !activeSiteId;
  nodes.timelineLoad.disabled = !activeSiteId;
  nodes.weatherSite.disabled = !firstMappable;
  nodes.satelliteSite.disabled = !firstMappable;
  if (activeSiteId) {
    syncSiteSelectors(activeSiteId);
    void refreshFieldNotes(activeSiteId);
    void loadEnvironmentalTimeline(activeSiteId);
  } else {
    fieldNoteRequest++;
    timelineRequest++;
    satelliteRequest++;
    ndviRequest++;
    nodes.fieldNoteList.replaceChildren();
    nodes.fieldNoteStatus.textContent = i18n.t("fieldNotes.empty");
    nodes.timelineList.replaceChildren();
    nodes.timelineStatus.textContent = i18n.t("timeline.empty");
    activeSiteContext = null;
    selectedSiteId = "";
    nodes.weatherResults.replaceChildren();
    nodes.observationMetric.textContent = "—";
    nodes.weatherStatus.textContent = i18n.t("sites.noCoordinates");
    nodes.satelliteSite.value = "";
    nodes.satelliteScenes.replaceChildren();
    currentSatelliteSiteId = "";
    currentSatelliteScenes = [];
    nodes.satelliteStatus.textContent = i18n.t("satellite.select");
    nodes.ndviOutput.replaceChildren();
    nodes.ndviStatus.textContent = i18n.t("satellite.select");
    if (ndviObjectUrl) URL.revokeObjectURL(ndviObjectUrl);
    ndviObjectUrl = "";
  }
  if (!firstMappable) nodes.weatherStatus.textContent = records.length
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
    if (request === siteRequest && organizationId === activeOrganizationId) {
      showRetryStatus(nodes.siteStatus, i18n.t("sites.loadError"), () => refreshSites(organizationId));
    }
  }
}


function renderFieldNotes(records = currentFieldNotes) {
  currentFieldNotes = records;
  nodes.fieldNoteList.replaceChildren();
  const categoryFilter = nodes.fieldNoteFilterCategory.value || "all";
  const originFilter = nodes.fieldNoteFilterOrigin.value || "all";
  const visibleNotes = currentFieldNotes.filter((note) =>
    (categoryFilter === "all" || note.category === categoryFilter) &&
    (originFilter === "all" || note.input_method === originFilter));
  if (!visibleNotes.length) {
    nodes.fieldNoteList.append(el("p", "", currentFieldNotes.length
      ? i18n.t("fieldNotes.filterEmpty")
      : i18n.t("fieldNotes.empty")));
    return;
  }
  for (const note of visibleNotes) {
    const card = el("article", "field-note-record");
    const heading = el("div", "field-note-heading");
    heading.append(el("strong", "", note.title));
    const date = note.observed_at
      ? new Date(note.observed_at).toLocaleDateString(i18n.locale, { timeZone: "UTC" })
      : "—";
    const time = document.createElement("time");
    time.textContent = date;
    if (note.observed_at) time.dateTime = note.observed_at;
    heading.append(time);
    card.append(heading);
    card.append(el("p", "", note.description));
    card.append(el("small", "field-note-provenance",
      i18n.t(`fieldNotes.category.${note.category}`)));
    const originClass = note.input_method === "external_llm"
      ? "field-note-origin field-note-origin--external"
      : "field-note-origin field-note-origin--manual";
    card.append(el("small", originClass,
      i18n.t(note.input_method === "external_llm" ? "fieldNotes.originExternal" : "fieldNotes.originManual")));
    nodes.fieldNoteList.append(card);
  }
}

async function refreshFieldNotes(locationId) {
  const request = ++fieldNoteRequest;
  if (!activeOrganizationId || !locationId) return;
  const organizationId = activeOrganizationId;
  currentFieldNotes = [];
  nodes.fieldNoteList.replaceChildren();
  nodes.fieldNoteStatus.textContent = i18n.t("fieldNotes.loading");
  try {
    const records = await data.loadFieldNotes(organizationId, locationId);
    if (request !== fieldNoteRequest || locationId !== nodes.fieldNoteSite.value || organizationId !== activeOrganizationId) return;
    renderFieldNotes(records);
    nodes.fieldNoteStatus.textContent = "";
  } catch {
    if (request === fieldNoteRequest && locationId === nodes.fieldNoteSite.value && organizationId === activeOrganizationId) {
      showRetryStatus(nodes.fieldNoteStatus, i18n.t("fieldNotes.error"), () => refreshFieldNotes(locationId));
    }
  }
}

function renderEnvironmentalTimeline({ fieldNotes = [], weatherObservations = [], satelliteScenes = [] } = {}) {
  const entries = buildGreenTechEnvironmentalTimeline({ fieldNotes, weatherObservations, satelliteScenes });
  nodes.timelineList.replaceChildren();
  if (!entries.length) {
    nodes.timelineList.append(el("p", "", i18n.t("timeline.empty")));
    return;
  }
  for (const item of entries) {
    const card = el("article", `timeline-entry timeline-entry--${item.type}`);
    const heading = el("div", "timeline-entry-heading");
    const time = document.createElement("time");
    time.dateTime = item.timestamp;
    time.textContent = item.dateBasis === "acquisition_date"
      ? new Date(item.timestamp).toLocaleDateString(i18n.locale, { dateStyle: "medium", timeZone: "UTC" })
      : new Date(item.timestamp).toLocaleString(i18n.locale, {
        dateStyle: "medium", timeStyle: "short", timeZone: "UTC",
      }) + " UTC";
    heading.append(time);
    const sourceLabel = item.type === "weather"
      ? i18n.t("timeline.weather")
      : item.type === "satellite_scene"
        ? i18n.t("timeline.satellite")
        : i18n.t(item.provenance.inputMethod === "external_llm" ? "timeline.external" : "timeline.manual");
    heading.append(el("small", "timeline-source", sourceLabel));
    card.append(heading);
    if (item.dateBasis === "recorded_at") {
      card.append(el("small", "timeline-date-note", i18n.t("timeline.recordedDate")));
    }
    if (item.type === "field_note") {
      card.append(el("strong", "", item.title));
      card.append(el("p", "", item.description));
      card.append(el("small", "timeline-category", i18n.t(`fieldNotes.category.${item.category}`)));
    } else if (item.type === "weather") {
      const key = `weather.variable.${item.title}`;
      const variable = i18n.t(key) === key ? item.title : i18n.t(key);
      const hasValue = item.value !== null && item.value !== "" && Number.isFinite(Number(item.value));
      const value = hasValue
        ? `${new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 2 }).format(Number(item.value))} ${item.unit || ""}`.trim()
        : "—";
      card.append(el("strong", "", variable));
      card.append(el("p", "timeline-value", value));
      const details = [item.provenance.provider, item.provenance.dataset].filter(Boolean);
      if (item.spatialResolutionM !== null) {
        details.push(i18n.t("timeline.resolution", {
          value: new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 0 }).format(item.spatialResolutionM / 1000),
        }));
      }
      if (item.quality) details.push(item.quality);
      card.append(el("small", "timeline-category", details.join(" · ")));
    } else {
      card.append(el("strong", "", item.title));
      card.append(el("p", "timeline-category", item.description));
      if (item.value !== null) {
        card.append(el("p", "timeline-value", `${new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 1 }).format(item.value)} ${item.unit || ""}`));
      }
      if (item.dateBasis === "acquisition_date") {
        card.append(el("small", "timeline-date-note", i18n.t("timeline.acquisitionDateOnly")));
      }
      card.append(el("small", "timeline-date-note", i18n.t("timeline.satelliteNotPersisted")));
      if (item.sourceUrl) {
        const link = el("a", "timeline-source-link", i18n.t("timeline.openScene"));
        link.href = item.sourceUrl;
        link.target = "_blank";
        link.rel = "noopener noreferrer";
        card.append(link);
      }
    }
    nodes.timelineList.append(card);
  }
}

// Keep field reports and provider estimates independent while presenting one dated view.
async function loadEnvironmentalTimeline(locationId) {
  const request = ++timelineRequest;
  const site = sites.find((item) => item.id === locationId);
  if (!site || !activeOrganizationId) return;
  nodes.timelineStatus.setAttribute("role", "status");
  nodes.timelineStatus.setAttribute("aria-live", "polite");
  nodes.timelineStatus.textContent = i18n.t("timeline.loading");
  nodes.timelineLoad.disabled = true;
  const noteTask = data.loadFieldNotes(activeOrganizationId, locationId);
  const weatherTask = site.latitude !== null && site.longitude !== null
    ? data.loadWeather(locationId, { startDate: nodes.weatherStart.value, endDate: nodes.weatherEnd.value })
    : Promise.resolve({ observations: [] });
  const [notesResult, weatherResult] = await Promise.allSettled([noteTask, weatherTask]);
  if (request !== timelineRequest || locationId !== nodes.timelineSite.value || !activeOrganizationId) return;
  const fieldNotes = notesResult.status === "fulfilled" ? notesResult.value : [];
  const weatherObservations = weatherResult.status === "fulfilled" ? weatherResult.value.observations : [];
  const satelliteScenes = currentSatelliteSiteId === locationId ? currentSatelliteScenes : [];
  renderEnvironmentalTimeline({ fieldNotes, weatherObservations, satelliteScenes });
  if (locationId === selectedSiteId && weatherResult.status === "fulfilled") {
    nodes.weatherStatus.setAttribute("role", "status");
    nodes.weatherStatus.setAttribute("aria-live", "polite");
    renderWeather(weatherObservations);
    const weather = weatherResult.value;
    nodes.weatherStatus.textContent = weather.refreshError
      ? (weatherObservations.length
        ? i18n.t("weather.cache", { count: weatherObservations.length })
        : i18n.t("weather.unavailable"))
      : i18n.t("weather.refreshSummary", {
        count: weatherObservations.length,
        refresh: weather.refresh?.cached ? i18n.t("weather.refresh.cached") : i18n.t("weather.refresh.done"),
      });
  }
  const hasSourceError = notesResult.status === "rejected" || weatherResult.status === "rejected";
  nodes.timelineStatus.textContent = hasSourceError ? i18n.t("timeline.partial") : "";
  if (hasSourceError) {
    nodes.timelineStatus.setAttribute("role", "alert");
    nodes.timelineStatus.setAttribute("aria-live", "assertive");
    nodes.timelineStatus.focus();
  }
  nodes.timelineLoad.disabled = false;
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
  for (const key of ["date", "variable", "value", "resolution", "quality", "source"]) header.append(el("th", "", i18n.t(`weather.table.${key}`)));
  thead.append(header);
  table.append(thead);
  const tbody = document.createElement("tbody");
  for (const item of observations) {
    const row = document.createElement("tr");
    const date = item.observed_at
      ? new Date(item.observed_at).toLocaleDateString(i18n.locale, { timeZone: "UTC" }) : "—";
    const metadata = item.metadata && typeof item.metadata === "object" ? item.metadata : {};
    const hasValue = item.value !== null && item.value !== undefined && item.value !== "" && Number.isFinite(Number(item.value));
    const value = hasValue
      ? `${new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 2 }).format(Number(item.value))} ${item.unit_code || ""}`.trim() : "—";
    const variableKey = `weather.variable.${item.variable_code}`;
    const translatedVariable = i18n.t(variableKey);
    const variable = translatedVariable === variableKey ? item.variable_code || "—" : translatedVariable;
    const resolution = item.spatial_resolution_m !== null && item.spatial_resolution_m !== undefined && Number.isFinite(Number(item.spatial_resolution_m))
      ? `≈ ${new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 0 }).format(Number(item.spatial_resolution_m) / 1000)} km` : "—";
    for (const text of [date, variable, value, resolution, item.quality_flag || i18n.t("weather.qualityUnknown"),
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
  nodes.weatherStatus.setAttribute("role", "status");
  nodes.weatherStatus.setAttribute("aria-live", "polite");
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
        ? i18n.t("weather.cache", { count: result.observations.length })
        : i18n.t("weather.unavailable");
    } else {
      nodes.weatherStatus.textContent = i18n.t("weather.refreshSummary", { count: result.observations.length, refresh: result.refresh?.cached ? i18n.t("weather.refresh.cached") : i18n.t("weather.refresh.done") });
    }
  } catch {
    if (request !== weatherRequest || siteId !== selectedSiteId) return;
    nodes.weatherStatus.setAttribute("role", "alert");
    nodes.weatherStatus.setAttribute("aria-live", "assertive");
    nodes.weatherStatus.textContent = i18n.t("weather.error");
    nodes.weatherStatus.focus();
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
  nodes.satelliteStatus.setAttribute("role", "status");
  nodes.satelliteStatus.setAttribute("aria-live", "polite");
  nodes.satelliteStatus.textContent = i18n.t("satellite.searching")
  nodes.satelliteScenes.replaceChildren();
  currentSatelliteSiteId = "";
  currentSatelliteScenes = [];
  if (nodes.timelineSite.value === siteId) void loadEnvironmentalTimeline(siteId);
  try {
    const catalogue = await data.searchSatellite(siteId, {
      startDate: nodes.satelliteStart.value,
      endDate: nodes.satelliteEnd.value,
    }, {
      maxCloudCover: Number(nodes.satelliteCloud.value),
      limit: 10,
    });
    if (request !== satelliteRequest || siteId !== nodes.satelliteSite.value) return;
    currentSatelliteSiteId = siteId;
    currentSatelliteScenes = catalogue.scenes;
    nodes.satelliteStatus.textContent = i18n.t("satellite.count", { count: catalogue.scenes_found, cloud: catalogue.max_cloud_cover_percent });
    if (nodes.timelineSite.value === siteId) void loadEnvironmentalTimeline(siteId);
    if (!catalogue.scenes.length) {
      nodes.satelliteScenes.append(el("p", "", i18n.t("satellite.empty")));
      return;
    }
    for (const scene of catalogue.scenes) {
      const date = scene.acquired_at ? scene.acquired_at.slice(0, 10) : "";
      const card = el("article", "scene-record");
      const details = el("div");
      const cloud = scene.cloud_cover_percent !== null && scene.cloud_cover_percent !== undefined && Number.isFinite(Number(scene.cloud_cover_percent))
        ? i18n.t("satellite.cloudPercent", { value: new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 1 }).format(Number(scene.cloud_cover_percent)) })
        : i18n.t("satellite.cloudUnknown");
      details.append(el("strong", "", date || scene.id || i18n.t("satellite.acquisition")));
      details.append(el("small", "", `${scene.platform || scene.constellation || "Sentinel-2"} · ${cloud} · ${scene.id || i18n.t("satellite.idUnavailable")}`));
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
    nodes.satelliteStatus.setAttribute("role", "alert");
    nodes.satelliteStatus.setAttribute("aria-live", "assertive");
    nodes.satelliteStatus.textContent = error instanceof TypeError
      ? error.message
      : i18n.t("satellite.error");
    nodes.satelliteStatus.focus();
  } finally {
    if (request === satelliteRequest) nodes.satelliteSearch.disabled = !nodes.satelliteSite.value;
  }
}

async function loadNdviPreview(siteId, date, trigger) {
  const request = ++ndviRequest;
  trigger.disabled = true;
  nodes.ndviStatus.setAttribute("role", "status");
  nodes.ndviStatus.setAttribute("aria-live", "polite");
  nodes.ndviStatus.textContent = i18n.t("ndvi.calculating", { date });
  nodes.ndviOutput.replaceChildren();
  try {
    const result = await data.previewNdvi(siteId, date, "ndvi");
    if (request !== ndviRequest || siteId !== nodes.satelliteSite.value) return;
    if (ndviObjectUrl) URL.revokeObjectURL(ndviObjectUrl);
    ndviObjectUrl = URL.createObjectURL(result.blob);
    const image = document.createElement("img");
    image.src = ndviObjectUrl;
    image.alt = i18n.t("ndvi.imageAlt", { date });
    const stats = el("div", "ndvi-stats");
    stats.append(el("span", "", i18n.t("ndvi.mean")));
    stats.append(el("strong", "", Number.isFinite(result.stats.mean_ndvi)
      ? Number(result.stats.mean_ndvi).toFixed(3) : "—"));
    stats.append(el("span", "", i18n.t("ndvi.validPixels", { value: Number.isFinite(result.stats.valid_pixel_percent) ? `${new Intl.NumberFormat(i18n.locale).format(result.stats.valid_pixel_percent)} %` : "—" })));
    stats.append(el("span", "", i18n.t("ndvi.sceneCloud", { value: Number.isFinite(result.stats.cloud_cover_scene_percent) ? `${new Intl.NumberFormat(i18n.locale).format(result.stats.cloud_cover_scene_percent)} %` : "—" })));
    stats.append(el("span", "", i18n.t(result.stats.cloud_mask_applied ? "ndvi.cloudMaskApplied" : "ndvi.cloudMaskUnavailable")));
    stats.append(el("small", "", result.source || "Sentinel-2 L2A · Earth Search"));
    nodes.ndviOutput.append(image, stats);
    nodes.ndviStatus.textContent = i18n.t("ndvi.calculated", { date: result.acquiredAt || date });
  } catch (error) {
    if (request !== ndviRequest) return;
    nodes.ndviStatus.setAttribute("role", "alert");
    nodes.ndviStatus.setAttribute("aria-live", "assertive");
    nodes.ndviStatus.textContent = i18n.t("ndvi.error");
    nodes.ndviStatus.focus();
  } finally {
    trigger.disabled = false;
  }
}

function syncNavigationCurrent() {
  const currentHash = window.location.hash || "#overview";
  const links = document.querySelectorAll(".nav-link[href^='#']");
  let matched = false;
  for (const link of links) {
    const isCurrent = link.getAttribute("href") === currentHash;
    link.classList.toggle("active", isCurrent);
    if (isCurrent) {
      link.setAttribute("aria-current", "location");
      matched = true;
    } else {
      link.removeAttribute("aria-current");
    }
  }
  if (!matched && currentHash !== "#overview") {
    const overview = document.querySelector(".nav-link[href='#overview']");
    if (overview) {
      overview.classList.add("active");
      overview.setAttribute("aria-current", "location");
    }
  }
}

window.addEventListener("hashchange", syncNavigationCurrent);
syncNavigationCurrent();

if (!window.crypto?.subtle || !nodes.form || !nodes.message || !window.fetch) {
  nodes.message.textContent = i18n.t("browser.secureUnsupported");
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

  const updateAssistantPrompt = () => {
    nodes.assistantPrompt.value = buildGreenTechAssistantPrompt(i18n.locale);
  };
  updateAssistantPrompt();
  $("#language-select")?.addEventListener("change", updateAssistantPrompt);

  nodes.assistantCopyPrompt.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(nodes.assistantPrompt.value);
      nodes.assistantPreview.textContent = i18n.t("assistant.promptCopied");
    } catch {
      nodes.assistantPrompt.focus();
      nodes.assistantPrompt.select();
      nodes.assistantPreview.textContent = i18n.t("assistant.promptManual");
    }
  });

  nodes.assistantJson.addEventListener("input", () => {
    validatedAssistantImport = null;
    nodes.assistantImport.disabled = true;
    nodes.assistantPreview.textContent = i18n.t("assistant.previewEmpty");
  });

  nodes.assistantValidate.addEventListener("click", () => {
    validatedAssistantImport = null;
    nodes.assistantImport.disabled = true;
    try {
      validatedAssistantImport = parseGreenTechAssistantImport(nodes.assistantJson.value);
      const referenceIssues = validateGreenTechAssistantReferences(validatedAssistantImport, sites);
      if (referenceIssues.length) {
        validatedAssistantImport = null;
        nodes.assistantPreview.textContent = referenceIssues.map((issue) => i18n.t(
          issue.type === "site_code_collision" ? "assistant.referenceCollision" : "assistant.referenceUnknown",
          { code: issue.code },
        )).join(" · ");
        nodes.assistantPreview.focus();
        return;
      }
      const lines = validatedAssistantImport.sites.map((site) => {
        const coordinates = site.latitude === null ? "" : ` · ${site.latitude}, ${site.longitude}`;
        const context = Object.entries(site.metadata).map(([key, value]) => `${key}: ${value}`).join(" · ");
        return `${site.name} · ${site.code} · ${i18n.t(`site.type.${site.locationType}`)}${coordinates}${context ? ` · ${context}` : ""}`;
      });
      nodes.assistantPreview.replaceChildren(
        el("strong", "", i18n.t("assistant.valid", { count: lines.length })),
        ...lines.map((line) => el("span", "", line)),
        el("span", "", i18n.t("assistant.notesCount", { count: validatedAssistantImport.fieldNotes.length })),
        ...validatedAssistantImport.fieldNotes.map((note) => el("span", "", `${note.title} · ${note.siteCode} · ${note.description}`)),
      );
      nodes.assistantImport.disabled = !activeOrganizationId;
    } catch (error) {
      nodes.assistantPreview.textContent = error instanceof TypeError
        ? error.message : i18n.t("assistant.error");
      nodes.assistantPreview.focus();
    }
  });

  nodes.assistantImport.addEventListener("click", async () => {
    if (!activeOrganizationId || !validatedAssistantImport) return;
    const batch = validatedAssistantImport;
    const referenceIssues = validateGreenTechAssistantReferences(batch, sites);
    if (referenceIssues.length) {
      validatedAssistantImport = null;
      nodes.assistantImport.disabled = true;
      nodes.assistantPreview.textContent = referenceIssues.map((issue) => i18n.t(
        issue.type === "site_code_collision" ? "assistant.referenceCollision" : "assistant.referenceUnknown",
        { code: issue.code },
      )).join(" · ");
      return;
    }
    nodes.assistantImport.disabled = true;
    nodes.assistantPreview.textContent = i18n.t("assistant.importing");
    let savedSites = 0;
    let savedNotes = 0;
    let failed = 0;
    const locationByCode = new Map(
      sites.map((site) => [site.code.toLocaleLowerCase(), site]),
    );
    for (const site of batch.sites) {
      const key = site.code.toLocaleLowerCase();
      const existing = locationByCode.get(key);
      if (existing) {
        if (existing.name.toLocaleLowerCase() !== site.name.toLocaleLowerCase()) {
          locationByCode.delete(key);
          failed++;
        }
        continue;
      }
      try {
        const saved = await data.createSite(activeOrganizationId, site);
        locationByCode.set(key, saved);
        savedSites++;
      } catch {
        failed++;
      }
    }
    for (const note of batch.fieldNotes) {
      const location = locationByCode.get(note.siteCode.toLocaleLowerCase());
      if (!location) {
        failed++;
        continue;
      }
      try {
        await data.createFieldNote(activeOrganizationId, location.id, note, "external_llm");
        savedNotes++;
      } catch {
        failed++;
      }
    }
    validatedAssistantImport = null;
    await refreshSites(activeOrganizationId);
    if (nodes.fieldNoteSite.value) await refreshFieldNotes(nodes.fieldNoteSite.value);
    nodes.assistantPreview.textContent = i18n.t("assistant.importedWithNotes", {
      sites: savedSites, notes: savedNotes, failed,
    });
  });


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
      nodes.siteStatus.setAttribute("role", "status");
      nodes.siteStatus.setAttribute("aria-live", "polite");
      nodes.siteStatus.textContent = i18n.t("site.saved", { name: fields.get("name") });
    } catch (error) {
      nodes.siteStatus.setAttribute("role", "alert");
      nodes.siteStatus.setAttribute("aria-live", "assertive");
      nodes.siteStatus.textContent = error instanceof TypeError ? error.message
        : i18n.t("site.saveError");
      nodes.siteStatus.focus();
    } finally {
      button.disabled = false;
    }
  });


  nodes.fieldNoteSite.addEventListener("change", () => {
    const siteId = nodes.fieldNoteSite.value;
    if (siteId) {
      syncSiteSelectors(siteId);
      void refreshFieldNotes(siteId);
      void loadEnvironmentalTimeline(siteId);
    } else {
      fieldNoteRequest++;
      currentFieldNotes = [];
      nodes.fieldNoteList.replaceChildren();
      nodes.fieldNoteStatus.textContent = i18n.t("fieldNotes.empty");
    }
  });
  nodes.fieldNoteFilterCategory.addEventListener("change", () => renderFieldNotes());
  nodes.fieldNoteFilterOrigin.addEventListener("change", () => renderFieldNotes());
  nodes.fieldNoteForm.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (!activeOrganizationId || !nodes.fieldNoteSite.value) return;
    const fields = new FormData(nodes.fieldNoteForm);
    const button = $("#field-note-save");
    button.disabled = true;
    nodes.fieldNoteStatus.textContent = i18n.t("fieldNotes.loading");
    try {
      await data.createFieldNote(activeOrganizationId, String(fields.get("siteId")), {
        title: fields.get("title"),
        description: fields.get("description"),
        category: fields.get("category"),
        observedAt: fields.get("observedAt") || null,
      }, "manual");
      nodes.fieldNoteForm.reset();
      nodes.fieldNoteSite.value = String(fields.get("siteId"));
      nodes.fieldNoteStatus.setAttribute("role", "status");
      nodes.fieldNoteStatus.setAttribute("aria-live", "polite");
      nodes.fieldNoteStatus.textContent = i18n.t("fieldNotes.saved");
      await refreshFieldNotes(nodes.fieldNoteSite.value);
      if (nodes.timelineSite.value === nodes.fieldNoteSite.value) {
        await loadEnvironmentalTimeline(nodes.fieldNoteSite.value);
      }
    } catch {
      nodes.fieldNoteStatus.setAttribute("role", "alert");
      nodes.fieldNoteStatus.setAttribute("aria-live", "assertive");
      nodes.fieldNoteStatus.textContent = i18n.t("fieldNotes.error");
      nodes.fieldNoteStatus.focus();
    } finally {
      button.disabled = false;
    }
  });

  nodes.weatherSite.addEventListener("change", () => {
    const siteId = nodes.weatherSite.value;
    if (!siteId) return;
    syncSiteSelectors(siteId);
    void refreshFieldNotes(siteId);
    void loadEnvironmentalTimeline(siteId);
  });
  nodes.weatherLoad.addEventListener("click", () => {
    if (selectedSiteId) void loadWeather(selectedSiteId);
  });
  nodes.timelineSite.addEventListener("change", () => {
    const siteId = nodes.timelineSite.value;
    if (!siteId) return;
    syncSiteSelectors(siteId);
    void refreshFieldNotes(siteId);
    void loadEnvironmentalTimeline(siteId);
  });
  nodes.timelineLoad.addEventListener("click", () => {
    if (nodes.timelineSite.value) void loadEnvironmentalTimeline(nodes.timelineSite.value);
  });
  nodes.satelliteSearch.addEventListener("click", () => void loadSatelliteScenes());
  nodes.satelliteSite.addEventListener("change", () => {
    const siteId = nodes.satelliteSite.value;
    if (!siteId) return;
    syncSiteSelectors(siteId);
    satelliteRequest++;
    currentSatelliteSiteId = "";
    currentSatelliteScenes = [];
    nodes.satelliteScenes.replaceChildren();
    nodes.satelliteStatus.textContent = i18n.t("satellite.select");
    nodes.ndviOutput.replaceChildren();
    if (ndviObjectUrl) URL.revokeObjectURL(ndviObjectUrl);
    ndviObjectUrl = "";
    ndviRequest++;
    void refreshFieldNotes(siteId);
    void loadEnvironmentalTimeline(siteId);
  });

  void auth.initialize().catch(() => renderAuth({
    status: "error", message: "Le service d’identité est momentanément indisponible.",
  }));
  window.addEventListener("pagehide", () => void auth.dispose(), { once: true });
}
