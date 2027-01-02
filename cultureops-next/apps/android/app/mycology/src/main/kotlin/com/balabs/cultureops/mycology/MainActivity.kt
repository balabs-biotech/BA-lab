package com.balabs.cultureops.mycology

import android.graphics.Color
import android.os.Bundle
import android.text.InputType
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import com.balabs.cultureops.shared.PasswordSignInResult
import com.balabs.cultureops.shared.ProductShellActivity
import com.balabs.cultureops.shared.ProductSection
import com.balabs.cultureops.shared.SessionOperationResult
import com.balabs.cultureops.shared.SessionState
import com.balabs.cultureops.shared.SupabasePasswordAuthClient
import java.util.UUID
import java.util.concurrent.Executor
import org.json.JSONObject
import java.util.concurrent.Executors

class MainActivity : ProductShellActivity() {
    override val productName = "CultureOps Mycology"
    override val domainName = "Mycology"
    override val productCode = 1
    override val localDatabaseFileName = "cultureops-mycology.sqlite"
    override val accentColor = Color.parseColor("#C18458")
    override val productDescription = "Gérer les souches, les cultures, les substrats et les récoltes."
    override val sections = listOf(
        ProductSection("Souches", "Catalogue des souches et références biologiques."),
        ProductSection("Cultures", "Suivi des cultures et de leur cycle de vie."),
        ProductSection("Substrats", "Suivi des substrats et des matières utilisées."),
        ProductSection("Récoltes", "Enregistrement des récoltes et rendements."),
        ProductSection("Synchronisation", "État durable des opérations locales et des conflits."),
    )

    private val worker = Executors.newSingleThreadExecutor()
    private val callbackExecutor = Executor { command -> runOnUiThread(command) }
    private var syncComponents: AndroidMycologySyncComponents? = null
    private var statusView: TextView? = null
    private var emailInput: EditText? = null
    private var passwordInput: EditText? = null
    private var cycleIdInput: EditText? = null
    private var cultureIdInput: EditText? = null
    private var materialReferenceInput: EditText? = null
    private var fruitingCycleIdInput: EditText? = null
    private var harvestCycleIdInput: EditText? = null
    private var harvestFlushInput: EditText? = null
    private var harvestWeightInput: EditText? = null
    private var contaminationCycleIdInput: EditText? = null
    private var contaminationObservationInput: EditText? = null
    private var closeCycleIdInput: EditText? = null
    private var abortCycleIdInput: EditText? = null
    private var abortReasonInput: EditText? = null
    private var catalogVersionInput: EditText? = null
    private var catalogVersionsView: LinearLayout? = null
    private var cycleListView: LinearLayout? = null
    private var cycleDetailView: LinearLayout? = null
    private val cycleSelection = MycologyCycleSelection()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val configured = BuildConfig.SUPABASE_URL.isNotBlank() &&
            BuildConfig.SUPABASE_PUBLISHABLE_KEY.isNotBlank()
        if (configured) {
            MycologyPeriodicSyncScheduler.ensureScheduled(
                applicationContext,
                BuildConfig.SUPABASE_URL,
                BuildConfig.SUPABASE_PUBLISHABLE_KEY,
            )
            syncComponents = AndroidMycologySyncFactory.create(
                applicationContext,
                BuildConfig.SUPABASE_URL,
                BuildConfig.SUPABASE_PUBLISHABLE_KEY,
                worker,
                callbackExecutor,
            )
            syncComponents?.sessions?.restore { result ->
                when (result) {
                    is SessionOperationResult.Success -> showSessionState(result.state)
                    is SessionOperationResult.Failure -> showStatus("Connexion indisponible : ${result.cause.message ?: "erreur"}")
                }
            }
        }
        returnHome()
    }

    override fun renderProductHome(container: LinearLayout): Boolean {
        container.addView(label("BA LABS  /  MYCOLOGY", 12, Color.rgb(188, 163, 107)))
        container.addView(label("CultureOps Mycology", 30, Color.rgb(238, 233, 223)))
        container.addView(label("Souches · Cultures · Substrats · Récoltes", 14, Color.rgb(192, 193, 189)))
        container.addView(label("SESSION & SYNCHRONISATION", 12, accentColor).apply {
            setPadding(0, dp(28), 0, dp(8))
        })

        statusView = label(
            if (BuildConfig.SUPABASE_URL.isBlank() || BuildConfig.SUPABASE_PUBLISHABLE_KEY.isBlank())
                "Configuration Supabase absente. Définir SUPABASE_URL et SUPABASE_PUBLISHABLE_KEY au build."
            else "Vérification de la session…",
            14,
            Color.rgb(192, 193, 189),
        )
        container.addView(statusView)

        emailInput = EditText(this).apply {
            hint = "Adresse e-mail"
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
            setSingleLine(true)
            setTextColor(Color.rgb(238, 233, 223))
            setHintTextColor(Color.rgb(140, 145, 148))
        }
        passwordInput = EditText(this).apply {
            hint = "Mot de passe"
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            setSingleLine(true)
            setTextColor(Color.rgb(238, 233, 223))
            setHintTextColor(Color.rgb(140, 145, 148))
        }
        container.addView(emailInput, fieldParams())
        container.addView(passwordInput, fieldParams())

        container.addView(actionButton("Se connecter") { signIn() })
        container.addView(actionButton("Réessayer la restauration de session") {
            val sessions = syncComponents?.sessions
            if (sessions == null) {
                showStatus("Configuration Supabase absente.")
            } else {
                showStatus("Vérification de la session…")
                sessions.restore { result ->
                    when (result) {
                        is SessionOperationResult.Success -> showSessionState(result.state)
                        is SessionOperationResult.Failure ->
                            showStatus("Restauration impossible : ${result.cause.message ?: "erreur"}")
                    }
                }
            }
        })
        container.addView(label("NOUVEAU CYCLE DE CULTURE", 12, accentColor).apply {
            setPadding(0, dp(28), 0, dp(8))
        })
        cycleIdInput = operationField("Identifiant du cycle")
        cultureIdInput = operationField("Identifiant de la culture / souche")
        materialReferenceInput = operationField("Référence du substrat")
        container.addView(cycleIdInput, fieldParams())
        container.addView(cultureIdInput, fieldParams())
        container.addView(materialReferenceInput, fieldParams())
        container.addView(actionButton("Créer le cycle hors ligne") { createCultivationCycle() })
        container.addView(actionButton("Actualiser les cycles locaux") { loadCultivationCycles() })
        fruitingCycleIdInput = operationField("Identifiant du cycle à passer en fructification")
        container.addView(fruitingCycleIdInput, fieldParams())
        container.addView(actionButton("Démarrer la fructification hors ligne") {
            beginCultivationFruiting()
        })
        container.addView(label("ENREGISTRER UNE RÉCOLTE", 12, accentColor).apply {
            setPadding(0, dp(24), 0, dp(8))
        })
        harvestCycleIdInput = operationField("Identifiant du cycle en fructification")
        harvestFlushInput = operationField("Numéro du flush (1, 2, 3…)")
        harvestWeightInput = operationField("Poids frais récolté en grammes")
        harvestFlushInput?.inputType = InputType.TYPE_CLASS_NUMBER
        harvestWeightInput?.inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL
        container.addView(harvestCycleIdInput, fieldParams())
        container.addView(harvestFlushInput, fieldParams())
        container.addView(harvestWeightInput, fieldParams())
        container.addView(actionButton("Enregistrer la récolte hors ligne") {
            recordCultivationHarvest()
        })
        container.addView(label("SIGNALER UNE CONTAMINATION", 12, accentColor).apply {
            setPadding(0, dp(24), 0, dp(8))
        })
        contaminationCycleIdInput = operationField("Identifiant du cycle concerné")
        contaminationObservationInput = operationField("Observation : aspect, couleur, odeur…")
        contaminationObservationInput?.apply {
            setSingleLine(false)
            minLines = 2
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
        }
        container.addView(contaminationCycleIdInput, fieldParams())
        container.addView(contaminationObservationInput, fieldParams())
        container.addView(actionButton("Signaler et mettre en quarantaine hors ligne") {
            reportCultivationContamination()
        })
        container.addView(label("CLÔTURER UN CYCLE", 12, accentColor).apply {
            setPadding(0, dp(24), 0, dp(8))
        })
        closeCycleIdInput = operationField("Identifiant du cycle à clôturer")
        container.addView(closeCycleIdInput, fieldParams())
        container.addView(actionButton("Clôturer le cycle hors ligne") {
            closeCultivationCycle()
        })
        container.addView(label("ABANDONNER UN CYCLE", 12, accentColor).apply {
            setPadding(0, dp(24), 0, dp(8))
        })
        abortCycleIdInput = operationField("Identifiant du cycle à abandonner")
        abortReasonInput = operationField("Motif obligatoire de l’abandon")
        container.addView(abortCycleIdInput, fieldParams())
        container.addView(abortReasonInput, fieldParams())
        container.addView(actionButton("Abandonner le cycle hors ligne") {
            abortCultivationCycle()
        })
        cycleListView = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        cycleListView?.addView(label("Sélectionne un cycle pour préparer les opérations.", 13, Color.rgb(192, 193, 189)))
        container.addView(cycleListView)
        cycleDetailView = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        container.addView(cycleDetailView)

        container.addView(actionButton("Synchroniser les opérations en attente") {
            val sync = syncComponents?.sync
            if (sync == null) {
                showStatus("Synchronisation indisponible : configuration Supabase absente.")
            } else {
                showStatus("Synchronisation en cours…")
                sync.runOnce { result ->
                    showStatus(
                        when (result) {
                            is MycologySyncResult.Completed -> "Synchronisation : ${result.outcome}"
                            is MycologySyncResult.Rejected -> "Synchronisation refusée : ${result.code}"
                            MycologySyncResult.SessionUnavailable -> "Connecte-toi pour synchroniser."
                            MycologySyncResult.ReauthenticationRequired -> "Session expirée. Reconnecte-toi."
                            MycologySyncResult.Offline -> "Réseau indisponible. Les opérations restent locales."
                            is MycologySyncResult.Failure -> "Erreur de synchronisation : ${result.cause.message ?: "erreur"}"
                        },
                    )
                }
            }
        })
        container.addView(actionButton("Se déconnecter") {
            syncComponents?.sessions?.logout { result ->
                when (result) {
                    is SessionOperationResult.Success -> showSessionState(result.state)
                    is SessionOperationResult.Failure -> showStatus("Déconnexion impossible.")
                }
            } ?: showStatus("Aucune session active.")
        })
        container.addView(label("ESPACES MÉTIER", 12, accentColor).apply {
            setPadding(0, dp(28), 0, dp(8))
        })
        sections.forEachIndexed { index, section ->
            container.addView(actionButton(section.title) { openSection(index) })
        }
        return true
    }

    override fun renderProductSection(container: LinearLayout, section: ProductSection): Boolean {
        when (section.title) {
            "Souches" -> {
                container.addView(label("CATALOGUE BIOLOGIQUE · VERSIONNÉ", 12, accentColor))
                container.addView(label("Consulte une version locale précise du catalogue. Cette vue ne crée ni ne modifie les données biologiques.", 14, Color.rgb(192, 193, 189)))
                catalogVersionInput = operationField("Identifiant exact de la version du catalogue")
                container.addView(catalogVersionInput, fieldParams())
                container.addView(actionButton("Consulter cette version") {
                    loadBiologicalCatalogVersion(container)
                })
                container.addView(actionButton("Actualiser les versions disponibles") {
                    loadBiologicalCatalogVersions()
                })
                catalogVersionsView = LinearLayout(this).apply {
                    orientation = LinearLayout.VERTICAL
                }
                container.addView(catalogVersionsView)
                loadBiologicalCatalogVersions()
                return true
            }
            "Cultures" -> {
                container.addView(label("REGISTRE DES CULTURES", 12, accentColor))
                container.addView(label("Sélectionne un cycle pour consulter son historique et son contexte biologique.", 14, Color.rgb(192, 193, 189)))
                cycleListView = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
                container.addView(cycleListView)
                cycleDetailView = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
                container.addView(cycleDetailView)
                loadCultivationCycles()
                return true
            }
            "Récoltes" -> {
                container.addView(label("HISTORIQUE DES RÉCOLTES", 12, accentColor))
                container.addView(label("Tous les flushs enregistrés, rattachés à leur cycle et classés par date.", 14, Color.rgb(192, 193, 189)))
                loadHarvestHistory(container)
                return true
            }
            "Synchronisation" -> {
                container.addView(label("BOÎTE DE SYNCHRONISATION", 12, accentColor))
                container.addView(label("Lecture locale des états persistés. Les contenus métier et jetons internes ne sont jamais affichés.", 14, Color.rgb(192, 193, 189)))
                container.addView(actionButton("Actualiser la boîte de synchronisation") {
                    loadSyncInbox(container)
                })
                loadSyncInbox(container)
                return true
            }
            else -> return false
        }
    }

    private fun loadBiologicalCatalogVersions() {
        val target = catalogVersionsView ?: return
        target.removeAllViews()
        target.addView(label("Lecture des versions locales…", 13, Color.rgb(192, 193, 189)))
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            target.removeAllViews()
            target.addView(label("Stockage local indisponible : configuration de l’application absente.", 13, Color.rgb(192, 193, 189)))
            return
        }
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                runOnUiThread {
                    target.removeAllViews()
                    target.addView(label("Aucune identité locale validée. Reconnecte-toi pour consulter les versions.", 13, Color.rgb(192, 193, 189)))
                }
                return@localOperationIdentity
            }
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeListBiologicalCatalogVersions(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        UUID.randomUUID().toString(),
                    )
                } catch (_: Exception) {
                    null
                }
                val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                val versions = payload?.optJSONArray("versions")
                runOnUiThread {
                    target.removeAllViews()
                    when {
                        payload?.optBoolean("ok") != true ->
                            target.addView(label("Impossible de lire les versions du catalogue local.", 13, Color.rgb(192, 193, 189)))
                        versions == null ->
                            target.addView(label("Réponse de découverte invalide.", 13, Color.rgb(192, 193, 189)))
                        versions.length() == 0 ->
                            target.addView(label("Aucune version de catalogue enregistrée dans cette partition.", 13, Color.rgb(192, 193, 189)))
                        else -> {
                            target.addView(label("VERSIONS DISPONIBLES · ${versions.length()}", 12, accentColor))
                            for (index in 0 until versions.length()) {
                                val versionId = versions.optString(index).trim()
                                if (versionId.isNotBlank()) {
                                    target.addView(actionButton(versionId) {
                                        catalogVersionInput?.setText(versionId)
                                        loadBiologicalCatalogVersion(target.parent as? LinearLayout ?: target)
                                    }, fieldParams())
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    private fun loadBiologicalCatalogVersion(target: LinearLayout) {
        val versionId = catalogVersionInput?.text?.toString()?.trim().orEmpty()
        if (versionId.isBlank()) {
            showStatus("Renseigne l’identifiant exact de la version du catalogue.")
            return
        }
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            target.removeAllViews()
            target.addView(label("Stockage local indisponible : configuration de l’application absente.", 13, Color.rgb(192, 193, 189)))
            return
        }
        target.addView(label("Lecture de la version $versionId…", 13, Color.rgb(192, 193, 189)))
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                runOnUiThread {
                    target.addView(label("Aucune identité locale validée. Reconnecte-toi pour consulter le catalogue.", 13, Color.rgb(192, 193, 189)))
                }
                return@localOperationIdentity
            }
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeLoadBiologicalCatalog(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        UUID.randomUUID().toString(),
                        versionId,
                    )
                } catch (_: Exception) {
                    null
                }
                val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                val speciesRows = payload?.optJSONArray("species")
                val strainRows = payload?.optJSONArray("strains")
                val species = mutableListOf<MycologyCatalogSpecies>()
                val strains = mutableListOf<MycologyCatalogStrain>()
                if (payload?.optBoolean("ok") == true && payload.optBoolean("found") &&
                    speciesRows != null && strainRows != null
                ) {
                    for (index in 0 until speciesRows.length()) {
                        val item = speciesRows.optJSONObject(index) ?: continue
                        species.add(MycologyCatalogSpecies(
                            id = item.optString("id"),
                            scientificName = item.optString("scientific_name"),
                        ))
                    }
                    for (index in 0 until strainRows.length()) {
                        val item = strainRows.optJSONObject(index) ?: continue
                        strains.add(MycologyCatalogStrain(
                            id = item.optString("id"),
                            speciesId = item.optString("species_id"),
                            designation = item.optString("designation"),
                        ))
                    }
                }
                runOnUiThread {
                    target.removeAllViews()
                    target.addView(label("CATALOGUE BIOLOGIQUE · $versionId", 12, accentColor))
                    when {
                        payload?.optBoolean("ok") != true ->
                            target.addView(label("Lecture impossible : identité, requête ou stockage local invalide.", 13, Color.rgb(192, 193, 189)))
                        !payload.optBoolean("found") ->
                            target.addView(label("Cette version n’existe pas dans la partition locale de cette organisation.", 13, Color.rgb(192, 193, 189)))
                        speciesRows == null || strainRows == null ->
                            target.addView(label("Réponse du catalogue invalide ou incomplète.", 13, Color.rgb(192, 193, 189)))
                        else -> MycologyBiologicalCatalogFormatter.format(versionId, species, strains).forEach { line ->
                            target.addView(label(line, 14, Color.rgb(192, 193, 189)))
                        }
                    }
                    target.addView(actionButton("Changer de version") {
                        target.removeAllViews()
                        target.addView(label("CATALOGUE BIOLOGIQUE · VERSIONNÉ", 12, accentColor))
                        target.addView(catalogVersionInput, fieldParams())
                        target.addView(actionButton("Consulter cette version") {
                            loadBiologicalCatalogVersion(target)
                        })
                    })
                }
            }
        }
    }

    private fun loadSyncInbox(target: LinearLayout) {
        clearSyncInboxRows(target)
        target.addView(label("Lecture de la file durable…", 13, Color.rgb(192, 193, 189)))
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            clearSyncInboxRows(target)
            target.addView(label("Stockage local indisponible : configuration Supabase absente.", 13, Color.rgb(192, 193, 189)))
            return
        }
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                runOnUiThread {
                    clearSyncInboxRows(target)
                    target.addView(label("Aucune identité locale validée. Reconnecte-toi pour consulter cette file.", 13, Color.rgb(192, 193, 189)))
                }
                return@localOperationIdentity
            }
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeListSyncInbox(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        UUID.randomUUID().toString(),
                        100,
                    )
                } catch (_: Exception) {
                    null
                }
                val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                val jsonEntries = payload?.optJSONArray("entries")
                val entries = mutableListOf<MycologySyncInboxEntry>()
                if (payload?.optBoolean("ok") == true && jsonEntries != null) {
                    for (index in 0 until jsonEntries.length()) {
                        val item = jsonEntries.optJSONObject(index) ?: continue
                        entries.add(
                            MycologySyncInboxEntry(
                                operationId = item.optString("operation_id"),
                                phase = item.optString("phase"),
                                detail = item.optString("detail").takeUnless { it.isBlank() || it == "null" },
                                attemptCount = item.optInt("attempt_count"),
                                lastAttemptAtEpochSeconds = item.nullableLong("last_attempt_at"),
                                deliveryLeaseExpiresAtEpochSeconds = item.nullableLong("delivery_lease_expires_at"),
                                retryNotBeforeEpochSeconds = item.nullableLong("retry_not_before"),
                            ),
                        )
                    }
                }
                runOnUiThread {
                    clearSyncInboxRows(target)
                    if (payload?.optBoolean("ok") != true || jsonEntries == null) {
                        target.addView(label("Impossible de lire la boîte de synchronisation locale.", 13, Color.rgb(192, 193, 189)))
                        return@runOnUiThread
                    }
                    target.addView(label("OPÉRATIONS · ${entries.size}", 12, accentColor))
                    MycologySyncInboxFormatter.format(entries).forEach { line ->
                        target.addView(label(line, 14, Color.rgb(192, 193, 189)))
                    }
                }
            }
        }
    }

    private fun clearSyncInboxRows(target: LinearLayout) {
        if (target.childCount > 3) {
            target.removeViews(3, target.childCount - 3)
        }
    }

    private fun JSONObject.nullableLong(key: String): Long? =
        if (isNull(key) || !has(key)) null else optLong(key)

    private fun loadHarvestHistory(target: LinearLayout) {
        target.addView(label("Lecture du registre local…", 13, Color.rgb(192, 193, 189)))
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            target.removeAllViews()
            target.addView(label("Stockage local indisponible : configuration Supabase absente.", 13, Color.rgb(192, 193, 189)))
            return
        }
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                runOnUiThread {
                    target.removeAllViews()
                    target.addView(label("Aucune identité locale validée. Reconnecte-toi pour ouvrir cet espace.", 13, Color.rgb(192, 193, 189)))
                }
                return@localOperationIdentity
            }
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeListCultivationCycles(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        UUID.randomUUID().toString(),
                    )
                } catch (_: Exception) {
                    null
                }
                val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                val cycles = payload?.optJSONArray("cycles")
                val records = mutableListOf<MycologyHarvestRecord>()
                if (payload?.optBoolean("ok") == true && cycles != null) {
                    for (cycleIndex in 0 until cycles.length()) {
                        val cycle = cycles.optJSONObject(cycleIndex) ?: continue
                        val cycleId = cycle.optString("id").trim()
                        if (cycleId.isBlank()) continue
                        val events = cycle.optJSONArray("events") ?: continue
                        for (eventIndex in 0 until events.length()) {
                            val event = events.optJSONObject(eventIndex) ?: continue
                            val kind = event.optJSONObject("kind") ?: continue
                            if (kind.optString("type") != "harvest") continue
                            records.add(
                                MycologyHarvestRecord(
                                    cycleId = cycleId,
                                    flushNumber = kind.optInt("flush"),
                                    freshWeightGrams = kind.optDouble("weight_g"),
                                    occurredAtEpochSeconds = event.optLong("occurred_at"),
                                ),
                            )
                        }
                    }
                }
                runOnUiThread {
                    target.removeAllViews()
                    if (payload?.optBoolean("ok") != true || cycles == null) {
                        target.addView(label("Impossible de lire le registre local des cultures.", 13, Color.rgb(192, 193, 189)))
                        return@runOnUiThread
                    }
                    val totalWeight = records.sumOf { it.freshWeightGrams }
                    target.addView(label("FLUSHS ENREGISTRÉS · ${records.size}", 12, accentColor))
                    if (records.isNotEmpty()) {
                        target.addView(label("Poids frais cumulé · ${"%.1f".format(java.util.Locale.ROOT, totalWeight)} g", 16, Color.rgb(238, 233, 223)))
                    }
                    MycologyHarvestFormatter.format(records).forEach { line ->
                        target.addView(label(line, 14, Color.rgb(192, 193, 189)))
                    }
                }
            }
        }
    }

    private fun operationField(fieldHint: String) = EditText(this).apply {
        hint = fieldHint
        inputType = InputType.TYPE_CLASS_TEXT
        setSingleLine(true)
        setTextColor(Color.rgb(238, 233, 223))
        setHintTextColor(Color.rgb(140, 145, 148))
    }

    private fun createCultivationCycle() {
        val cycleId = cycleIdInput?.text?.toString()?.trim().orEmpty()
        val cultureId = cultureIdInput?.text?.toString()?.trim().orEmpty()
        val materialReference = materialReferenceInput?.text?.toString()?.trim().orEmpty()
        if (cycleId.isBlank() || cultureId.isBlank() || materialReference.isBlank()) {
            showStatus("Renseigne l’identifiant du cycle, la culture et le substrat.")
            return
        }
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            showStatus("Stockage local indisponible : configuration de l’application absente.")
            return
        }
        showStatus("Vérification de l’identité locale…")
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                showStatus("Création refusée : aucune identité locale précédemment validée.")
                return@localOperationIdentity
            }
            val requestId = UUID.randomUUID().toString()
            val eventId = UUID.randomUUID().toString()
            val occurredAt = System.currentTimeMillis() / 1000L
            showStatus("Création locale du cycle…")
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeCreateCultivationCycle(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        requestId,
                        cycleId,
                        cultureId,
                        materialReference,
                        eventId,
                        occurredAt,
                    )
                } catch (_: Exception) {
                    null
                }
                runOnUiThread {
                    val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                    if (payload?.optBoolean("ok") == true) {
                        showStatus("Cycle créé localement. L’événement est en attente de synchronisation.")
                        cycleIdInput?.text?.clear()
                        cultureIdInput?.text?.clear()
                        materialReferenceInput?.text?.clear()
                        loadCultivationCycles()
                    } else {
                        val error = payload?.optString("error").orEmpty()
                        showStatus(
                            when (error) {
                                "local_identity_unavailable" -> "Création refusée : identité locale indisponible."
                                "invalid_local_identity" -> "Identité locale invalide. Reconnecte-toi."
                                "invalid_request_id" -> "Impossible de préparer la commande locale."
                                "local_storage_unavailable" -> "Base locale indisponible."
                                else -> "Échec de création du cycle. Vérifie les identifiants et réessaie."
                            },
                        )
                    }
                }
            }
        }
    }

    private fun beginCultivationFruiting() {
        val cycleId = fruitingCycleIdInput?.text?.toString()?.trim().orEmpty()
        if (cycleId.isBlank()) {
            showStatus("Renseigne l’identifiant du cycle à passer en fructification.")
            return
        }
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            showStatus("Stockage local indisponible : configuration de l’application absente.")
            return
        }
        showStatus("Vérification de l’identité locale…")
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                showStatus("Opération refusée : aucune identité locale précédemment validée.")
                return@localOperationIdentity
            }
            val requestId = UUID.randomUUID().toString()
            val eventId = UUID.randomUUID().toString()
            val occurredAt = System.currentTimeMillis() / 1000L
            showStatus("Enregistrement local du passage en fructification…")
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeBeginCultivationFruiting(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        requestId,
                        cycleId,
                        eventId,
                        occurredAt,
                    )
                } catch (_: Exception) {
                    null
                }
                runOnUiThread {
                    val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                    if (payload?.optBoolean("ok") == true) {
                        showStatus("Fructification enregistrée localement. Événement en attente de synchronisation.")
                        fruitingCycleIdInput?.text?.clear()
                        loadCultivationCycles()
                    } else {
                        val error = payload?.optString("error").orEmpty()
                        showStatus(
                            when (error) {
                                "local_identity_unavailable" -> "Opération refusée : identité locale indisponible."
                                "invalid_local_identity" -> "Identité locale invalide. Reconnecte-toi."
                                "invalid_request_id" -> "Impossible de préparer la commande locale."
                                "local_storage_unavailable" -> "Transition impossible : vérifie le cycle et son état actuel."
                                else -> "Échec du passage en fructification. Vérifie l’identifiant et réessaie."
                            },
                        )
                    }
                }
            }
        }
    }

    private fun recordCultivationHarvest() {
        val cycleId = harvestCycleIdInput?.text?.toString()?.trim().orEmpty()
        val flushNumber = harvestFlushInput?.text?.toString()?.toIntOrNull()
        val freshWeightG = harvestWeightInput?.text?.toString()?.replace(',', '.')?.toDoubleOrNull()
        if (cycleId.isBlank() || flushNumber == null || flushNumber <= 0 ||
            freshWeightG == null || !freshWeightG.isFinite() || freshWeightG <= 0.0
        ) {
            showStatus("Renseigne le cycle, un numéro de flush positif et un poids frais supérieur à zéro.")
            return
        }
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            showStatus("Stockage local indisponible : configuration de l’application absente.")
            return
        }
        showStatus("Vérification de l’identité locale…")
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                showStatus("Opération refusée : aucune identité locale précédemment validée.")
                return@localOperationIdentity
            }
            val requestId = UUID.randomUUID().toString()
            val eventId = UUID.randomUUID().toString()
            val occurredAt = System.currentTimeMillis() / 1000L
            showStatus("Enregistrement local du flush $flushNumber…")
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeRecordCultivationHarvest(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        requestId,
                        cycleId,
                        eventId,
                        flushNumber,
                        freshWeightG,
                        occurredAt,
                    )
                } catch (_: Exception) {
                    null
                }
                runOnUiThread {
                    val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                    if (payload?.optBoolean("ok") == true) {
                        showStatus("Flush $flushNumber enregistré : ${freshWeightG} g frais. En attente de synchronisation.")
                        harvestFlushInput?.text?.clear()
                        harvestWeightInput?.text?.clear()
                        loadCultivationCycles()
                    } else {
                        val error = payload?.optString("error").orEmpty()
                        showStatus(
                            when (error) {
                                "local_identity_unavailable" -> "Opération refusée : identité locale indisponible."
                                "invalid_local_identity" -> "Identité locale invalide. Reconnecte-toi."
                                "invalid_request_id" -> "Impossible de préparer la commande locale."
                                "local_storage_unavailable" -> "Récolte refusée : vérifie le statut du cycle, le numéro de flush et la chronologie."
                                else -> "Échec de l’enregistrement de la récolte. Vérifie les valeurs et réessaie."
                            },
                        )
                    }
                }
            }
        }
    }

    private fun reportCultivationContamination() {
        val cycleId = contaminationCycleIdInput?.text?.toString()?.trim().orEmpty()
        val observation = contaminationObservationInput?.text?.toString()?.trim().orEmpty()
        if (cycleId.isBlank() || observation.isBlank()) {
            showStatus("Renseigne le cycle et une observation concrète de contamination.")
            return
        }
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            showStatus("Stockage local indisponible : configuration de l’application absente.")
            return
        }
        showStatus("Vérification de l’identité locale…")
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                showStatus("Signalement refusé : aucune identité locale précédemment validée.")
                return@localOperationIdentity
            }
            val requestId = UUID.randomUUID().toString()
            val eventId = UUID.randomUUID().toString()
            val occurredAt = System.currentTimeMillis() / 1000L
            showStatus("Enregistrement du signalement et mise en quarantaine…")
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeReportCultivationContamination(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        requestId,
                        cycleId,
                        eventId,
                        observation,
                        occurredAt,
                    )
                } catch (_: Exception) {
                    null
                }
                runOnUiThread {
                    val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                    if (payload?.optBoolean("ok") == true) {
                        showStatus("Contamination signalée. Cycle placé en quarantaine ; récoltes bloquées jusqu'à clôture.")
                        contaminationObservationInput?.text?.clear()
                        loadCultivationCycles()
                    } else {
                        val error = payload?.optString("error").orEmpty()
                        showStatus(
                            when (error) {
                                "local_identity_unavailable" -> "Signalement refusé : identité locale indisponible."
                                "invalid_local_identity" -> "Identité locale invalide. Reconnecte-toi."
                                "invalid_request_id" -> "Impossible de préparer la commande locale."
                                "local_storage_unavailable" -> "Signalement refusé : vérifie le cycle, son état et la chronologie."
                                else -> "Échec du signalement. Vérifie les informations et réessaie."
                            },
                        )
                    }
                }
            }
        }
    }

    private fun closeCultivationCycle() {
        val cycleId = closeCycleIdInput?.text?.toString()?.trim().orEmpty()
        if (cycleId.isBlank()) {
            showStatus("Renseigne l’identifiant du cycle à clôturer.")
            return
        }
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            showStatus("Stockage local indisponible : configuration de l’application absente.")
            return
        }
        showStatus("Vérification de l’identité locale…")
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                showStatus("Clôture refusée : aucune identité locale précédemment validée.")
                return@localOperationIdentity
            }
            val requestId = UUID.randomUUID().toString()
            val eventId = UUID.randomUUID().toString()
            val occurredAt = System.currentTimeMillis() / 1000L
            showStatus("Clôture du cycle et enregistrement de l’événement…")
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeCloseCultivationCycle(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        requestId,
                        cycleId,
                        eventId,
                        occurredAt,
                    )
                } catch (_: Exception) {
                    null
                }
                runOnUiThread {
                    val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                    if (payload?.optBoolean("ok") == true) {
                        showStatus("Cycle clôturé localement. L’historique et la synchronisation sont conservés.")
                        closeCycleIdInput?.text?.clear()
                        loadCultivationCycles()
                    } else {
                        val error = payload?.optString("error").orEmpty()
                        showStatus(
                            when (error) {
                                "local_identity_unavailable" -> "Clôture refusée : identité locale indisponible."
                                "invalid_local_identity" -> "Identité locale invalide. Reconnecte-toi."
                                "invalid_request_id" -> "Impossible de préparer la commande locale."
                                "local_storage_unavailable" -> "Clôture impossible : vérifie le cycle, son état et la chronologie."
                                else -> "Échec de clôture. Vérifie l’identifiant et réessaie."
                            },
                        )
                    }
                }
            }
        }
    }

    private fun abortCultivationCycle() {
        val cycleId = abortCycleIdInput?.text?.toString()?.trim().orEmpty()
        val reason = abortReasonInput?.text?.toString()?.trim().orEmpty()
        if (cycleId.isBlank() || reason.isBlank()) {
            showStatus("Renseigne le cycle et le motif de l’abandon.")
            return
        }
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            showStatus("Stockage local indisponible : configuration de l’application absente.")
            return
        }
        showStatus("Vérification de l’identité locale…")
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                showStatus("Abandon refusé : aucune identité locale précédemment validée.")
                return@localOperationIdentity
            }
            val requestId = UUID.randomUUID().toString()
            val eventId = UUID.randomUUID().toString()
            val occurredAt = System.currentTimeMillis() / 1000L
            showStatus("Enregistrement de l’abandon et de son motif…")
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeAbortCultivationCycle(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        requestId,
                        cycleId,
                        eventId,
                        reason,
                        occurredAt,
                    )
                } catch (_: Exception) {
                    null
                }
                runOnUiThread {
                    val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                    if (payload?.optBoolean("ok") == true) {
                        showStatus("Cycle abandonné. Le motif est conservé dans l’historique et la synchronisation.")
                        abortCycleIdInput?.text?.clear()
                        abortReasonInput?.text?.clear()
                        loadCultivationCycles()
                    } else {
                        val error = payload?.optString("error").orEmpty()
                        showStatus(
                            when (error) {
                                "local_identity_unavailable" -> "Abandon refusé : identité locale indisponible."
                                "invalid_local_identity" -> "Identité locale invalide. Reconnecte-toi."
                                "invalid_request_id" -> "Impossible de préparer la commande locale."
                                "local_storage_unavailable" -> "Abandon impossible : vérifie le cycle, son état, le motif et la chronologie."
                                else -> "Échec de l’abandon. Vérifie les informations et réessaie."
                            },
                        )
                    }
                }
            }
        }
    }

    private fun loadCultivationCycles() {
        val sessions = syncComponents?.sessions
        if (sessions == null) {
            showStatus("Stockage local indisponible : configuration de l’application absente.")
            return
        }
        cycleListView?.removeAllViews()
        cycleListView?.addView(label("Lecture des cycles locaux…", 13, Color.rgb(192, 193, 189)))
        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
            if (identity == null) {
                cycleListView?.removeAllViews()
                cycleListView?.addView(label("Aucune identité locale validée. Reconnecte-toi pour ouvrir cet espace.", 13, Color.rgb(192, 193, 189)))
                return@localOperationIdentity
            }
            val requestId = UUID.randomUUID().toString()
            worker.execute {
                val raw = try {
                    MycologyNativeBridge.nativeListCultivationCycles(
                        getDatabasePath(localDatabaseFileName).absolutePath,
                        identity.userId,
                        identity.organizationId,
                        requestId,
                    )
                } catch (_: Exception) {
                    null
                }
                runOnUiThread {
                    val payload = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
                    val cycles = payload?.optJSONArray("cycles")
                    if (payload?.optBoolean("ok") != true || cycles == null) {
                        cycleListView?.removeAllViews()
                        val message = when (payload?.optString("error")) {
                            "local_identity_unavailable" -> "Identité locale indisponible."
                            "invalid_local_identity" -> "Identité locale invalide. Reconnecte-toi."
                            "local_storage_unavailable" -> "Base Myco locale indisponible."
                            else -> "Impossible de lire les cycles locaux."
                        }
                        cycleListView?.addView(label(message, 13, Color.rgb(192, 193, 189)))
                        return@runOnUiThread
                    }
                    cycleListView?.removeAllViews()
                    cycleListView?.addView(label("CYCLES ENREGISTRÉS · " + cycles.length(), 12, accentColor))
                    if (cycles.length() == 0) {
                        cycleListView?.addView(label("Aucun cycle enregistré dans cet espace.", 13, Color.rgb(192, 193, 189)))
                        return@runOnUiThread
                    }
                    for (index in 0 until cycles.length()) {
                        val cycle = cycles.optJSONObject(index) ?: continue
                        val cycleId = cycle.optString("id").trim()
                        if (cycleId.isBlank()) continue
                        val status = when (cycle.optString("status")) {
                            "incubating" -> "Incubation"
                            "fruiting" -> "Fructification"
                            "quarantined" -> "Quarantaine"
                            "closed" -> "Clôturé"
                            "aborted" -> "Arrêté"
                            else -> "État inconnu"
                        }
                        val summary = cycleId + " · " + status +
                            "\nCulture : " + cycle.optString("culture") +
                            " · Substrat : " + cycle.optString("material") +
                            "\nÉvénements : " + cycle.optInt("event_count") +
                            " · Récoltes : " + cycle.optInt("last_flush")
                        cycleListView?.addView(actionButton(summary) {
                            if (cycleSelection.select(cycleId)) {
                                populateCycleOperationFields(cycleId)
                                renderCycleDetail(cycle)
                                showStatus("Cycle " + cycleId + " sélectionné. Les opérations utiliseront cet identifiant.")
                            }
                        }, fieldParams())
                    }
                }
            }
        }
    }

    private fun renderCycleDetail(cycle: JSONObject) {
        val cycleId = cycle.optString("id").trim()
        val status = when (cycle.optString("status")) {
            "incubating" -> "Incubation"
            "fruiting" -> "Fructification"
            "quarantined" -> "Quarantaine"
            "closed" -> "Clôturé"
            "aborted" -> "Arrêté"
            else -> "État inconnu"
        }
        val events = cycle.optJSONArray("events")
        val descriptions = mutableListOf<String>()
        if (events != null) {
            for (index in 0 until events.length()) {
                val event = events.optJSONObject(index) ?: continue
                val kind = event.optJSONObject("kind") ?: JSONObject()
                val description = when (kind.optString("type")) {
                    "inoculated" -> "Inoculation"
                    "fruiting" -> "Début de fructification"
                    "harvest" -> "Récolte · flush " + kind.optInt("flush") + ", " + kind.optDouble("weight_g") + " g"
                    "contamination" -> "Contamination · " + kind.optString("observation")
                    "closed" -> "Clôture"
                    "aborted" -> "Abandon · " + kind.optString("reason")
                    else -> "Événement"
                }
                val timestamp = event.optLong("occurred_at")
                val date = if (timestamp > 0L) java.text.DateFormat.getDateTimeInstance().format(java.util.Date(timestamp * 1000L)) else "Date inconnue"
                descriptions.add(description + " · " + date)
            }
        }
        val lines = MycologyCycleDetailFormatter.format(cycleId, status, cycle.optString("culture"), cycle.optString("material"), cycle.optInt("event_count"), cycle.optInt("last_flush"), descriptions)
        cycleDetailView?.removeAllViews()
        cycleDetailView?.addView(label("DÉTAIL DU CYCLE", 12, accentColor))
        lines.forEachIndexed { index, line ->
            val size = if (index == 0) 18 else 13
            val color = if (index == 0) Color.rgb(238, 233, 223) else Color.rgb(192, 193, 189)
            cycleDetailView?.addView(label(line, size, color))
        }
    }
    private fun populateCycleOperationFields(cycleId: String) {
        fruitingCycleIdInput?.setText(cycleId)
        harvestCycleIdInput?.setText(cycleId)
        contaminationCycleIdInput?.setText(cycleId)
        closeCycleIdInput?.setText(cycleId)
        abortCycleIdInput?.setText(cycleId)
    }

    private fun signIn() {
        val url = BuildConfig.SUPABASE_URL
        val key = BuildConfig.SUPABASE_PUBLISHABLE_KEY
        val sessions = syncComponents?.sessions
        val email = emailInput?.text?.toString().orEmpty().trim()
        val password = passwordInput?.text?.toString().orEmpty()
        if (url.isBlank() || key.isBlank() || sessions == null) {
            showStatus("Configuration Supabase absente.")
            return
        }
        if (email.isBlank() || password.isBlank()) {
            showStatus("Renseigne ton e-mail et ton mot de passe.")
            return
        }
        showStatus("Authentification en cours…")
        worker.execute {
            val result = SupabasePasswordAuthClient(url, key).signIn(email, password)
            runOnUiThread {
                when (result) {
                    is PasswordSignInResult.Success -> sessions.establish(result.tokens) { sessionResult ->
                        when (sessionResult) {
                            is SessionOperationResult.Success -> showSessionState(sessionResult.state)
                            is SessionOperationResult.Failure -> showStatus("Validation de session impossible.")
                        }
                    }
                    PasswordSignInResult.Rejected -> showStatus("Identifiants refusés ou compte sans organisation autorisée.")
                    PasswordSignInResult.NetworkFailure -> showStatus("Réseau indisponible. Réessaie lorsque la connexion revient.")
                }
            }
        }
        passwordInput?.text?.clear()
    }

    private fun showSessionState(state: SessionState) {
        showStatus(
            when (state) {
                is SessionState.Authenticated -> "Connecté · organisation ${state.organizationId}"
                SessionState.SignedOut -> "Déconnecté."
                SessionState.Offline -> {
                    syncComponents?.sessions?.let { sessions ->
                        AndroidMycologySessionPort(sessions).localOperationIdentity { identity ->
                            showStatus(
                                if (identity != null) {
                                    "Hors ligne · espace local reconnu. Les opérations locales peuvent être préparées."
                                } else {
                                    "Hors ligne · aucune identité locale validée. Reconnecte-toi avant toute opération."
                                },
                            )
                        }
                    }
                    "Hors ligne · vérification de la partition locale…"
                }
                SessionState.ReauthenticationRequired -> "Authentification requise. Reconnecte-toi."
            },
        )
    }

    private fun showStatus(message: String) {
        statusView?.text = message
    }

    private fun label(value: String, size: Int, color: Int) = TextView(this).apply {
        text = value
        textSize = size.toFloat()
        setTextColor(color)
        setPadding(0, dp(8), 0, dp(8))
    }

    private fun actionButton(value: String, action: () -> Unit) = Button(this).apply {
        text = value
        isAllCaps = false
        setTextColor(Color.rgb(238, 233, 223))
        setBackgroundColor(Color.rgb(35, 42, 52))
        setOnClickListener { action() }
    }

    private fun fieldParams() = LinearLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT,
        ViewGroup.LayoutParams.WRAP_CONTENT,
    ).apply { topMargin = dp(8) }

    private fun dp(value: Int): Int =
        (value * resources.displayMetrics.density).toInt()

    override fun onDestroy() {
        worker.shutdown()
        super.onDestroy()
    }
}
