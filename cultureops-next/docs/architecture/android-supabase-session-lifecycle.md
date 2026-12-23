# Android Supabase session lifecycle

Status: implementation contract for the Android product shells

## Scope

This contract applies to the three separately installed CultureOps Android applications through `:shared-shell`. It does not merge their product identities or domain permissions. GreenTech remains the active product integration target; Mycology and Laboratory only consume shared authentication infrastructure when their own screens are ready.

The existing Rust session adapter remains authoritative for validating a bearer token and deriving the user's organization from RLS-protected `organization_members` rows. Android must never submit a trusted organization ID as a substitute for that lookup.

## Token handling

- The access token is short-lived and stays in process memory only. It must not be written to SQLite, ordinary preferences, logs, crash reports, saved-instance state, or navigation arguments.
- The refresh token is the only session credential persisted on device. Persist it encrypted with an AES-GCM key generated in Android Keystore; store only ciphertext and its IV in app-private preferences.
- Do not implement a custom key derivation scheme or ship an encryption key in the APK.
- Keep Android backup disabled for the application data containing the encrypted refresh token.
- Never log token values or include them in user-facing error messages.

## Sign-in, refresh, validation

1. Sign-in must use the configured Supabase project URL and publishable key with the public Auth API. A service-role key must never be shipped in an Android application.
2. Keep the returned access token in memory and persist the refresh token through the Keystore-backed vault.
3. Before protected work, validate the access token through the existing Rust/JNI session boundary. The resulting user and organization scope is derived by Rust; callers cannot supply or override it.
4. Refresh through Supabase Auth's refresh-token grant when the access token is expired or near expiry. Persist the rotated refresh token before exposing the new session as usable.
5. If refresh is rejected, clear the in-memory access token and encrypted refresh token, then require sign-in again.
6. If refresh cannot reach the service, do not silently treat the session as authenticated. Preserve the encrypted refresh token for a later retry, but keep protected operations locked until a fresh token has been validated.
7. A logout clears memory and deletes the encrypted refresh-token record. It must be safe to call more than once.

## Failure and tenant boundaries

- Missing, malformed, expired, revoked, or unvalidated credentials fail closed.
- Zero organization memberships and multiple memberships remain explicit errors. Multiple memberships require a future explicit organization selector backed by a fresh server-side membership check.
- UI state must distinguish signed out, validating, authenticated, refresh required/offline, and rejected. Offline availability may expose only explicitly cached data whose own authorization and freshness policy permits it; it must not imply an active server session.
- Each product keeps its own private SQLite store. Shared authentication does not imply shared domain records or cross-product navigation.

## Required verification before UI integration

- Unit tests for vault save/load/replace/delete, corrupted ciphertext, and missing Keystore key.
- Session tests for cold start, successful refresh and token rotation, rejected refresh, network failure, expiry, logout, and repeated logout.
- Contract tests proving access tokens never reach persistent storage and caller-provided organization IDs are ignored.
- Android build and test tasks must run in CI for the shared shell and all three product modules.
- GreenTech UI integration is not complete until a real sign-in flow, session restoration, protected data loading, expired-session handling, and logout are exercised end to end.

## Current implementation boundary

The production Supabase project was identified from `batch-tracker/supabase/README.md` (project ref `axcouwiodqsauwnsiotn`, region `eu-west-3`) and cross-checked against the public URL and publishable key in the historical `batch-tracker/tracker.js` and `batch-tracker/environmental-data.js` configuration. The GreenTech Android app now injects this URL and publishable key through its own generated `BuildConfig`. The key is explicitly the public publishable key, not a service-role or secret key; the configuration is not added to Mycology or Laboratory.

The shared Android shell contains an AES-GCM refresh-token vault backed by Android Keystore and app-private preferences, a session coordinator, an injectable Supabase Auth refresh-token HTTP client, and an adapter to the existing Rust/JNI validator. The coordinator validates server-side identity before persisting a rotated refresh token and exposing an access token in memory. Rejected refreshes clear credentials; network failures preserve the encrypted refresh token but keep protected requests locked. The `SupabaseSessionOperationRunner` executes synchronous coordinator operations on a caller-provided worker executor and delivers token-free state results on a separate callback executor. Its tests verify worker/callback separation and failure delivery. `AndroidSupabaseSessionFactory` assembles the vault, refresh client and Rust validator. GreenTech's Activity now exposes a factory method bound to its verified project configuration, but does not yet start the runner.

Sign-in UI, password/OAuth credential entry, logout UI and protected GreenTech data loading remain absent. The tests use fakes for HTTP, storage and JNI; they do not prove a live Supabase exchange or actual Android Keystore behavior. The product shell still displays placeholder domain screens. Do not describe this as a complete authentication system.
