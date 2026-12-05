# Environmental context and Earth-observation integration

## Purpose

CultureOps Next must carry forward the environmental intelligence already implemented in the legacy `batch-tracker/` application. This is a migration of existing product capability, not a new standalone OSINT or satellite project.

The legacy implementation remains in the repository and is the functional reference. CultureOps Next will expose the same capabilities through its Rust-first domain/application boundaries and the existing Supabase provider functions. The old UI is not copied wholesale and the Rust core must not acquire HTTP, Supabase, browser, or raster-processing dependencies.

## Existing implementation in this repository

### Weather and agroclimate context

- UI/reference implementation: `batch-tracker/environmental-data.js`.
- On-demand provider function: `supabase/functions/nasa-power-agroclimate/index.ts`.
- Scheduled importer: `supabase/functions/nasa-power-scheduled-import/index.ts`.
- Persistence already designed around `environmental_observations`, separate from manual measurements and IoT telemetry.
- Existing variables include daily mean/minimum/maximum air temperature, corrected precipitation, solar radiation, relative humidity, wind speed, and daily mean UV index.
- NASA POWER is a gridded model/reanalysis product at coarse spatial resolution, not a local sensor or instantaneous UV station reading. Preserve provider, parameter, date/time standard, coordinates/provenance, units, resolution, retrieval time, source URL and quality metadata.

### Satellite / Earth observation

- Catalogue discovery: `supabase/functions/copernicus-sentinel-catalogue/index.ts` queries Sentinel-2 L2A STAC metadata.
- NDVI preview: `supabase/functions/earth-search-sentinel2-ndvi-preview/index.ts` searches public Earth Search / AWS Open Data COGs and returns a rendered preview plus bounds/date/source/statistics.
- UI/reference implementation: `batch-tracker/environmental-data.js`.
- The legacy UI distinguishes weather charts from satellite scenes and NDVI. UV and humidity are weather/agroclimate variables; they are not Sentinel-2 spectral measurements.
- Sentinel-2 is useful for vegetation/land-surface context. A point coordinate is not a parcel boundary. Do not infer parcel-level conclusions from a coarse or invalid geometry, and do not interpret NDVI alone as a disease, irrigation, yield or causal diagnosis.
- The catalogue function is metadata discovery; it does not itself download scenes, calculate indices or persist satellite observations. The separate preview function provides an on-demand rendered preview. Do not describe catalogue discovery as a complete satellite analytics pipeline.

## Migration target in CultureOps Next

Keep three data families distinct:

1. `MeasurementRecord`: manually recorded or otherwise directly observed numeric evidence tied to a culture/sample.
2. IoT telemetry: readings from registered physical devices, with device/environment provenance.
3. `ExternalEnvironmentalObservation`: provider-sourced weather, model estimates and Earth-observation aggregates tied to a georeferenced location and observation period.

External observations must never be inserted as if they were manual measurements or sensor readings. They must retain provider/dataset/parameter, value/unit, observed time, retrieved time, spatial and temporal resolution, quality flags, source URL and transformation/version metadata.

### Rust domain and application boundaries

Maintain the environmental-context domain in the standalone `cultureops-green-tech` crate (extracted from the transitional `cultureops-core`):

- typed location reference (do not overload `CultureId` or `SampleId`);
- provider and dataset identity;
- typed variable/unit and observation period;
- provenance and quality metadata;
- explicit distinction between gridded estimate, satellite-derived aggregate, and direct observation;
- validation for finite values, valid ranges/dates, nonblank provenance, and known units;
- append-only or revision-aware records so a provider refresh does not silently rewrite user measurements.

Expose application ports for:
- querying cached environmental context by authorized location and time range;
- requesting bounded provider refreshes;
- discovering satellite scenes for a validated location/geometry and date range;
- retrieving a rendered/aggregated satellite result with explicit quality and provenance.

The core defines contracts only. Provider HTTP calls, Supabase Edge Function invocation, caching, rate limits, credentials and raster decoding stay in external adapters.

### Existing provider reuse

Do not recreate the providers or introduce a second data-ingestion stack:

- Reuse `nasa-power-agroclimate` for authenticated, bounded on-demand historical agroclimate requests.
- Reuse `nasa-power-scheduled-import` for the existing scheduled import path; preserve its server-side cron-secret boundary.
- Reuse `copernicus-sentinel-catalogue` for Sentinel-2 scene discovery.
- Reuse `earth-search-sentinel2-ndvi-preview` for the existing on-demand NDVI preview path.

The new application adapter should call these existing functions using the authenticated session and existing Supabase project. Do not put service-role/secret keys in the Rust client, browser, Android package, or local database. Do not assume a credential exists merely because the function source exists; verify deployed function configuration and runtime access before claiming an operational provider path.

## Implementation sequence

1. **Parity inventory** — map each legacy UI action, Edge Function request/response, variable, and displayed quality/provenance field to a versioned contract. Keep this document and tests as the migration checklist.
2. **Rust domain contracts** — add location-scoped external observation and satellite-scene types without weakening the existing MeasurementRecord model.
3. **Application ports** — define query, refresh and scene-discovery use cases; enforce user/organization/location authorization before invoking adapters.
4. **Supabase adapter** — invoke the existing Edge Functions with the authenticated session; preserve bounded date windows, provider errors, cache behavior and rate limits. No schema/auth/RLS changes without a separate approved migration.
5. **Local cache and sync** — cache external records with source identity and freshness metadata. Re-fetch idempotently; do not enqueue remote provider estimates as user-authored measurements. Offline views show last retrieval time and stale/unavailable state.
6. **UI parity** — rebuild the legacy environmental panel in the new application after domain and adapter contracts are stable: historical weather charts, humidity/UV context, scene discovery, satellite preview and NDVI context.
7. **Verification** — contract tests for units, provenance, bounds, stale cache, provider errors, unauthorized location access, cloud/quality filtering, and parity against known legacy response fixtures.

## Non-goals and safeguards

- This is not a satellite internet / Starlink connectivity subsystem. It is a data-provider and Earth-observation integration.
- No direct provider calls from the client for bulk ingestion.
- No secrets embedded in client binaries or browser code.
- No automatic inference of precise coordinates or parcel boundaries.
- No conflation of UV/humidity weather estimates with Sentinel-2 imagery.
- No full satellite raster storage in ordinary observation rows.
- No changes to production Supabase schema, data, authentication, RLS or deployed functions as part of the Rust core work.
- No claim of live satellite coverage or live weather: each product has its own temporal cadence, spatial resolution, cloud/quality limitations and provider availability.

## Legacy source-of-truth files

- `batch-tracker/environmental-data.js`
- `supabase/functions/nasa-power-agroclimate/index.ts`
- `supabase/functions/nasa-power-scheduled-import/index.ts`
- `supabase/functions/copernicus-sentinel-catalogue/index.ts`
- `supabase/functions/earth-search-sentinel2-ndvi-preview/index.ts`
- `docs/environmental-data-integration.md`
- `docs/architecture/iot-et-donnees-publiques.md`
- `docs/architecture/sentinel-2-statistical-processing.md`


## Compartment Green Tech — ownership boundary

Cette fonctionnalité appartient exclusivement au contexte **Green Tech** défini dans ADR-008. Elle ne fait pas partie du domaine Mycologie ni du domaine Laboratoire. La présence d'une carte environnementale dans une fiche de culture ne change pas cette propriété : l'écran peut composer des données de plusieurs contextes, mais les modèles, autorisations et stockages restent séparés.

Green Tech est propriétaire des sites/coordonnées, des observations externes, des séries météo, des métadonnées de scènes, des indices télédétectés, des sources OSINT environnementales et de leur provenance. Mycologie ne reçoit qu'une référence explicite à un site ou à une observation lorsqu'un cas d'utilisation le nécessite. Laboratoire ne reçoit qu'une référence explicite si une procédure documente un contexte de terrain.

### Sources historiques et extension EO Africa / Dunia

Le dépôt contient également une stratégie Dunia / EO Africa (docs/architecture/dunia-africa-data-integration.md). Elle constitue une piste d'accès et de traitement Earth Observation dans Green Tech, pas une nouvelle couche métier et pas une API dont la disponibilité serait présumée.

Ordre d'intégration :
- conserver d'abord les quatre fonctions existantes listées ci-dessus ;
- garder Sentinel-1, Sentinel-3, Sentinel-5P, SMOS, DEM et Landsat comme sources/capacités candidates, chacune avec résolution, cadence, géométrie, qualité et limites propres ;
- ne brancher Dunia/Sandbox/Application Hub qu'après vérification réelle du compte, des quotas, des conditions de redistribution et d'une méthode d'exécution automatisable ;
- ne jamais fusionner les sorties de ces sources dans une valeur générique « santé de culture ».

Le terme OSINT doit être traité comme une capacité de collecte et de qualification de sources publiques, avec registre de source, licence/conditions, date de publication, date de collecte, méthode, niveau de confiance et limites. Il ne doit pas devenir un fourre-tout : seules les données environnementales et géospatiales relèvent de Green Tech. Les informations de laboratoire et les identités biologiques restent dans leurs contextes propriétaires.

### État de compartimentation

Le modèle environnemental, les types de requête, la validation de période et le port fournisseur sont désormais extraits dans le crate `cultureops-green-tech`, avec leurs tests. Le port de lecture transactionnel reste dans `cultureops-core` comme frontière applicative, car il dépend de `ApplicationContext` et `ApplicationTransaction`. `cultureops-core` ré-exporte encore temporairement les types Green Tech pour préserver la compatibilité des consommateurs historiques ; cette passerelle devra être supprimée lorsque les cas d'usage seront migrés. Les fonctions Edge ne sont pas encore connectées au nouveau client. L'extraction de Mycologie et Laboratoire reste à faire.
