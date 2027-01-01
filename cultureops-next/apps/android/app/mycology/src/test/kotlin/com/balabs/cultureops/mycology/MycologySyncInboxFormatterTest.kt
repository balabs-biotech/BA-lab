package com.balabs.cultureops.mycology

import org.junit.Assert.assertEquals
import org.junit.Test

class MycologySyncInboxFormatterTest {
    @Test
    fun formatsDurablePhasesAndAttemptMetadataWithoutPayloads() {
        val entries = listOf(
            MycologySyncInboxEntry("op-pending", "pending", null, 2, 1_735_689_600L, null, 1_735_689_900L),
            MycologySyncInboxEntry("op-ack", "acknowledged", null, 1, 1_735_689_500L, null, null),
            MycologySyncInboxEntry("op-conflict", "conflicted", "permission_revoked", 3, 1_735_689_400L, null, null),
            MycologySyncInboxEntry("op-rejected", "rejected", "payload_digest_mismatch", 1, 1_735_689_300L, null, null),
        )

        assertEquals(
            listOf(
                "op-pending · En attente · 2 tentative(s) · Nouvelle tentative après 2025-01-01 00:05 UTC",
                "op-ack · Synchronisé · 1 tentative(s)",
                "op-conflict · Conflit · Autorisation révoquée · 3 tentative(s)",
                "op-rejected · Rejeté · Empreinte du contenu invalide · 1 tentative(s)",
            ),
            MycologySyncInboxFormatter.format(entries),
        )
    }

    @Test
    fun formatsAnEmptyInbox() {
        assertEquals(
            listOf("Aucune opération de synchronisation enregistrée."),
            MycologySyncInboxFormatter.format(emptyList()),
        )
    }
}
