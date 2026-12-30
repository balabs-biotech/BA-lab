package com.balabs.cultureops.mycology

/**
 * JNI boundary owned by the Mycology application. Its native library is packaged
 * only by this application module, not by the shared product shell.
 */
internal object MycologyNativeBridge {
    init {
        System.loadLibrary("cultureops_mycology_bridge")
    }

    external fun nativeRunMycologySyncOnce(
        databasePath: String,
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): String?
}
