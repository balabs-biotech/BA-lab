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

The repository has a Rust validator and a Kotlin JNI wrapper for already-issued access tokens. The shared Android shell now has an AES-GCM refresh-token vault backed by Android Keystore and app-private preferences, with unit tests for save/restore, rotation, clearing, blank input and corrupted ciphertext. The shared shell now also contains a testable session coordinator. It restores a stored refresh token through an injected refresh-client boundary, validates the resulting access token through an injected server-side validator, persists a rotated refresh token only after validation, preserves the stored token on network failure while locking protected work, and clears credentials on rejection or logout. Unit tests cover these state transitions with fakes. A Supabase Auth refresh-token HTTP client now implements the public `/auth/v1/token?grant_type=refresh_token` flow with HTTPS project URL validation, publishable-key header, bounded connect/read timeouts, rotated-token parsing, and fail-closed response handling. Its transport is injectable for unit tests. The concrete JNI validator adapter now connects the coordinator's validation port to the existing Rust bridge, while keeping Rust authoritative for user and organization scope. These components are not yet assembled or invoked by a product Activity. Sign-in UI, background-thread orchestration, and logout UI are still absent. The HTTP tests use a fake transport and do not prove a live Supabase exchange; coordinator tests use fakes and do not prove real Android Keystore behavior. The product shell still displays placeholder domain screens. Do not describe this as a complete authentication system.
