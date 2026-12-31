package com.balabs.cultureops.mycology

internal object MycologyCycleDetailFormatter {
    fun format(
        cycleId: String,
        status: String,
        culture: String,
        material: String,
        eventCount: Int,
        lastFlush: Int,
        eventDescriptions: List<String>,
    ): List<String> = buildList {
        add(cycleId)
        add("Statut : $status")
        add("Culture : $culture")
        add("Substrat : $material")
        add("Événements : $eventCount · Récoltes : $lastFlush")
        add("Historique")
        if (eventDescriptions.isEmpty()) {
            add("Aucun événement enregistré.")
        } else {
            eventDescriptions.forEach { add("• $it") }
        }
    }
}
