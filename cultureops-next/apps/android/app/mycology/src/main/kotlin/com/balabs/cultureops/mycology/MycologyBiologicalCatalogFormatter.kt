package com.balabs.cultureops.mycology

internal data class MycologyCatalogSpecies(
    val id: String,
    val scientificName: String,
)

internal data class MycologyCatalogStrain(
    val id: String,
    val speciesId: String,
    val designation: String,
)

internal object MycologyBiologicalCatalogFormatter {
    fun format(
        versionId: String,
        species: List<MycologyCatalogSpecies>,
        strains: List<MycologyCatalogStrain>,
    ): List<String> {
        val speciesNames = species.associate { it.id to it.scientificName }
        return buildList {
            add("Version du catalogue : $versionId")
            add("ESPÈCES · ${species.size}")
            if (species.isEmpty()) {
                add("Aucune espèce dans cette version.")
            } else {
                species.forEach { item ->
                    add("${item.scientificName} · ${item.id}")
                }
            }
            add("SOUCHES · ${strains.size}")
            if (strains.isEmpty()) {
                add("Aucune souche dans cette version.")
            } else {
                strains.forEach { strain ->
                    val speciesName = speciesNames[strain.speciesId]
                        ?: "Espèce non résolue (${strain.speciesId})"
                    add("${strain.designation} · $speciesName")
                }
            }
        }
    }
}
