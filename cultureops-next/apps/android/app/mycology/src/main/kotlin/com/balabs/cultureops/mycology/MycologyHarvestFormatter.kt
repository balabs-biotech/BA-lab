package com.balabs.cultureops.mycology

import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

data class MycologyHarvestRecord(
    val cycleId: String,
    val flushNumber: Int,
    val freshWeightGrams: Double,
    val occurredAtEpochSeconds: Long,
)

object MycologyHarvestFormatter {
    private val timestampFormatter = DateTimeFormatter
        .ofPattern("yyyy-MM-dd HH:mm")
        .withZone(ZoneOffset.UTC)

    fun format(records: List<MycologyHarvestRecord>): List<String> {
        if (records.isEmpty()) return listOf("Aucune récolte enregistrée.")

        return records
            .sortedWith(compareBy<MycologyHarvestRecord> { it.occurredAtEpochSeconds }.thenBy { it.cycleId })
            .map { record ->
                val timestamp = if (record.occurredAtEpochSeconds > 0L) {
                    timestampFormatter.format(Instant.ofEpochSecond(record.occurredAtEpochSeconds))
                } else {
                    "Date inconnue"
                }
                "${record.cycleId} · Flush ${record.flushNumber} · ${record.freshWeightGrams} g · $timestamp UTC"
            }
    }
}
