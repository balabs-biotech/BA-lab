const LOCATION_COLUMNS = "id,organization_id,code,name,location_type,parent_location_id,latitude,longitude,coordinate_accuracy_m,coordinate_source,metadata,created_at";
const WEATHER_COLUMNS = "id,location_id,provider_code,dataset_code,variable_code,value,unit_code,observed_at,retrieved_at,spatial_resolution_m,quality_flag,source_url,metadata";
const WEATHER_PROVIDER = "NASA_POWER";
const FIELD_NOTE_COLUMNS = "id,organization_id,location_id,title,description,category,observed_at,input_method,recorded_by,metadata,created_at";
const WEATHER_DATASET = "POWER_DAILY_AGRO";
const MAX_WEATHER_ROWS = 366 * 8;

function validDate(value) {
  if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const date = new Date(value + "T00:00:00.000Z");
  return Number.isFinite(date.getTime()) && date.toISOString().slice(0, 10) === value;
}

export function buildWeatherWindow(now = new Date(), dayCount = 30) {
  if (!(now instanceof Date) || !Number.isFinite(now.getTime()) || !Number.isInteger(dayCount) || dayCount < 1 || dayCount > 366) {
    throw new TypeError("Période NASA POWER invalide.");
  }
  const end = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() - 1));
  const start = new Date(end.getTime() - (dayCount - 1) * 86_400_000);
  return {
    startDate: start.toISOString().slice(0, 10),
    endDate: end.toISOString().slice(0, 10),
  };
}

function validateSite(input) {
  const code = String(input.code ?? "").trim();
  const name = String(input.name ?? "").trim();
  const locationType = String(input.locationType ?? "farm").trim();
  if (!code || !name || !locationType || [code, name, locationType].some(value => /[\u0000-\u001f\u007f]/.test(value))) {
    throw new TypeError("Le code, le nom et le type du site sont obligatoires.");
  }
  const hasLatitude = input.latitude !== undefined && input.latitude !== null && input.latitude !== "";
  const hasLongitude = input.longitude !== undefined && input.longitude !== null && input.longitude !== "";
  if (hasLatitude !== hasLongitude) {
    throw new TypeError("La latitude et la longitude doivent être renseignées ensemble.");
  }
  let latitude = null;
  let longitude = null;
  if (hasLatitude) {
    latitude = Number(input.latitude);
    longitude = Number(input.longitude);
    if (!Number.isFinite(latitude) || latitude < -90 || latitude > 90 ||
        !Number.isFinite(longitude) || longitude < -180 || longitude > 180) {
      throw new TypeError("Les coordonnées géographiques sont invalides.");
    }
  }
  const metadataInput = input.metadata && typeof input.metadata === "object" && !Array.isArray(input.metadata)
    ? input.metadata : {};
  const metadata = {};
  for (const key of ["crop", "soil_type", "irrigation", "planting_date", "notes"]) {
    const value = metadataInput[key];
    if (value === undefined || value === null || value === "") continue;
    if (typeof value !== "string" || value.length > 500 || /[\u0000-\u001f\u007f]/.test(value)) {
      throw new TypeError(`La métadonnée ${key} est invalide.`);
    }
    metadata[key] = value.trim();
  }
  if (metadataInput.area_ha !== undefined && metadataInput.area_ha !== null) {
    const area = Number(metadataInput.area_ha);
    if (!Number.isFinite(area) || area <= 0 || area > 1_000_000) {
      throw new TypeError("La surface doit être un nombre positif en hectares.");
    }
    metadata.area_ha = area;
  }
  return {
    code,
    name,
    location_type: locationType,
    latitude,
    longitude,
    coordinate_source: hasLatitude ? "user_confirmed" : null,
    metadata,
  };
}


function validateConfirmedCoordinates(input) {
  const hasLatitude = input.latitude !== undefined && input.latitude !== null && input.latitude !== "";
  const hasLongitude = input.longitude !== undefined && input.longitude !== null && input.longitude !== "";
  if (!hasLatitude || !hasLongitude) {
    throw new TypeError("La latitude et la longitude doivent être renseignées ensemble.");
  }
  const latitude = Number(input.latitude);
  const longitude = Number(input.longitude);
  if (!Number.isFinite(latitude) || latitude < -90 || latitude > 90 ||
      !Number.isFinite(longitude) || longitude < -180 || longitude > 180) {
    throw new TypeError("Les coordonnées géographiques sont invalides.");
  }
  return { latitude, longitude, coordinate_source: "user_confirmed" };
}

export function buildSatelliteWindow(now = new Date(), dayCount = 90) {
  if (!(now instanceof Date) || !Number.isFinite(now.getTime()) || !Number.isInteger(dayCount) || dayCount < 1 || dayCount > 180) {
    throw new TypeError("Période Sentinel-2 invalide.");
  }
  const end = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() - 1));
  const start = new Date(end.getTime() - (dayCount - 1) * 86_400_000);
  return { startDate: start.toISOString().slice(0, 10), endDate: end.toISOString().slice(0, 10) };
}

export function createGreenTechData(client, options = {}) {
  if (!client?.from || !client?.functions?.invoke) {
    throw new TypeError("Client Supabase incomplet.");
  }
  const supabaseUrl = String(options.supabaseUrl ?? "").replace(/\/$/, "");
  const publishableKey = String(options.publishableKey ?? "");
  const fetchImpl = options.fetchImpl ?? globalThis.fetch;

  async function loadSites(organizationId) {
    if (typeof organizationId !== "string" || !organizationId.trim()) {
      throw new TypeError("Organisation active manquante.");
    }
    const { data, error } = await client
      .from("locations")
      .select(LOCATION_COLUMNS)
      .eq("organization_id", organizationId)
      .order("name", { ascending: true });
    if (error) throw new Error("Le registre des sites est indisponible.");
    return Array.isArray(data) ? data : [];
  }

  async function createSite(organizationId, input) {
    if (typeof organizationId !== "string" || !organizationId.trim()) {
      throw new TypeError("Organisation active manquante.");
    }
    const payload = { organization_id: organizationId, ...validateSite(input) };
    const { data, error } = await client
      .from("locations")
      .insert(payload)
      .select(LOCATION_COLUMNS)
      .single();
    if (error || !data) {
      throw new Error("Le site n’a pas pu être enregistré. Vérifiez les droits et le code du site.");
    }
    return data;
  }


  async function updateSiteCoordinates(organizationId, locationId, coordinates) {
    if (typeof organizationId !== "string" || !organizationId.trim() ||
        typeof locationId !== "string" || !locationId.trim()) {
      throw new TypeError("Organisation ou site actif manquant.");
    }
    const payload = validateConfirmedCoordinates(coordinates);
    const { data, error } = await client
      .from("locations")
      .update(payload)
      .eq("organization_id", organizationId)
      .eq("id", locationId)
      .select(LOCATION_COLUMNS)
      .single();
    if (error || !data) {
      throw new Error("Les coordonnées du site n’ont pas pu être enregistrées.");
    }
    return data;
  }


  async function loadFieldNotes(organizationId, locationId) {
    if (typeof organizationId !== "string" || !organizationId.trim() ||
        typeof locationId !== "string" || !locationId.trim()) {
      throw new TypeError("Organisation ou site actif manquant.");
    }
    const { data, error } = await client
      .from("greentech_field_notes")
      .select(FIELD_NOTE_COLUMNS)
      .eq("organization_id", organizationId)
      .eq("location_id", locationId)
      .order("observed_at", { ascending: false, nullsFirst: false })
      .order("created_at", { ascending: false })
      .limit(100);
    if (error) throw new Error("Le journal de terrain est indisponible.");
    return Array.isArray(data) ? data : [];
  }

  async function createFieldNote(organizationId, locationId, input, inputMethod = "manual") {
    if (typeof organizationId !== "string" || !organizationId.trim() ||
        typeof locationId !== "string" || !locationId.trim()) {
      throw new TypeError("Organisation ou site actif manquant.");
    }
    const title = String(input?.title ?? "").trim();
    const description = String(input?.description ?? "").trim();
    const category = input?.category ?? "general";
    const observedAt = input?.observedAt ?? null;
    if (!title || title.length > 120 || !description || description.length > 4000 ||
        /[\u0000-\u001f\u007f]/.test(title + description) ||
        !["general", "crop", "soil", "water", "weather", "equipment", "other"].includes(category) ||
        !["manual", "external_llm"].includes(inputMethod)) {
      throw new TypeError("La note de terrain contient des informations invalides.");
    }
    if (observedAt !== null && !validDate(observedAt)) {
      throw new TypeError("La date de l’observation est invalide.");
    }
    const identity = await client.auth.getUser();
    const recordedBy = identity.error ? null : identity.data?.user?.id ?? null;
    const payload = {
      organization_id: organizationId,
      location_id: locationId,
      recorded_by: recordedBy,
      title,
      description,
      category,
      observed_at: observedAt ? observedAt + "T00:00:00.000Z" : null,
      input_method: inputMethod,
      metadata: { origin: inputMethod === "external_llm" ? "external_llm_user_confirmed" : "manual_user_entered" },
    };
    const { data, error } = await client
      .from("greentech_field_notes")
      .insert(payload)
      .select(FIELD_NOTE_COLUMNS)
      .single();
    if (error || !data) throw new Error("La note de terrain n’a pas pu être enregistrée.");
    return data;
  }

  async function loadWeather(locationId, window = buildWeatherWindow()) {
    if (typeof locationId !== "string" || !locationId.trim()) {
      throw new TypeError("Site actif manquant.");
    }
    if (!validDate(window.startDate) || !validDate(window.endDate) ||
        window.startDate > window.endDate) {
      throw new TypeError("La période NASA POWER est invalide.");
    }
    const days = Math.round((Date.parse(window.endDate + "T00:00:00Z") - Date.parse(window.startDate + "T00:00:00Z")) / 86_400_000) + 1;
    if (days > 366) throw new TypeError("La période NASA POWER est limitée à 366 jours.");

    let refresh;
    try {
      refresh = await client.functions.invoke("nasa-power-agroclimate", {
        body: {
          location_id: locationId,
          start_date: window.startDate,
          end_date: window.endDate,
          refresh: false,
        },
      });
    } catch (error) {
      refresh = { data: null, error };
    }

    const { data, error } = await client
      .from("environmental_observations")
      .select(WEATHER_COLUMNS)
      .eq("location_id", locationId)
      .eq("provider_code", WEATHER_PROVIDER)
      .eq("dataset_code", WEATHER_DATASET)
      .gte("observed_at", window.startDate + "T00:00:00.000Z")
      .lte("observed_at", window.endDate + "T23:59:59.999Z")
      .order("observed_at", { ascending: true })
      .limit(Math.min(MAX_WEATHER_ROWS, days * 8));
    if (error) throw new Error("Les observations NASA POWER ne peuvent pas être lues.");
    return {
      observations: Array.isArray(data) ? data : [],
      refresh: refresh.data ?? null,
      refreshError: refresh.error ?? null,
      window: { ...window },
    };
  }


  async function searchSatellite(locationId, window = buildSatelliteWindow(), filters = {}) {
    if (typeof locationId !== "string" || !locationId.trim()) throw new TypeError("Site actif manquant.");
    if (!validDate(window.startDate) || !validDate(window.endDate) || window.startDate > window.endDate) {
      throw new TypeError("La période Sentinel-2 est invalide.");
    }
    const days = Math.round((Date.parse(window.endDate + "T00:00:00Z") - Date.parse(window.startDate + "T00:00:00Z")) / 86_400_000) + 1;
    if (days > 180 || Date.parse(window.endDate + "T00:00:00Z") >= Date.now()) {
      throw new TypeError("La recherche Sentinel-2 est limitée aux 180 derniers jours complets.");
    }
    const limit = filters.limit ?? 10;
    const maxCloudCover = filters.maxCloudCover ?? 80;
    if (!Number.isInteger(limit) || limit < 1 || limit > 20 ||
        !Number.isFinite(maxCloudCover) || maxCloudCover < 0 || maxCloudCover > 100) {
      throw new TypeError("Les filtres Sentinel-2 sont invalides.");
    }
    let response;
    try {
      response = await client.functions.invoke("copernicus-sentinel-catalogue", {
        body: {
          location_id: locationId,
          start_date: window.startDate,
          end_date: window.endDate,
          limit,
          max_cloud_cover: maxCloudCover,
        },
      });
    } catch {
      throw new Error("Le catalogue Copernicus est momentanément indisponible.");
    }
    if (response.error || !response.data?.ok || !Array.isArray(response.data?.scenes)) {
      const code = response.data?.error || "catalogue_unavailable";
      throw new Error(code);
    }
    return response.data;
  }

  async function previewNdvi(locationId, date, mode = "ndvi") {
    if (typeof locationId !== "string" || !locationId.trim() || !validDate(date) ||
        Date.parse(date + "T00:00:00Z") >= Date.now()) {
      throw new TypeError("Le site ou la date de l’aperçu NDVI est invalide.");
    }
    if (!["ndvi", "true_color", "false_color"].includes(mode)) {
      throw new TypeError("Mode de visualisation Sentinel-2 invalide.");
    }
    if (!supabaseUrl || !publishableKey || typeof fetchImpl !== "function" || !client.auth?.getSession) {
      throw new Error("La configuration de l’aperçu Sentinel-2 est incomplète.");
    }
    const session = await client.auth.getSession();
    const accessToken = session.data?.session?.access_token;
    if (session.error || typeof accessToken !== "string" || !accessToken) {
      throw new Error("Une session Supabase valide est requise pour calculer le NDVI.");
    }
    let response;
    try {
      response = await fetchImpl(`${supabaseUrl}/functions/v1/earth-search-sentinel2-ndvi-preview`, {
        method: "POST",
        headers: {
          apikey: publishableKey,
          Authorization: `Bearer ${accessToken}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({ location_id: locationId, date, mode }),
      });
    } catch {
      throw new Error("Le service de traitement Sentinel-2 est momentanément indisponible.");
    }
    if (!response.ok) {
      let code = "ndvi_raster_processing_failed";
      try { code = (await response.json())?.error || code; } catch { /* keep generic code */ }
      throw new Error(code);
    }
    const blob = await response.blob();
    if (blob.type !== "image/png" || blob.size === 0) {
      throw new Error("Le service NDVI a renvoyé un aperçu invalide.");
    }
    let stats = {};
    try { stats = JSON.parse(response.headers.get("X-NDVI-Stats") || "{}"); } catch { /* stats remain unavailable */ }
    return {
      blob,
      stats,
      acquiredAt: response.headers.get("X-Image-Date"),
      source: response.headers.get("X-Image-Source"),
      bounds: response.headers.get("X-Geo-Bounds"),
    };
  }

  return { loadSites, createSite, updateSiteCoordinates, loadFieldNotes, createFieldNote, loadWeather, searchSatellite, previewNdvi };
}
