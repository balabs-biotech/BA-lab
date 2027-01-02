import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";

const root = new URL("../apps/android/", import.meta.url);
const products = [
  { module: "mycology", label: "CultureOps Mycology", applicationId: "com.balabs.cultureops.mycology", domain: "Mycology", productCode: 1 },
  { module: "laboratory", label: "CultureOps Laboratory", applicationId: "com.balabs.cultureops.laboratory", domain: "Laboratory", productCode: 2 },
  { module: "greentech", label: "CultureOps GreenTech", applicationId: "com.balabs.cultureops.greentech", domain: "GreenTech", productCode: 3 },
];

const ids = new Set();
const shared = new URL("shared-shell/src/main/kotlin/com/balabs/cultureops/shared/NativeProductBridge.kt", root);
const nativeBuild = new URL("../../scripts/build-android-rust.sh", root);
assert.ok(existsSync(shared), "missing Kotlin JNI bridge wrapper");
assert.ok(existsSync(nativeBuild), "missing Rust Android native build script");
const sharedGradle = readFileSync(new URL("shared-shell/build.gradle.kts", root), "utf8");
assert.ok(sharedGradle.includes("sourceCompatibility = JavaVersion.VERSION_17"), "shared shell Java source target must be 17");
assert.ok(sharedGradle.includes('jvmTarget = "17"'), "shared shell Kotlin target must be 17");
const bridgeText = readFileSync(shared, "utf8");
assert.ok(bridgeText.includes('System.loadLibrary("cultureops_product_bridge")'), "Kotlin must load the Rust native library");
assert.ok(bridgeText.includes("external fun nativeProfileJson(productCode: Int): String?"), "Kotlin must expose the Rust product profile method");
assert.ok(bridgeText.includes("external fun nativeCanAccess(productCode: Int, capabilityCode: Int): Boolean"), "Kotlin must expose the Rust capability policy method");
assert.ok(bridgeText.includes("external fun nativeOpenLocalStore(path: String): Boolean"), "Kotlin must expose Rust-owned SQLite initialization");

const mycologyRuntime = new URL("app/mycology/src/main/kotlin/com/balabs/cultureops/mycology/MycologySyncRunner.kt", root);
const mycologyFactory = new URL("app/mycology/src/main/kotlin/com/balabs/cultureops/mycology/AndroidMycologySyncFactory.kt", root);
const mycologyTests = new URL("app/mycology/src/test/kotlin/com/balabs/cultureops/mycology/MycologySyncRunnerTest.kt", root);
assert.ok(existsSync(mycologyRuntime), "Mycology sync orchestration must be owned by the Mycology application module");
assert.ok(existsSync(mycologyFactory), "Mycology sync composition must be owned by the Mycology application module");
assert.ok(existsSync(mycologyTests), "Mycology sync contract tests must live with the Mycology application");
assert.ok(!existsSync(new URL("shared-shell/src/main/kotlin/com/balabs/cultureops/shared/MycologySyncRunner.kt", root)), "shared shell must not own Mycology sync policy");
assert.ok(!existsSync(new URL("shared-shell/src/main/kotlin/com/balabs/cultureops/shared/AndroidMycologySyncFactory.kt", root)), "shared shell must not compose the Mycology runtime");
assert.ok(!existsSync(new URL("shared-shell/src/test/kotlin/com/balabs/cultureops/shared/MycologySyncRunnerTest.kt", root)), "Mycology sync tests must not be coupled to shared shell tests");

// Native Mycology sync is a product-owned runtime, not a feature of the shared product bridge.
const mycologyNative = new URL("app/mycology/src/main/kotlin/com/balabs/cultureops/mycology/MycologyNativeBridge.kt", root);
const mycologyNativeCrate = new URL("../../crates/cultureops-mycology-android-bridge/Cargo.toml", root);
const productBridgeRust = new URL("../../crates/cultureops-product-bridge/src/lib.rs", root);
assert.ok(existsSync(mycologyNative), "Mycology must own its JNI wrapper");
assert.ok(existsSync(mycologyNativeCrate), "Mycology must have a dedicated Rust Android bridge crate");
assert.ok(!readFileSync(productBridgeRust, "utf8").includes("run_one_mycology_cultivation_sync_worker"), "shared product bridge must not compose the Mycology sync worker");
assert.ok(!bridgeText.includes("nativeRunMycologySyncOnce"), "shared Kotlin bridge must not expose Mycology sync");
const mycologyNativeText = readFileSync(mycologyNative, "utf8");
const mycologyFactoryText = readFileSync(mycologyFactory, "utf8");
assert.ok(mycologyNativeText.includes('System.loadLibrary("cultureops_mycology_bridge")'), "Mycology must load its dedicated native library");
assert.ok(mycologyNativeText.includes("external fun nativeRunMycologySyncOnce("), "Mycology must expose its native sync entry point");
const shellActivityText = readFileSync(new URL("shared-shell/src/main/kotlin/com/balabs/cultureops/shared/ProductShellActivity.kt", root), "utf8");
assert.ok(shellActivityText.includes('protected open val localDatabaseFileName = "cultureops-next.sqlite"'), "shared shell must keep its existing default database filename for GreenTech");
assert.ok(shellActivityText.includes("filesDir.resolve(localDatabaseFileName)"), "shared shell storage must use the product-owned database filename");
const mycologyActivityText = readFileSync(new URL("app/mycology/src/main/kotlin/com/balabs/cultureops/mycology/MainActivity.kt", root), "utf8");
const laboratoryActivityText = readFileSync(new URL("app/laboratory/src/main/kotlin/com/balabs/cultureops/laboratory/MainActivity.kt", root), "utf8");
assert.ok(mycologyActivityText.includes("catalogDetailView"), "Mycology catalogue versions must render into a dedicated detail panel");
assert.ok(!mycologyActivityText.includes("target.parent as? LinearLayout"), "catalogue selection must not infer its destination from a parent view");
assert.ok(mycologyActivityText.includes('override val localDatabaseFileName = "cultureops-mycology.sqlite"'), "Mycology must own a dedicated local database file");
assert.ok(laboratoryActivityText.includes('override val localDatabaseFileName = "cultureops-laboratory.sqlite"'), "Laboratory must own a dedicated local database file");
assert.ok(mycologyFactoryText.includes("cultureops-mycology.sqlite"), "Mycology sync factory must use its product-owned database file");
assert.ok(!mycologyNativeText.includes("cultureops-next.sqlite"), "Mycology must not open the legacy shared database file");
const mycologyNativeRust = readFileSync(new URL("../../crates/cultureops-mycology-android-bridge/src/lib.rs", root), "utf8");
assert.ok(mycologyNativeRust.includes("Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeRunMycologySyncOnce"), "Rust JNI export must match the Mycology Kotlin wrapper");
const nativeBuildText = readFileSync(nativeBuild, "utf8");
assert.ok(nativeBuildText.includes("rustup target add \"${TARGET}\""), "native build must install the Android Rust standard-library target before cross-compiling");
assert.ok(nativeBuildText.includes("cultureops-mycology-android-bridge"), "native build must compile the Mycology bridge crate");
assert.ok(nativeBuildText.includes("apps/android/app/mycology/src/main/jniLibs/arm64-v8a"), "native build must stage Mycology JNI library inside its app module");

const shellActivity = readFileSync(new URL("shared-shell/src/main/kotlin/com/balabs/cultureops/shared/ProductShellActivity.kt", root), "utf8");
assert.ok(shellActivity.includes("filesDir.resolve(localDatabaseFileName)"), "SQLite must be stored in the private Android files directory using the product-owned filename");
assert.ok(shellActivity.includes("STOCKAGE LOCAL SQLITE"), "the shell must expose local storage readiness");

for (const product of products) {
  const app = new URL(`app/${product.module}/`, root);
  const gradle = new URL("build.gradle.kts", app);
  const manifest = new URL("src/main/AndroidManifest.xml", app);
  const activity = new URL(`src/main/kotlin/com/balabs/cultureops/${product.module}/MainActivity.kt`, app);
  const icon = new URL("src/main/res/drawable/ic_product.xml", app);
  for (const [file, description] of [[gradle, "Gradle app module"], [manifest, "Android manifest"], [activity, "product activity"], [icon, "product icon"]]) {
    assert.ok(existsSync(file), `missing ${description} for ${product.module}`);
  }
  const gradleText = readFileSync(gradle, "utf8");
  assert.ok(gradleText.includes("sourceCompatibility = JavaVersion.VERSION_17"), `${product.module} Java source target must be 17`);
  assert.ok(gradleText.includes('jvmTarget = "17"'), `${product.module} Kotlin target must be 17`);
  const manifestText = readFileSync(manifest, "utf8");
  const strings = new URL("src/main/res/values/strings.xml", app);
  const activityText = readFileSync(activity, "utf8");
  assert.ok(gradleText.includes(`applicationId = "${product.applicationId}"`), `wrong applicationId for ${product.module}`);
  assert.ok(gradleText.includes('implementation(project(":shared-shell"))'), `${product.module} must reuse only the shared shell`);
  assert.ok(!gradleText.includes(":app:"), `${product.module} must not depend on another product application`);
  const labelResource = manifestText.match(/android:label="@string\/([^"]+)"/)?.[1];
  const labelIsCorrect = manifestText.includes(`android:label="${product.label}"`) ||
    (labelResource && existsSync(strings) &&
      readFileSync(strings, "utf8").includes(`<string name="${labelResource}">${product.label}</string>`));
  assert.ok(labelIsCorrect, `wrong app label for ${product.module}`);
  assert.match(manifestText, /android:exported="true"/);
  assert.match(manifestText, /android.intent.action.MAIN/);
  assert.ok(activityText.includes(`"${product.domain}"`), `wrong domain binding for ${product.module}`);
  assert.ok(activityText.includes(`productCode = ${product.productCode}`), `wrong Rust product code for ${product.module}`);
  ids.add(product.applicationId);
}
assert.equal(ids.size, 3, "Android application IDs must be unique");

const settings = readFileSync(new URL("settings.gradle.kts", root), "utf8");
for (const module of [":shared-shell", ":app:mycology", ":app:laboratory", ":app:greentech"]) {
  assert.ok(settings.includes(`"${module}"`), `missing Gradle project ${module}`);
}
console.log("CultureOps: three independent Android application modules verified.");
