package com.balabs.cultureops.mycology

/**
 * JNI boundary owned by the Mycology application. Its native library is packaged
 * only by this application module, not by the shared product shell.
 */
internal object MycologyNativeBridge {
    init {
        System.loadLibrary("cultureops_mycology_bridge")
    }

    external fun nativeCreateCultivationCycle(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        cycleId: String,
        cultureId: String,
        materialReference: String,
        eventId: String,
        occurredAt: Long,
    ): String?

    external fun nativeBeginCultivationFruiting(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        cycleId: String,
        eventId: String,
        occurredAt: Long,
    ): String?

    external fun nativeRecordCultivationHarvest(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        cycleId: String,
        eventId: String,
        flushNumber: Int,
        freshWeightG: Double,
        occurredAt: Long,
    ): String?

    external fun nativeReportCultivationContamination(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        cycleId: String,
        eventId: String,
        observation: String,
        occurredAt: Long,
    ): String?

    external fun nativeAbortCultivationCycle(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        cycleId: String,
        eventId: String,
        reason: String,
        occurredAt: Long,
    ): String?

    external fun nativeCloseCultivationCycle(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        cycleId: String,
        eventId: String,
        occurredAt: Long,
    ): String?

    external fun nativeListCultivationCycles(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
    ): String?

    external fun nativeListSyncInbox(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        limit: Int,
    ): String?

    external fun nativeListBiologicalCatalogVersions(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
    ): String?

    external fun nativeLoadBiologicalCatalog(
        databasePath: String,
        userId: String,
        organizationId: String,
        requestId: String,
        versionId: String,
    ): String?

    external fun nativeRunMycologySyncOnce(
        databasePath: String,
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): String?
}
