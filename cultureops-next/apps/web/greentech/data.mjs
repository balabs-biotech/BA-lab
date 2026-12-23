const LOCATION_COLUMNS = "id,organization_id,code,name,location_type,parent_location_id,latitude,longitude,coordinate_accuracy_m,coordinate_source,metadata,created_at";
const WEATHER_COLUMNS = "id,location_id,provider_code,dataset_code,variable_code,value,unit_code,observed_at,retrieved_at,spatial_resolution_m,quality_flag,source_url,metadata";
const WEATHER_PROVIDER = "NASA_POWER";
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
  return {
    code,
    name,
    location_type: locationType,
    latitude,
    longitude,
    coordinate_source: hasLatitude ? "user_confirmed" : null,
    metadata: {},
  };
}

export function createGreenTechData(client) {
  if (!client?.from || !client?.functions?.invoke) {
    throw new TypeError("Client Supabase incomplet.");
  }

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

  return { loadSites, createSite, loadWeather };
}
