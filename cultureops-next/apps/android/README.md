# CultureOps Android applications

This Gradle workspace produces three separately installable Android applications. Each product has its own application ID, launcher label, launcher artwork and activity entry point. They share only the native shell library in `:shared-shell`.

| Product | Gradle project | Android application ID |
|---|---|---|
| Mycology | `:app:mycology` | `com.balabs.cultureops.mycology` |
| Laboratory | `:app:laboratory` | `com.balabs.cultureops.laboratory` |
| GreenTech | `:app:greentech` | `com.balabs.cultureops.greentech` |

## Build

From `cultureops-next/` with Rust stable, JDK 17, Gradle 8.9, Android SDK platform 35 and Android NDK 27.2:

```sh
gradle -p apps/android :app:mycology:assembleDebug
gradle -p apps/android :app:laboratory:assembleDebug
gradle -p apps/android :app:greentech:assembleDebug
```

Before building the APKs, compile and stage the shared Rust JNI library for arm64-v8a:

```sh
bash scripts/build-android-rust.sh
```

Build all three in one invocation:

```sh
gradle -p apps/android :app:mycology:assembleDebug :app:laboratory:assembleDebug :app:greentech:assembleDebug
```

The CI cross-compiles the Rust JNI library, packages it in the shared shell, executes the three-module build and checks each manifest, package identity, product code, activity and icon.

## Current scope

These are native installable product shells, not completed métier screens. The common Activity calls the Rust JNI bridge to verify its canonical product profile and displays whether the Rust runtime is connected. `NativeProductBridge.nativeCanAccess(productCode, capabilityCode)` also exposes the Rust capability policy to Android: shared services are allowed for all three clients, only the owning domain capability is allowed, and unknown codes are denied. Each module owns its launcher entry point, product code and icon. The bridge exposes product identity, capability authorization and `nativeOpenLocalStore(path)`. Each Android product opens its own SQLite database under its private `filesDir` through the Rust `cultureops-storage-sqlite` adapter; schema initialization/migration therefore stays in Rust. The shell reports whether the local store opened successfully. This is the first Android persistence connection, not yet a domain-record CRUD screen, complete authentication flow or synchronization worker. The shared shell now also contains a refresh-token vault: AES-256-GCM encryption uses an Android Keystore key, and app-private preferences hold only the encrypted refresh token and IV. Access tokens are not accepted by this vault. Application IDs are development identifiers and must be confirmed before store publication.


## Authentication boundary

The current Rust/JNI bridge validates an access token that has already been issued; it is not a complete sign-in or session lifecycle. Android now has a Keystore-backed refresh-token vault, a testable session coordinator, and an injectable Supabase Auth refresh-token HTTP client. The client handles token rotation responses and distinguishes rejected credentials from network/server failures. The coordinator, refresh client, Keystore vault and Rust/JNI validator adapter now have concrete implementations, but they are not yet assembled or invoked by a product Activity. Background execution, sign-in UI and logout UI remain outstanding. Protected GreenTech data remains disconnected. The required security and verification contract is documented in [Android Supabase session lifecycle](../../docs/architecture/android-supabase-session-lifecycle.md).
