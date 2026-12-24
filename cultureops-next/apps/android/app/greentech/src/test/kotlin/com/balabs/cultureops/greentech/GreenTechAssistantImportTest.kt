package com.balabs.cultureops.greentech

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class GreenTechAssistantImportTest {
    private val validJson = """{
      "schema":"cultureops.greentech.assistant-import",
      "version":1,
      "sites":[{
        "code":"FERME-01","name":"Ferme familiale","location_type":"farm",
        "latitude":36.75,"longitude":5.08,
        "crop":"olivier","area_ha":2.5,"notes":"Goutte à goutte"
      }]
    }"""

    @Test fun parsesSiteAndPreservesKnownContext() {
        val site = GreenTechAssistantImport.parse(validJson).sites.single()
        assertEquals("FERME-01", site.code)
        assertEquals("Ferme familiale", site.name)
        assertEquals(36.75, site.latitude!!, 0.000001)
        assertEquals(5.08, site.longitude!!, 0.000001)
        assertEquals("olivier", site.metadata["crop"])
        assertEquals(2.5, site.metadata["area_ha"])
    }

    @Test fun allowsSitesWithoutCoordinates() {
        val json = """{"schema":"cultureops.greentech.assistant-import","version":1,"sites":[{"code":"S1","name":"Serre","location_type":"greenhouse"}]}"""
        val site = GreenTechAssistantImport.parse(json).sites.single()
        assertNull(site.latitude)
        assertNull(site.longitude)
    }

    @Test fun rejectsInvalidCoordinatesAndUnknownTypes() {
        val badCoordinates = validJson.replace("36.75", "91")
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(badCoordinates) }
        val badType = validJson.replace("\"farm\"", "\"factory\"")
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(badType) }
    }

    @Test fun rejectsOneSidedCoordinatesAndDuplicateCodes() {
        val oneCoordinate = validJson.replace("\"longitude\":5.08,", "")
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(oneCoordinate) }
        val duplicate = validJson.replace(
            "\"sites\":[{",
            "\"sites\":[{\"code\":\"FERME-01\",\"name\":\"Doublon\"},{",
        )
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(duplicate) }
    }

    @Test fun rejectsOversizedJsonInput() {
        assertThrows(IllegalArgumentException::class.java) {
            GreenTechAssistantImport.parse(" ".repeat(128_001))
        }
    }

    @Test fun rejectsSiteIdentifiersThatExceedTheDatabaseFormLimits() {
        val longCode = validJson.replace("FERME-01", "C".repeat(81))
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(longCode) }
        val longName = validJson.replace("Ferme familiale", "N".repeat(161))
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(longName) }
    }



    @Test fun parsesVersionTwoFieldNotesAndSupportsExistingSiteReferences() {
        val json = """{
          "schema":"cultureops.greentech.assistant-import",
          "version":2,
          "sites":[],
          "field_notes":[{
            "site_code":"EXISTING-01","title":"Sol humide",
            "description":"Le sol reste humide le lendemain de l'arrosage.",
            "category":"soil","observed_at":"2026-12-22"
          }]
        }"""
        val result = GreenTechAssistantImport.parse(json)
        assertEquals(0, result.sites.size)
        assertEquals(1, result.fieldNotes.size)
        assertEquals("EXISTING-01", result.fieldNotes.single().siteCode)
        assertEquals("soil", result.fieldNotes.single().category)
        assertEquals("2026-12-22", result.fieldNotes.single().observedAt)
    }

    @Test fun rejectsInvalidFieldNoteCategoryDateAndEmptyPayload() {
        val invalidCategory = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[],"field_notes":[{"site_code":"S1","title":"Note","description":"Observation","category":"diagnosis"}]}"""
        val invalidDate = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[],"field_notes":[{"site_code":"S1","title":"Note","description":"Observation","observed_at":"2026-99-99"}]}"""
        val empty = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[],"field_notes":[]}"""
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(invalidCategory) }
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(invalidDate) }
        assertThrows(IllegalArgumentException::class.java) { GreenTechAssistantImport.parse(empty) }
    }


    @Test fun rejectsRootSchemaAndVersionWithIncorrectJsonTypes() {
        val invalidRoots = listOf(
            validJson.replace("\"schema\":\"cultureops.greentech.assistant-import\"", "\"schema\":42"),
            validJson.replace("\"schema\":\"cultureops.greentech.assistant-import\"", "\"schema\":null"),
            validJson.replace("\"version\":1", "\"version\":\"1\""),
            validJson.replace("\"version\":1", "\"version\":1.5"),
            validJson.replace("\"version\":1", "\"version\":true"),
            validJson.replace("\"version\":1", "\"version\":null"),
        )
        invalidRoots.forEach { json ->
            assertThrows(IllegalArgumentException::class.java) {
                GreenTechAssistantImport.parse(json)
            }
        }
    }

    @Test fun treatsEmptyCoordinateStringsAsMissingLikeWebImport() {
        val json = """{"schema":"cultureops.greentech.assistant-import","version":1,"sites":[{"code":"S1","name":"Serre","latitude":"","longitude":""}]}"""
        val site = GreenTechAssistantImport.parse(json).sites.single()
        assertNull(site.latitude)
        assertNull(site.longitude)
    }

    @Test fun treatsEmptyAreaStringAsMissingLikeWebImport() {
        val json = """{"schema":"cultureops.greentech.assistant-import","version":1,"sites":[{"code":"S1","name":"Serre","area_ha":""}]}"""
        val site = GreenTechAssistantImport.parse(json).sites.single()
        assertEquals(false, site.metadata.containsKey("area_ha"))
    }

    @Test fun rejectsFieldNoteSiteCodeLongerThanWebLimit() {
        val longCode = "S".repeat(81)
        val json = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[],"field_notes":[{"site_code":"$longCode","title":"Note","description":"Observation"}]}"""
        assertThrows(IllegalArgumentException::class.java) {
            GreenTechAssistantImport.parse(json)
        }
    }

    @Test fun acceptsIntegralJsonVersionRepresentedAsDecimalLikeWebImport() {
        val json = """{"schema":"cultureops.greentech.assistant-import","version":2.0,"sites":[{"code":"S1","name":"Serre"}],"field_notes":[]}"""
        assertEquals(1, GreenTechAssistantImport.parse(json).sites.size)
    }

    @Test fun promptIsAvailableInThreeLanguagesAndForbidsInventedData() {
        assert(GreenTechAssistantImport.prompt("fr").contains("N’invente jamais"))
        assert(GreenTechAssistantImport.prompt("en").contains("Never invent data"))
        assert(GreenTechAssistantImport.prompt("ar").contains("لا تختلق"))
    }

    @Test fun rejectsWhitespacePaddedEnumValuesLikeWebImport() {
        val paddedLocationType = validJson.replace("\"farm\"", "\" farm \"")
        assertThrows(IllegalArgumentException::class.java) {
            GreenTechAssistantImport.parse(paddedLocationType)
        }
        val paddedCategory = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[],"field_notes":[{"site_code":"S1","title":"Note","description":"Observation","category":" soil " }]}"""
        assertThrows(IllegalArgumentException::class.java) {
            GreenTechAssistantImport.parse(paddedCategory)
        }
    }


    @Test fun rejectsExtendedYearDatesLikeWebImport() {
        val invalidPlantingDate = validJson.replace(
            "\"notes\":",
            "\"planting_date\":\"+10000-01-01\",\"notes\":",
        )
        assertThrows(IllegalArgumentException::class.java) {
            GreenTechAssistantImport.parse(invalidPlantingDate)
        }
        val invalidObservedAt = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[],"field_notes":[{"site_code":"S1","title":"Note","description":"Observation","observed_at":"+10000-01-01"}]}"""
        assertThrows(IllegalArgumentException::class.java) {
            GreenTechAssistantImport.parse(invalidObservedAt)
        }
    }


    @Test fun validatesFieldNoteReferencesAgainstBatchAndExistingSites() {
        val json = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[{"code":"NEW-01","name":"Nouvelle ferme"}],"field_notes":[{"site_code":"NEW-01","title":"Nouvelle","description":"Observation"},{"site_code":"EXISTING-01","title":"Existante","description":"Observation"}]}"""
        val draft = GreenTechAssistantImport.parse(json)
        assertEquals(
            emptyList<GreenTechAssistantReferenceIssue>(),
            GreenTechAssistantImport.validateReferences(draft, listOf("EXISTING-01" to "Ferme existante")),
        )
    }

    @Test fun rejectsUnknownFieldNoteSiteReferenceBeforeConfirmation() {
        val json = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[],"field_notes":[{"site_code":"MISSING-01","title":"Note","description":"Observation"}]}"""
        val draft = GreenTechAssistantImport.parse(json)
        assertEquals(
            listOf(GreenTechAssistantReferenceIssue("unknown_site_reference", "MISSING-01")),
            GreenTechAssistantImport.validateReferences(draft, emptyList()),
        )
    }

    @Test fun detectsIncomingSiteCodeCollisionWithDifferentExistingSiteName() {
        val json = """{"schema":"cultureops.greentech.assistant-import","version":2,"sites":[{"code":"EXISTING-01","name":"Autre ferme"}],"field_notes":[{"site_code":"EXISTING-01","title":"Note","description":"Observation"}]}"""
        val draft = GreenTechAssistantImport.parse(json)
        assertEquals(
            listOf(GreenTechAssistantReferenceIssue("site_code_collision", "EXISTING-01")),
            GreenTechAssistantImport.validateReferences(draft, listOf("EXISTING-01" to "Ferme existante")),
        )
    }

}
