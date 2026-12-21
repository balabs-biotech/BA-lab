# CultureOps Android applications

This Gradle workspace produces three separately installable Android applications. Each product has its own application ID, launcher label, launcher artwork and activity entry point. They share only the native shell library in `:shared-shell`.

| Product | Gradle project | Android application ID |
|---|---|---|
| Mycology | `:app:mycology` | `com.balabs.cultureops.mycology` |
| Laboratory | `:app:laboratory` | `com.balabs.cultureops.laboratory` |
| GreenTech | `:app:greentech` | `com.balabs.cultureops.greentech` |

## Build

From `cultureops-next/` with JDK 17, Gradle 8.9 and Android SDK platform 35:

```sh
gradle -p apps/android :app:mycology:assembleDebug
gradle -p apps/android :app:laboratory:assembleDebug
gradle -p apps/android :app:greentech:assembleDebug
```

Build all three in one invocation:

```sh
gradle -p apps/android :app:mycology:assembleDebug :app:laboratory:assembleDebug :app:greentech:assembleDebug
```

The CI executes the three-module build and checks each manifest, package identity, activity and product icon.

## Current scope

These are native installable product shells, not completed métier screens. The common Activity renders the product identity and description; each module owns its launcher entry point and icon. Rust FFI/JNI integration, authentication, offline database wiring, synchronization and domain screens are subsequent milestones. Application IDs are development identifiers and must be confirmed before store publication.
