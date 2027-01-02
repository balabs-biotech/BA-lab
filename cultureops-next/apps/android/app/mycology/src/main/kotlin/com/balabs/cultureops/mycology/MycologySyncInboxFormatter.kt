package com.balabs.cultureops.mycology

import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

internal data class MycologySyncInboxEntry(
    val operationId: String,
    val phase: String,
    val detail: String?,
    val attemptCount: Int,
    val lastAttemptAtEpochSeconds: Long?,
    val deliveryLeaseExpiresAtEpochSeconds: Long?,
    val retryNotBeforeEpochSeconds: Long?,
)

internal object MycologySyncInboxFormatter {
    fun format(entries: List<MycologySyncInboxEntry>): List<String> {
        if (entries.isEmpty()) return listOf("Aucune opération de synchronisation enregistrée.")

        return entries.map { entry ->
            val phase = when (entry.phase) {
                "pending" -> "En attente"
                "acknowledged" -> "Synchronisé"
                "conflicted" -> "Conflit"
                "rejected" -> "Rejeté"
                else -> "État inconnu"
            }
            val detail = when (entry.detail) {
                "concurrent_modification" -> "Modification concurrente"
                "deleted_remotely" -> "Supprimé à distance"
                "permission_revoked" -> "Autorisation révoquée"
                "unsupported_protocol_version" -> "Version de protocole non prise en charge"
                "unsupported_payload_schema" -> "Format de données non pris en charge"
                "invalid_envelope" -> "Enveloppe invalide"
                "payload_digest_mismatch" -> "Empreinte du contenu invalide"
                "operation_id_payload_mismatch" -> "Identifiant et contenu incohérents"
                else -> null
            }
            buildString {
                append(entry.operationId)
                append(" · ")
                append(phase)
                if (detail != null) {
                    append(" · ")
                    append(detail)
                }
                append(" · ")
                append(entry.attemptCount)
                append(" tentative(s)")
                entry.lastAttemptAtEpochSeconds?.let {
                    append(" · Dernière tentative ")
                    append(formatUtc(it))
                }
                entry.deliveryLeaseExpiresAtEpochSeconds?.let {
                    append(" · Bail jusqu'au ")
                    append(formatUtc(it))
                }
                entry.retryNotBeforeEpochSeconds?.let {
                    append(" · Nouvelle tentative après ")
                    append(formatUtc(it))
                }
            }
        }
    }

    private fun formatUtc(epochSeconds: Long): String =
        SimpleDateFormat("yyyy-MM-dd HH:mm:ss 'UTC'", Locale.ROOT).apply {
            timeZone = TimeZone.getTimeZone("UTC")
        }.format(Date(epochSeconds * 1000L))
}
