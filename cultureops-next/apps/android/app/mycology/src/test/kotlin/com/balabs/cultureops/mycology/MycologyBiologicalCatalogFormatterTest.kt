package com.balabs.cultureops.mycology

import org.junit.Assert.assertEquals
import org.junit.Test

class MycologyBiologicalCatalogFormatterTest {
    @Test
    fun formatsSpeciesAndTheirStrainsForAnExplicitCatalogVersion() {
        val result = MycologyBiologicalCatalogFormatter.format(
            versionId = "catalog-v1",
            species = listOf(MycologyCatalogSpecies("species-1", "Pleurotus ostreatus")),
            strains = listOf(MycologyCatalogStrain("strain-1", "species-1", "P-01")),
        )

        assertEquals(
            listOf(
                "Version du catalogue : catalog-v1",
                "ESPÈCES · 1",
                "Pleurotus ostreatus · species-1",
                "SOUCHES · 1",
                "P-01 · Pleurotus ostreatus",
            ),
            result,
        )
    }

    @Test
    fun reportsEmptyCatalogCollectionsWithoutInventingEntries() {
        assertEquals(
            listOf(
                "Version du catalogue : catalog-empty",
                "ESPÈCES · 0",
                "Aucune espèce dans cette version.",
                "SOUCHES · 0",
                "Aucune souche dans cette version.",
            ),
            MycologyBiologicalCatalogFormatter.format(
                versionId = "catalog-empty",
                species = emptyList(),
                strains = emptyList(),
            ),
        )
    }

    @Test
    fun keepsStrainsVisibleWhenTheirSpeciesIsNotInTheReadModel() {
        val result = MycologyBiologicalCatalogFormatter.format(
            versionId = "catalog-v2",
            species = emptyList(),
            strains = listOf(MycologyCatalogStrain("strain-x", "species-x", "X-01")),
        )

        assertEquals("X-01 · Espèce non résolue (species-x)", result.last())
    }
}
