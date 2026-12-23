# GreenTech interface integration

This document records the first connected Web and Android GreenTech workspaces. It does not change the shared Rust domain model or the other two product applications.

## Product boundaries

- Web entry point: `cultureops-next/apps/web/greentech/`.
- Android product: `:app:greentech`.
- Shared native session runtime: `:shared-shell` plus the Rust JNI bridge.
- Legacy `batch-tracker/` is reference-only and is not imported by either new application.

## Web integration

### Identity

- Supabase Auth uses the publishable key and password grant.
- The browser client sets `persistSession: false`; session tokens are not written to browser storage.
- The UI resolves the current user and queries `organization_members` with an explicit `user_id` filter.
- Exactly one visible organization membership is required. Zero or multiple memberships fail closed.
- Data requests remain subject to Supabase RLS.

### Sites

- The canonical register is `public.locations`.
- Reads are filtered by the validated `organization_id`.
- Site creation is supported in the GreenTech Web workspace.
- Coordinates may be omitted at creation. Adding or changing coordinates requires explicit latitude and longitude entry; the adapter records `coordinate_source = user_confirmed`.
- No browser geolocation is inferred or silently stored.

### NASA POWER

- Refresh goes through the existing `nasa-power-agroclimate` Edge Function.
- Persisted observations are read from `public.environmental_observations`, scoped by location, provider `NASA_POWER`, and dataset `POWER_DAILY_AGRO`.
- The date window is bounded to 366 days and defaults to the previous 30 completed days.
- If refresh fails, already persisted observations remain readable.
- UI shows variable, value, unit, observation date, quality flag, source parameter, and approximate spatial resolution.
- NASA POWER grid estimates are not described as local sensor measurements.

### Sentinel-2

- Catalogue search uses the existing `copernicus-sentinel-catalogue` Edge Function.
- Search windows are limited to 180 completed days, with a configurable cloud-cover threshold and result limit.
- NDVI preview uses the existing `earth-search-sentinel2-ndvi-preview` Edge Function and displays its returned image and statistics.
- The NDVI preview is an approximate context window around the site's point, not a parcel polygon or yield measurement. The UI identifies this limitation.

## Android integration

- Password grant is handled by `SupabasePasswordAuthClient`.
- Tokens are passed to `SupabaseSessionOperationRunner.establish`; Rust-backed validation resolves user and organization before the refresh token is persisted in Android Keystore.
- Access tokens remain in the session coordinator's memory. `executeAuthenticated` passes them only into a worker operation; callbacks receive operation results, not tokens.
- The GreenTech native screen reads `public.locations` through a user-scoped PostgREST request with an explicit organization filter and RLS.
- The Environment view invokes `nasa-power-agroclimate` and reads persisted observations for the previous 30 completed days.
- The Satellite view searches the Copernicus Sentinel-2 L2A catalogue for the previous 90 completed days, opens sanitized Copernicus browser links, and requests NDVI PNG previews from Earth Search / AWS Open Data.
- Native Sentinel-2 catalogue discovery and NDVI PNG rendering are connected. The preview remains a regional context window around the site point, not a parcel polygon.

## Automated checks

Web:
```sh
node cultureops-next/scripts/check-greentech-workspaces.mjs
```

Android:
```sh
gradle -p cultureops-next/apps/android :shared-shell:testDebugUnitTest :app:greentech:testDebugUnitTest
```

The CI workflow `.github/workflows/cultureops-greentech-web.yml` checks Web modules and data contracts. The CultureOps Rust Core workflow builds the three Android products and runs shared-shell and GreenTech native unit tests.

## Validation boundary

Unit and structural tests do not replace a live authenticated browser/device run against the configured Supabase project. The live login, tenant RLS behavior, Edge Function deployment, and real site/scene availability must be verified in an authenticated session before declaring end-to-end acceptance.

## Non-technical user experience

GreenTech is intended for farmers, farm operators, field teams, and first-time users—not only agronomists or technicians. The default workflow therefore starts with plain-language actions:

1. Add an exploitation, greenhouse, or parcel using a name and short code. Coordinates can be added later.
2. Select the site to consult available weather trends. NASA POWER estimates are clearly distinguished from measurements taken directly on the field.
3. Browse satellite images to observe vegetation changes. NDVI is introduced as an image-based vegetation indicator, with its limitations explained in ordinary language.

Technical implementation and provenance remain available, but are progressively disclosed rather than required to complete the basic workflow. Labels prioritize everyday terms such as “Mes exploitations”, “Météo & observations”, and “Observer la végétation”. The onboarding explicitly warns that regional satellite estimates do not replace local measurements and that a point-based NDVI preview is not a parcel boundary.

This is an initial usability layer, not a claim of completed accessibility or field-user validation. The next acceptance step is task-based testing with non-technical users, including mobile use, low digital literacy, and Arabic/Darija guidance.

## Multilingual interface foundation

The first Web localization slice supports French, English, and Arabic. A visible language selector changes the core navigation, first-use guide, introductory copy, and sign-in labels. The selected locale is stored as a non-sensitive UI preference; authentication tokens are not stored by this preference mechanism. Arabic sets the document language and right-to-left direction.

The Web runtime now routes the main interactive states through the same French, English, and Arabic message catalogue: authentication status, site loading and empty/error states, coordinate updates, site creation, weather loading/cache/error/empty states, satellite search/empty/error states, and NDVI calculation feedback. Count and date/name messages use named interpolation values rather than concatenating translated fragments. The locale runtime retains French fallback for missing keys. This pass does not yet translate every static label, every low-level validation error originating in the data adapter, all table metadata, or all detailed NDVI statistics; those remain explicit follow-up work. Android localization and Arabic/Darija wording are separate later steps and are not part of this Web change.
