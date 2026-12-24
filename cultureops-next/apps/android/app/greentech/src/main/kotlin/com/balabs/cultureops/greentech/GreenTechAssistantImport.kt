package com.balabs.cultureops.greentech

import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate

internal data class GreenTechAssistantFieldNoteDraft(
    val siteCode: String,
    val title: String,
    val description: String,
    val category: String,
    val observedAt: String?,
)

internal data class GreenTechAssistantImportDraft(
    val sites: List<GreenTechAssistantSiteDraft>,
    val fieldNotes: List<GreenTechAssistantFieldNoteDraft>,
)

internal data class GreenTechAssistantSiteDraft(
    val code: String,
    val name: String,
    val locationType: String,
    val latitude: Double?,
    val longitude: Double?,
    val metadata: Map<String, Any>,
)

internal data class GreenTechAssistantReferenceIssue(val type: String, val code: String)

internal object GreenTechAssistantImport {
    fun validateReferences(
        draft: GreenTechAssistantImportDraft,
        existingSites: List<Pair<String, String>>,
    ): List<GreenTechAssistantReferenceIssue> {
        val existingByCode = existingSites.associateBy { it.first.lowercase() }
        val incomingByCode = draft.sites.associateBy { it.code.lowercase() }
        val issues = mutableListOf<GreenTechAssistantReferenceIssue>()
        draft.sites.forEach { site ->
            val existing = existingByCode[site.code.lowercase()]
            if (existing != null && !existing.second.equals(site.name, ignoreCase = true)) {
                issues += GreenTechAssistantReferenceIssue("site_code_collision", site.code)
            }
        }
        val collisions = issues.filter { it.type == "site_code_collision" }
            .map { it.code.lowercase() }.toSet()
        draft.fieldNotes.forEach { note ->
            val key = note.siteCode.lowercase()
            if (key !in collisions && key !in incomingByCode && key !in existingByCode) {
                issues += GreenTechAssistantReferenceIssue("unknown_site_reference", note.siteCode)
            }
        }
        return issues
    }

    private const val SCHEMA = "cultureops.greentech.assistant-import"
    private val siteTypes = setOf("farm", "greenhouse", "plot", "monitoring", "other")
    private val isoDatePattern = Regex("""\d{4}-\d{2}-\d{2}""")

    fun parse(raw: String): GreenTechAssistantImportDraft {
        require(raw.isNotBlank()) { "Collez le JSON fourni par votre assistant." }
        require(raw.length <= 128_000) { "Le JSON dépasse la taille maximale autorisée (128 Ko)." }
        val root = runCatching { JSONObject(raw) }
            .getOrElse { throw IllegalArgumentException("Le texte collé n’est pas un JSON valide.") }
        val schema = root.opt("schema") as? String
        val versionNumber = (root.opt("version") as? Number)?.toDouble()
        require(versionNumber != null && versionNumber.isFinite() &&
            versionNumber % 1.0 == 0.0 && versionNumber in 1.0..2.0) {
            "La version du format doit être un entier JSON égal à 1 ou 2."
        }
        val version = versionNumber.toInt()
        require(schema == SCHEMA && version in 1..2) {
            "Format non reconnu. Utilisez le modèle JSON GreenTech."
        }
        val rows = root.optJSONArray("sites") ?: throw IllegalArgumentException("La liste des sites est absente.")
        require(rows.length() <= 25) { "Le JSON ne peut pas contenir plus de 25 sites." }
        val codes = mutableSetOf<String>()
        val sites = (0 until rows.length()).map { index ->
            val site = rows.optJSONObject(index) ?: throw IllegalArgumentException("Le site ${index + 1} est invalide.")
            val code = cleanText(site, "code", required = true)!!
            val name = cleanText(site, "name", required = true)!!
            val typeValue = if (!site.has("location_type") || site.isNull("location_type")) "farm" else site.opt("location_type")
            require(typeValue is String) { "Le type du site $name doit être du texte." }
            val type = typeValue
            require(type in siteTypes) { "Le type du site $name n’est pas reconnu." }
            require(code.length <= 80 && name.length <= 160) {
                "Le code du site doit faire 80 caractères maximum et son nom 160."
            }
            require(codes.add(code.lowercase())) { "Le code $code est répété dans le JSON." }
            val hasLatitude = site.has("latitude") && !site.isNull("latitude") && site.opt("latitude") != ""
            val hasLongitude = site.has("longitude") && !site.isNull("longitude") && site.opt("longitude") != ""
            require(hasLatitude == hasLongitude) { "Le site $name doit avoir les deux coordonnées ou aucune." }
            if (hasLatitude) require(site.opt("latitude") is Number && site.opt("longitude") is Number) {
                "Les coordonnées du site $name doivent être des nombres JSON."
            }
            val latitude = if (hasLatitude) site.optDouble("latitude", Double.NaN) else null
            val longitude = if (hasLongitude) site.optDouble("longitude", Double.NaN) else null
            if (latitude != null && longitude != null) {
                require(latitude.isFinite() && latitude in -90.0..90.0 &&
                    longitude.isFinite() && longitude in -180.0..180.0) {
                    "Les coordonnées du site $name sont hors limites."
                }
            }
            val metadata = linkedMapOf<String, Any>()
            listOf("crop", "soil_type", "irrigation", "planting_date", "notes").forEach { key ->
                cleanText(site, key)?.let { metadata[key] = it }
            }
            if (metadata["planting_date"] is String) {
                val date = metadata["planting_date"] as String
                require(isValidDate(date)) {
                    "La date de plantation du site $name doit utiliser AAAA-MM-JJ."
                }
            }
            if (site.has("area_ha") && !site.isNull("area_ha") && site.opt("area_ha") != "") {
                require(site.opt("area_ha") is Number) { "La surface du site $name doit être un nombre JSON." }
                val area = site.optDouble("area_ha", Double.NaN)
                require(area.isFinite() && area > 0 && area <= 1_000_000) {
                    "La surface du site $name doit être un nombre positif en hectares."
                }
                metadata["area_ha"] = area
            }
            GreenTechAssistantSiteDraft(code, name, type, latitude, longitude, metadata)
        }
        val noteRows = if (version == 2) root.optJSONArray("field_notes")
            ?: throw IllegalArgumentException("La liste des notes de terrain est absente.")
            else JSONArray()
        require(noteRows.length() <= 100) { "Le JSON ne peut pas contenir plus de 100 notes de terrain." }
        require(sites.isNotEmpty() || noteRows.length() > 0) {
            "Le JSON doit contenir au moins un site ou une note de terrain."
        }
        val fieldNotes = (0 until noteRows.length()).map { index ->
            val note = noteRows.optJSONObject(index)
                ?: throw IllegalArgumentException("La note de terrain ${index + 1} est invalide.")
            val siteCode = cleanText(note, "site_code", required = true, maxLength = 80)!!
            val title = cleanText(note, "title", required = true, maxLength = 120)!!
            val description = cleanText(note, "description", required = true, maxLength = 4000)!!
            val categoryValue = if (!note.has("category") || note.isNull("category")) "general" else note.opt("category")
            require(categoryValue is String) { "La catégorie de la note doit être du texte." }
            val category = categoryValue
            require(category in setOf("general", "crop", "soil", "water", "weather", "equipment", "other")) {
                "La catégorie de la note de terrain n’est pas reconnue."
            }
            val observedAt = cleanText(note, "observed_at", maxLength = 10)
            if (observedAt != null) require(isValidDate(observedAt)) {
                "La date de la note doit utiliser AAAA-MM-JJ."
            }
            GreenTechAssistantFieldNoteDraft(siteCode, title, description, category, observedAt)
        }
        return GreenTechAssistantImportDraft(sites, fieldNotes)
    }

    private fun isValidDate(value: String): Boolean =
        isoDatePattern.matches(value) && runCatching { LocalDate.parse(value) }.isSuccess

    private fun cleanText(site: JSONObject, key: String, required: Boolean = false, maxLength: Int = 500): String? {
        if (!site.has(key) || site.isNull(key)) {
            require(!required) { "Le champ $key est obligatoire." }
            return null
        }
        val value = site.opt(key)
        require(value is String) { "Le champ $key doit être du texte." }
        val clean = value.trim()
        require(clean.length <= maxLength && clean.none { it.isISOControl() }) { "Le champ $key est invalide." }
        if (required) require(clean.isNotBlank()) { "Le champ $key est obligatoire." }
        return clean.takeIf { it.isNotBlank() }
    }

    fun prompt(language: String): String = when (language.lowercase()) {
        "en" -> EN_PROMPT
        "ar" -> AR_PROMPT
        else -> FR_PROMPT
    }

    private const val FR_PROMPT = """Tu aides une personne à décrire ses exploitations pour CultureOps GreenTech. Discute en langage naturel et pose des questions simples si nécessaire. Quand les informations sont suffisantes, réponds avec un seul JSON valide, sans Markdown ni explication.
Format : {"schema":"cultureops.greentech.assistant-import","version":2,"sites":[{"code":"code court proposé","name":"nom","location_type":"farm|greenhouse|plot|monitoring|other","latitude":null,"longitude":null,"crop":"culture connue","area_ha":null,"soil_type":"sol connu","irrigation":"irrigation connue","planting_date":"AAAA-MM-JJ","notes":"autres informations"}],"field_notes":[{"site_code":"code exact du site","title":"titre","description":"fait observé décrit par la personne","category":"general|crop|soil|water|weather|equipment|other","observed_at":null}]}
N’invente jamais de donnée. Omet les informations inconnues ou mets null. N’infère jamais les coordonnées depuis un nom de lieu : latitude et longitude restent nulles si elles ne sont pas données explicitement. Les deux coordonnées doivent être présentes ensemble ou toutes deux nulles. Surface en hectares. Le code proposé n’est pas un identifiant officiel. Une entrée par site. N’invente aucune note de terrain. Ajoute uniquement les faits réellement rapportés par l’utilisateur, sans diagnostic phytosanitaire. Les notes peuvent viser un site déjà enregistré : utilise son code exact."""
    private const val EN_PROMPT = """Help a person describe their farms for CultureOps GreenTech. Talk naturally and ask simple questions when needed. When enough information is available, return exactly one valid JSON object without Markdown or explanation.
Format: {"schema":"cultureops.greentech.assistant-import","version":2,"sites":[{"code":"suggested short code","name":"site name","location_type":"farm|greenhouse|plot|monitoring|other","latitude":null,"longitude":null,"crop":"known crop","area_ha":null,"soil_type":"known soil","irrigation":"known irrigation","planting_date":"YYYY-MM-DD","notes":"other details"}],"field_notes":[{"site_code":"exact site code","title":"title","description":"what the user actually observed","category":"general|crop|soil|water|weather|equipment|other","observed_at":null}]}
Never invent data. Omit unknown information or use null. Never infer coordinates from a place name: keep latitude and longitude null unless explicitly provided. Both coordinates must be present together or both null. Area is in hectares. Suggested codes are not official identifiers. One entry per site. Never invent field notes. Include only facts actually reported by the user, without phytosanitary diagnosis. Notes may refer to an already registered site: use its exact code."""
    private const val AR_PROMPT = """ساعد المستخدم على وصف مزارعه في CultureOps GreenTech. تحدث معه بشكل طبيعي واطرح أسئلة بسيطة عند الحاجة. عندما تصبح المعلومات كافية، أعد كائن JSON صالحاً واحداً فقط دون Markdown أو شرح.
الصيغة: {"schema":"cultureops.greentech.assistant-import","version":2,"sites":[{"code":"رمز قصير مقترح","name":"اسم الموقع","location_type":"farm|greenhouse|plot|monitoring|other","latitude":null,"longitude":null,"crop":"المحصول المعروف","area_ha":null,"soil_type":"التربة المعروفة","irrigation":"طريقة الري المعروفة","planting_date":"YYYY-MM-DD","notes":"معلومات أخرى"}],"field_notes":[{"site_code":"رمز الموقع الدقيق","title":"العنوان","description":"ما ذكر المستخدم أنه شاهده فعلاً","category":"general|crop|soil|water|weather|equipment|other","observed_at":null}]}
لا تختلق أي بيانات. احذف المعلومات غير المعروفة أو استخدم null. لا تستنتج الإحداثيات من اسم المكان؛ اترك خط العرض والطول null ما لم يقدمهما المستخدم صراحة. يجب تقديم الإحداثيين معاً أو تركهما null معاً. المساحة بالهكتار. الرموز المقترحة ليست معرفات رسمية. مدخل واحد لكل موقع. لا تختلق ملاحظات ميدانية. أضف فقط الوقائع التي ذكر المستخدم أنه شاهدها فعلاً، دون تشخيص للصحة النباتية. يمكن ربط الملاحظات بموقع مسجل مسبقاً باستخدام رمزه الدقيق."""
}
