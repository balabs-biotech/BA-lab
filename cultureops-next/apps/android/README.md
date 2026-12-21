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

These are native installable product shells, not completed métier screens. The common Activity calls the Rust JNI bridge to verify its canonical product profile and displays whether the Rust runtime is connected. `NativeProductBridge.nativeCanAccess(productCode, capabilityCode)` also exposes the Rust capability policy to Android: shared services are allowed for all three clients, only the owning domain capability is allowed, and unknown codes are denied. Each module owns its launcher entry point, product code and icon. The bridge currently exposes product identity and capability authorization only. Authentication, offline database wiring, synchronization and domain operations/screens are subsequent milestones. Application IDs are development identifiers and must be confirmed before store publication.
