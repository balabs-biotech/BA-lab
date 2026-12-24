import assert from "node:assert/strict";
import { buildGreenTechEnvironmentalTimeline } from "../apps/web/greentech/environmental-timeline.mjs";

const notes = [
  {
    id: "note-observed",
    title: "Feuilles jaunies",
    description: "Observation directe",
    category: "crop",
    observed_at: "2026-12-20T08:00:00.000Z",
    created_at: "2026-12-20T08:10:00.000Z",
    input_method: "manual",
  },
  {
    id: "note-undated",
    title: "Arrosage effectué",
    description: "Déclaré après intervention",
    category: "water",
    observed_at: null,
    created_at: "2026-12-22T09:00:00.000Z",
    input_method: "external_llm",
  },
];

const weather = [
  {
    id: "weather-1",
    observed_at: "2026-12-21T00:00:00.000Z",
    provider_code: "NASA_POWER",
    dataset_code: "POWER_DAILY_AGRO",
    variable_code: "precipitation_corrected",
    value: 4.2,
    unit_code: "mm",
    spatial_resolution_m: 50000,
    quality_flag: null,
    metadata: {},
  },
];

const timeline = buildGreenTechEnvironmentalTimeline({ fieldNotes: notes, weatherObservations: weather });
assert.deepEqual(timeline.map((item) => item.id), ["note-undated", "weather-1", "note-observed"]);
assert.equal(timeline[0].timestamp, "2026-12-22T09:00:00.000Z");
assert.equal(timeline[0].dateBasis, "recorded_at");
assert.equal(timeline[0].provenance.kind, "user_report");
assert.equal(timeline[0].provenance.inputMethod, "external_llm");
assert.equal(timeline[1].provenance.kind, "gridded_estimate");
assert.equal(timeline[1].provenance.provider, "NASA_POWER");
assert.equal(timeline[1].spatialResolutionM, 50000);
assert.equal(timeline[2].dateBasis, "observed_at");
assert.equal(timeline[2].provenance.kind, "user_report");

const noWeatherDate = buildGreenTechEnvironmentalTimeline({
  fieldNotes: [],
  weatherObservations: [{ ...weather[0], observed_at: null }],
});
assert.equal(noWeatherDate.length, 0, "undated provider records are not assigned invented dates");

const noCreationDate = buildGreenTechEnvironmentalTimeline({
  fieldNotes: [{ ...notes[1], observed_at: null, created_at: null }],
  weatherObservations: [],
});
assert.equal(noCreationDate.length, 0, "a note without an observation or recording timestamp is omitted");

console.log("GreenTech environmental timeline contract: OK");
const reportedWeatherNote = buildGreenTechEnvironmentalTimeline({
  fieldNotes: [{ ...notes[0], category: "weather" }],
  weatherObservations: [],
});
assert.equal(reportedWeatherNote[0].provenance.kind, "user_report", "a user-reported weather category never becomes a provider measurement");
assert.equal(reportedWeatherNote[0].category, "weather");

const invalidDate = buildGreenTechEnvironmentalTimeline({
  fieldNotes: [{ ...notes[0], observed_at: "not-a-date", created_at: "also-not-a-date" }],
  weatherObservations: [{ ...weather[0], observed_at: "not-a-date" }],
});
assert.equal(invalidDate.length, 0, "invalid timestamps are excluded instead of guessed");

const satelliteTimeline = buildGreenTechEnvironmentalTimeline({
  satelliteScenes: [{
    id: "S2A_MSIL2A_20261212T103021",
    acquired_at: "2026-12-12T10:30:21Z",
    cloud_cover_percent: 12.5,
    platform: "Sentinel-2A",
    browser_url: "https://browser.dataspace.copernicus.eu/?id=scene",
  }],
});
assert.equal(satelliteTimeline.length, 1);
assert.equal(satelliteTimeline[0].type, "satellite_scene");
assert.equal(satelliteTimeline[0].timestamp, "2026-12-12T10:30:21Z");
assert.equal(satelliteTimeline[0].provenance.kind, "satellite_catalogue_result");
assert.equal(satelliteTimeline[0].quality, "catalogue_result_not_persisted");
assert.equal(satelliteTimeline[0].sourceUrl, "https://browser.dataspace.copernicus.eu/?id=scene");

const dateOnlySatellite = buildGreenTechEnvironmentalTimeline({
  satelliteScenes: [{ id: "scene-date", acquired_at: "2026-12-12", platform: "Sentinel-2", cloud_cover_percent: null }],
});
assert.equal(dateOnlySatellite[0].timestamp, "2026-12-12T00:00:00.000Z");
assert.equal(dateOnlySatellite[0].dateBasis, "acquisition_date");

const untrustedSatelliteUrl = buildGreenTechEnvironmentalTimeline({
  satelliteScenes: [{ id: "scene-url", acquired_at: "2026-12-12", platform: "Sentinel-2", browser_url: "javascript:alert(1)" }],
});
assert.equal(untrustedSatelliteUrl[0].sourceUrl, null, "only the official Copernicus browser URL is retained as an openable link");

const spoofedSatelliteOrigin = buildGreenTechEnvironmentalTimeline({
  satelliteScenes: [{
    id: "scene-spoofed",
    acquired_at: "2026-12-12",
    browser_url: "https://browser.dataspace.copernicus.eu.attacker.example/scene",
  }],
});
assert.equal(spoofedSatelliteOrigin[0].sourceUrl, null, "a lookalike Copernicus hostname is never exposed as a trusted link");

const invalidCalendarDate = buildGreenTechEnvironmentalTimeline({
  satelliteScenes: [{ id: "scene-invalid-date", acquired_at: "2026-02-30", platform: "Sentinel-2" }],
});
assert.equal(invalidCalendarDate.length, 0, "impossible calendar dates are rejected rather than normalized by Date.parse");
