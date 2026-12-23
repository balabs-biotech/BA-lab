package com.balabs.cultureops.greentech

import android.graphics.Color
import android.graphics.BitmapFactory
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Spinner
import android.widget.ArrayAdapter
import com.balabs.cultureops.shared.AndroidSupabaseSessionFactory
import com.balabs.cultureops.shared.PasswordSignInResult
import com.balabs.cultureops.shared.ProtectedOperationResult
import com.balabs.cultureops.shared.ProductSection
import com.balabs.cultureops.shared.ProductShellActivity
import com.balabs.cultureops.shared.SessionOperationResult
import com.balabs.cultureops.shared.SessionState
import com.balabs.cultureops.shared.SupabasePasswordAuthClient
import com.balabs.cultureops.shared.SupabaseSessionOperationRunner
import java.util.concurrent.Executor
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.time.LocalDate
import java.time.ZoneOffset

class MainActivity : ProductShellActivity() {
    override val productName = "CultureOps GreenTech"
    override val domainName = "GreenTech"
    override val productCode = 3
    override val accentColor = Color.parseColor("#91AD79")
    override val productDescription = "Relier les sites, observations terrain, données satellites et veille."
    override val sections = listOf(
        ProductSection("Sites", "Sites géoréférencés et observations terrain."),
        ProductSection("Capteurs", "Inventaire des capteurs et télémétrie."),
        ProductSection("Environnement", "Séries environnementales et provenance des observations."),
        ProductSection("Satellite", "Exploration des données satellitaires."),
        ProductSection("Veille", "Sources et suivi de la veille environnementale."),
    )

    private val worker: ExecutorService by lazy { Executors.newSingleThreadExecutor() }
    private val callbackExecutor = Executor { command ->
        Handler(Looper.getMainLooper()).post(command)
    }
    private val satelliteReader by lazy {
        GreenTechSatelliteReader(BuildConfig.SUPABASE_URL, BuildConfig.SUPABASE_PUBLISHABLE_KEY)
    }
    private val weatherReader by lazy {
        GreenTechWeatherReader(BuildConfig.SUPABASE_URL, BuildConfig.SUPABASE_PUBLISHABLE_KEY)
    }
    private val siteReader by lazy {
        GreenTechSiteReader(BuildConfig.SUPABASE_URL, BuildConfig.SUPABASE_PUBLISHABLE_KEY)
    }
    private val passwordClient by lazy {
        SupabasePasswordAuthClient(BuildConfig.SUPABASE_URL, BuildConfig.SUPABASE_PUBLISHABLE_KEY)
    }
    private val sessionRunner: SupabaseSessionOperationRunner by lazy {
        AndroidSupabaseSessionFactory.create(
            context = applicationContext,
            projectUrl = BuildConfig.SUPABASE_URL,
            publishableKey = BuildConfig.SUPABASE_PUBLISHABLE_KEY,
            worker = worker,
            callbackExecutor = callbackExecutor,
        )
    }

    private var restoreStarted = false
    private var sessionState: SessionState = SessionState.SignedOut
    private var statusView: TextView? = null
    private var emailInput: EditText? = null
    private var passwordInput: EditText? = null
    private var signInButton: Button? = null
    private var signOutButton: Button? = null
    private var sites: List<GreenTechSite> = emptyList()
    private val coordinateEditorState = GreenTechCoordinateEditorState()
    private var sitesStatus = ""
    private var siteLoadStartedForOrganization: String? = null
    private var weatherStatus = ""
    private var weatherLoading = false
    private var weatherObservations: List<GreenTechWeatherObservation> = emptyList()
    private var weatherSelectedSiteId: String? = null
    private var satelliteStatus = ""
    private var satelliteScenes: List<GreenTechSatelliteScene> = emptyList()
    private var satelliteSelectedSiteId: String? = null
    private var satelliteLoading = false
    private var ndviLoading = false
    private var ndviStatus = ""
    private var ndviPreview: GreenTechNdviPreview? = null

    override fun renderProductHome(container: LinearLayout): Boolean {
        if (sitesStatus.isBlank()) sitesStatus = getString(R.string.sites_status_default)
        if (weatherStatus.isBlank()) weatherStatus = getString(R.string.choose_site_weather)
        if (satelliteStatus.isBlank()) satelliteStatus = getString(R.string.choose_site_satellite)
        if (ndviStatus.isBlank()) ndviStatus = getString(R.string.choose_acquisition_ndvi)
        container.addView(nativeText("BA LABS  /  CULTUREOPS NEXT", 11, COPPER, true))
        container.addView(nativeText("GreenTech", 32, IVORY, true).apply {
            setPadding(0, dp(18), 0, dp(6))
        })
        container.addView(nativeText(getString(R.string.home_tagline), 10, accentColor, true))
        container.addView(nativeText(if (rustRuntimeReady()) "MOTEUR RUST  /  CONNECTÉ" else "MOTEUR RUST  /  INDISPONIBLE", 10, if (rustRuntimeReady()) COPPER else MUTED, true).apply { setPadding(0, dp(16), 0, dp(4)) })
        container.addView(nativeText(if (localStoreReady()) "STOCKAGE SQLITE  /  PRÊT" else "STOCKAGE SQLITE  /  INDISPONIBLE", 10, if (localStoreReady()) COPPER else MUTED, true))
        container.addView(nativeText(
            getString(R.string.home_description),
            14,
            MUTED,
            false,
        ).apply { setPadding(0, dp(18), 0, dp(22)) })

        statusView = nativeText(sessionDescription(sessionState), 12, accentColor, true)
        container.addView(statusView)

        emailInput = nativeField(getString(R.string.email_address)).apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
            visibility = if (sessionState is SessionState.Authenticated) View.GONE else View.VISIBLE
        }
        passwordInput = nativeField(getString(R.string.password)).apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            visibility = if (sessionState is SessionState.Authenticated) View.GONE else View.VISIBLE
        }
        container.addView(emailInput)
        container.addView(passwordInput)

        signInButton = nativeButton(getString(R.string.sign_in)) { submitSignIn() }.apply {
            visibility = if (sessionState is SessionState.Authenticated) View.GONE else View.VISIBLE
        }
        signOutButton = nativeButton(getString(R.string.sign_out)) { submitSignOut() }.apply {
            visibility = if (sessionState is SessionState.Authenticated) View.VISIBLE else View.GONE
        }
        container.addView(signInButton)
        container.addView(signOutButton)

        container.addView(nativeText(getString(R.string.sites_and_plots), 11, accentColor, true).apply {
            setPadding(0, dp(26), 0, dp(8))
        })
        renderSitesSection(container)

        container.addView(nativeText(getString(R.string.workspaces), 11, accentColor, true).apply {
            setPadding(0, dp(28), 0, dp(8))
        })
        sections.forEachIndexed { index, section ->
            container.addView(nativeButton(section.title) { openSection(index) })
        }

        if (!restoreStarted) {
            restoreStarted = true
            sessionRunner.restore(::handleSessionResult)
        }
        return true
    }

    override fun renderProductSection(container: LinearLayout, section: ProductSection): Boolean {
        container.addView(nativeText(section.title, 28, IVORY, true).apply {
            setPadding(0, dp(20), 0, dp(12))
        })
        container.addView(nativeText(section.description, 14, MUTED, false))
        container.addView(nativeText(sessionDescription(sessionState), 11, accentColor, true).apply {
            setPadding(0, dp(22), 0, dp(12))
        })
        when (section.title) {
            "Sites" -> renderSitesSection(container)
            "Environnement" -> renderWeatherSection(container)
            "Satellite" -> renderSatelliteSection(container)
            else -> container.addView(nativeText(
                "Ce volet sera activé par son adaptateur GreenTech dédié.",
                13,
                MUTED,
                false,
            ))
        }
        return true
    }

    private fun renderSitesSection(container: LinearLayout) {
        container.addView(nativeText(sitesStatus, 12, MUTED, false).apply {
            setPadding(0, dp(8), 0, dp(12))
        })
        val organizationId = (sessionState as? SessionState.Authenticated)?.organizationId
        if (organizationId == null) {
            container.addView(nativeText(getString(R.string.login_to_manage), 13, MUTED, false))
            return
        }

        container.addView(nativeText(getString(R.string.add_farm), 11, accentColor, true).apply {
            setPadding(0, dp(14), 0, dp(8))
        })
        container.addView(nativeText(
            getString(R.string.site_create_hint),
            12, MUTED, false,
        ))
        val nameField = nativeField(getString(R.string.site_name))
        val codeField = nativeField(getString(R.string.site_code))
        val typeLabels = listOf(getString(R.string.type_farm), getString(R.string.type_greenhouse), getString(R.string.type_plot), getString(R.string.type_monitoring), getString(R.string.type_other))
        val typeCodes = listOf("farm", "greenhouse", "plot", "monitoring", "other")
        val typeSelector = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                typeLabels,
            )
        }
        container.addView(nameField)
        container.addView(codeField)
        container.addView(nativeText(getString(R.string.site_type), 12, MUTED, false))
        container.addView(typeSelector)
        val createButton = nativeButton(getString(R.string.save_farm)) {
            val name = nameField.text.toString().trim()
            val code = codeField.text.toString().trim()
            val type = typeCodes.getOrElse(typeSelector.selectedItemPosition) { "farm" }
            if (name.isBlank() || code.isBlank()) {
                sitesStatus = getString(R.string.create_required)
                showPage()
                return@nativeButton
            }
            sitesStatus = getString(R.string.saving_farm)
            showPage()
            sessionRunner.executeAuthenticated(
                operation = { token ->
                    siteReader.create(token, organizationId, code, name, type)
                    siteReader.list(token, organizationId)
                },
            ) { result ->
                when (result) {
                    is ProtectedOperationResult.Success -> {
                        sites = result.value
                        sitesStatus = getString(R.string.farm_saved)
                    }
                    is ProtectedOperationResult.Failure -> sitesStatus =
                        "Enregistrement impossible. Vérifiez le code et vos droits d’accès."
                    ProtectedOperationResult.SessionUnavailable -> sitesStatus =
                        getString(R.string.session_restore)
                }
                showPage()
            }
        }
        container.addView(createButton)

        if (sites.isEmpty()) {
            container.addView(nativeText(
                getString(R.string.no_farms),
                13, MUTED, false,
            ).apply { setPadding(0, dp(16), 0, dp(8)) })
        }
        sites.forEach { site ->
            container.addView(nativeText(site.name, 16, IVORY, true).apply {
                setPadding(0, dp(18), 0, dp(3))
            })
            container.addView(nativeText(
                "${site.code}  ·  ${site.locationType}  ·  " +
                    if (site.latitude != null && site.longitude != null) getString(R.string.coordinates_confirmed) else getString(R.string.without_coordinates),
                11, MUTED, false,
            ))
            if (site.latitude != null && site.longitude != null) {
                container.addView(nativeText(
                    "Position : ${"%.5f".format(java.util.Locale.US, site.latitude)}, ${"%.5f".format(java.util.Locale.US, site.longitude)}",
                    12, MUTED, false,
                ).apply { setPadding(0, dp(8), 0, dp(4)) })
            }
            val coordinateEditorExpanded = coordinateEditorState.isExpanded(site.id)
            container.addView(nativeButton(
                if (coordinateEditorExpanded) getString(R.string.close_position_editor)
                else if (site.latitude == null || site.longitude == null) getString(R.string.add_position)
                else getString(R.string.edit_position),
            ) {
                coordinateEditorState.toggle(site.id)
                showPage()
            })
            if (coordinateEditorState.isExpanded(site.id)) {
                val latitudeField = nativeField(getString(R.string.latitude)).apply {
                    inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL or InputType.TYPE_NUMBER_FLAG_SIGNED
                    site.latitude?.let { setText(it.toString()) }
                }
                val longitudeField = nativeField(getString(R.string.longitude)).apply {
                    inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL or InputType.TYPE_NUMBER_FLAG_SIGNED
                    site.longitude?.let { setText(it.toString()) }
                }
                container.addView(nativeText(
                    getString(R.string.coordinate_hint),
                    12, MUTED, false,
                ))
                container.addView(latitudeField)
                container.addView(longitudeField)
                val saveCoordinates = nativeButton(getString(R.string.confirm_position)) {
                    val latitude = latitudeField.text.toString().trim().toDoubleOrNull()
                    val longitude = longitudeField.text.toString().trim().toDoubleOrNull()
                    if (latitude == null || longitude == null ||
                        !latitude.isFinite() || !longitude.isFinite() ||
                        latitude !in -90.0..90.0 || longitude !in -180.0..180.0
                    ) {
                        sitesStatus = getString(R.string.coordinates_pair_invalid)
                        showPage()
                        return@nativeButton
                    }
                    sitesStatus = getString(R.string.saving_coordinates)
                    showPage()
                    sessionRunner.executeAuthenticated(
                        operation = { token ->
                            siteReader.updateCoordinates(token, organizationId, site.id, latitude, longitude)
                            siteReader.list(token, organizationId)
                        },
                    ) { result ->
                        when (result) {
                            is ProtectedOperationResult.Success -> {
                                sites = result.value
                                sitesStatus = getString(R.string.coordinates_saved, site.name)
                                coordinateEditorState.close(site.id)
                            }
                            is ProtectedOperationResult.Failure -> sitesStatus =
                                getString(R.string.coordinates_failed)
                            ProtectedOperationResult.SessionUnavailable -> sitesStatus =
                                "Votre session doit être rétablie avant de confirmer la position."
                        }
                        showPage()
                    }
                }
                container.addView(saveCoordinates)
            }
        }
    }

    private fun submitSignIn() {
        val email = emailInput?.text?.toString().orEmpty().trim()
        val password = passwordInput?.text?.toString().orEmpty()
        if (email.isBlank() || password.isBlank()) {
            statusView?.text = getString(R.string.signin_required)
            return
        }
        signInButton?.isEnabled = false
        statusView?.text = getString(R.string.signin_in_progress)
        worker.execute {
            when (val result = passwordClient.signIn(email, password)) {
                is PasswordSignInResult.Success -> sessionRunner.establish(result.tokens, ::handleSessionResult)
                PasswordSignInResult.Rejected -> callbackExecutor.execute {
                    statusView?.text = getString(R.string.signin_rejected)
                    signInButton?.isEnabled = true
                }
                PasswordSignInResult.NetworkFailure -> callbackExecutor.execute {
                    statusView?.text = "Service de connexion indisponible. Réessayez lorsque le réseau sera rétabli."
                    signInButton?.isEnabled = true
                }
            }
        }
    }

    private fun submitSignOut() {
        signOutButton?.isEnabled = false
        sessionRunner.logout(::handleSessionResult)
    }

    private fun handleSessionResult(result: SessionOperationResult) {
        when (result) {
            is SessionOperationResult.Success -> {
                sessionState = result.state
                val organizationId = (result.state as? SessionState.Authenticated)?.organizationId
                if (organizationId == null) {
                    siteLoadStartedForOrganization = null
                    sites = emptyList()
                    sitesStatus = getString(R.string.sites_status_default)
                    weatherLoading = false
                    weatherObservations = emptyList()
                    weatherSelectedSiteId = null
                    weatherStatus = "Connectez-vous pour charger les observations."
                    satelliteLoading = false
                    satelliteScenes = emptyList()
                    satelliteSelectedSiteId = null
                    satelliteStatus = "Connectez-vous pour rechercher les scènes."
                    ndviLoading = false
                    ndviPreview = null
                    ndviStatus = "Connectez-vous pour calculer le NDVI."
                } else if (siteLoadStartedForOrganization != organizationId) {
                    siteLoadStartedForOrganization = organizationId
                    sites = emptyList()
                    sitesStatus = "Chargement des sites autorisés par RLS…"
                    sessionRunner.executeAuthenticated(
                        operation = { accessToken -> siteReader.list(accessToken, organizationId) },
                    ) { protectedResult ->
                        when (protectedResult) {
                            is ProtectedOperationResult.Success -> {
                                sites = protectedResult.value
                                sitesStatus = if (sites.isEmpty()) "Aucun site enregistré pour cette organisation."
                                    else "${sites.size} site(s) chargé(s) depuis Supabase."
                            }
                            is ProtectedOperationResult.Failure -> {
                                sitesStatus = "Le registre des sites est indisponible."
                            }
                            ProtectedOperationResult.SessionUnavailable -> {
                                sitesStatus = "La session n’autorise pas la lecture des sites."
                            }
                        }
                        showPage()
                    }
                }
                showPage()
            }
            is SessionOperationResult.Failure -> {
                statusView?.text = "Impossible de vérifier la session sécurisée."
                signInButton?.isEnabled = true
                signOutButton?.isEnabled = true
            }
        }
    }



    private fun renderSatelliteSection(container: LinearLayout) {
        container.addView(nativeText(
            "SENTINEL-2 L2A · CATALOGUE COPERNICUS",
            10,
            accentColor,
            true,
        ))
        val mappedSites = sites.filter { it.latitude != null && it.longitude != null }
        if (mappedSites.isEmpty()) {
            container.addView(nativeText(
                "Aucun site géoréférencé n’est disponible. Confirmez les coordonnées avant de rechercher les acquisitions.",
                13,
                MUTED,
                false,
            ))
            return
        }
        val selector = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                mappedSites.map { "${it.name} · ${it.code}" },
            )
            val selected = mappedSites.indexOfFirst { it.id == satelliteSelectedSiteId }
            setSelection(if (selected >= 0) selected else 0)
        }
        container.addView(selector)
        container.addView(nativeText(satelliteStatus, 12, MUTED, false).apply {
            setPadding(0, dp(12), 0, dp(10))
        })
        val searchButton = nativeButton("Rechercher les 90 derniers jours") {
            val site = mappedSites.getOrNull(selector.selectedItemPosition) ?: return@nativeButton
            satelliteSelectedSiteId = site.id
            val end = LocalDate.now(ZoneOffset.UTC).minusDays(1)
            val start = end.minusDays(89)
            satelliteLoading = true
            satelliteStatus = "Recherche dans Copernicus Data Space STAC…"
            satelliteScenes = emptyList()
            ndviPreview = null
            ndviStatus = getString(R.string.choose_acquisition_ndvi)
            showPage()
            sessionRunner.executeAuthenticated(
                operation = { token ->
                    satelliteReader.search(token, site.id, start.toString(), end.toString(), 80.0, 10)
                },
            ) { result ->
                satelliteLoading = false
                when (result) {
                    is ProtectedOperationResult.Success -> {
                        satelliteScenes = result.value
                        satelliteStatus = if (satelliteScenes.isEmpty()) {
                            "Aucune acquisition trouvée pour la période et le seuil nuageux."
                        } else {
                            "${satelliteScenes.size} scène(s) Sentinel-2 L2A · ${start} → ${end} · nuages ≤ 80 %."
                        }
                    }
                    is ProtectedOperationResult.Failure -> {
                        satelliteStatus = "Le catalogue Copernicus est indisponible ou l’accès a été refusé."
                    }
                    ProtectedOperationResult.SessionUnavailable -> {
                        satelliteStatus = "Une session validée est requise pour rechercher les scènes."
                    }
                }
                showPage()
            }
        }
        searchButton.isEnabled = !satelliteLoading
        container.addView(searchButton)
        satelliteScenes.forEach { scene ->
            val date = scene.acquiredAt.take(10)
            val cloud = scene.cloudCoverPercent?.let {
                String.format(java.util.Locale.FRANCE, "%.1f %% de nuages", it)
            } ?: "Couverture nuageuse non renseignée"
            container.addView(nativeText(
                "${scene.platform}  ·  $date  ·  $cloud",
                13,
                IVORY,
                true,
            ).apply { setPadding(0, dp(12), 0, dp(6)) })
            container.addView(nativeText(scene.id, 9, MUTED, false))
            if (scene.browserUrl.startsWith("https://browser.dataspace.copernicus.eu/")) {
                container.addView(nativeButton("Ouvrir dans Copernicus") {
                    startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(scene.browserUrl)))
                })
            }
            val previewButton = nativeButton("Calculer NDVI pour cette date") {
                val siteId = satelliteSelectedSiteId ?: return@nativeButton
                val date = scene.acquiredAt.take(10)
                if (date.isNotBlank()) loadNdviPreview(siteId, date)
            }
            previewButton.isEnabled = !ndviLoading && scene.acquiredAt.isNotBlank()
            container.addView(previewButton)
        }
        container.addView(nativeText(ndviStatus, 11, MUTED, false).apply {
            setPadding(0, dp(16), 0, dp(8))
        })
        ndviPreview?.let { preview ->
            val bitmap = BitmapFactory.decodeByteArray(preview.png, 0, preview.png.size)
            if (bitmap != null) {
                val image = ImageView(this).apply {
                    setImageBitmap(bitmap)
                    adjustViewBounds = true
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    layoutParams = LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT,
                        dp(320),
                    ).apply { bottomMargin = dp(12) }
                }
                container.addView(image)
            }
            val mean = preview.meanNdvi?.let { String.format(java.util.Locale.FRANCE, "%.3f", it) } ?: "—"
            val valid = preview.validPixelPercent?.let { String.format(java.util.Locale.FRANCE, "%.1f %%", it) } ?: "—"
            val cloud = preview.cloudCoverScenePercent?.let { String.format(java.util.Locale.FRANCE, "%.1f %%", it) } ?: "—"
            container.addView(nativeText(
                "NDVI moyen  $mean  ·  Pixels valides  $valid  ·  Nuages scène  $cloud  ·  Masque SCL  ${if (preview.cloudMaskApplied) "appliqué" else "indisponible"}",
                12,
                IVORY,
                true,
            ))
            container.addView(nativeText(
                "${preview.source}  ·  Acquisition ${preview.acquiredAt}",
                9,
                MUTED,
                false,
            ))
        }
        container.addView(nativeText(
            "L’aperçu est calculé par Earth Search / AWS Open Data pour la date choisie. La fenêtre géographique reste un contexte autour du point du site (environ 1,1 km), pas une limite parcellaire.",
            11,
            MUTED,
            false,
        ).apply { setPadding(0, dp(18), 0, 0) })
    }


    private fun loadNdviPreview(locationId: String, date: String) {
        ndviLoading = true
        ndviPreview = null
        ndviStatus = "Calcul du NDVI Sentinel-2 pour le $date…"
        showPage()
        sessionRunner.executeAuthenticated(
            operation = { token -> satelliteReader.previewNdvi(token, locationId, date) },
        ) { result ->
            ndviLoading = false
            when (result) {
                is ProtectedOperationResult.Success -> {
                    ndviPreview = result.value
                    ndviStatus = "Aperçu NDVI calculé · source Earth Search / AWS Open Data."
                }
                is ProtectedOperationResult.Failure -> {
                    ndviStatus = "Le calcul NDVI est indisponible pour cette date ou ce site."
                }
                ProtectedOperationResult.SessionUnavailable -> {
                    ndviStatus = "Une session validée est requise pour calculer le NDVI."
                }
            }
            showPage()
        }
    }

    private fun renderWeatherSection(container: LinearLayout) {
        container.addView(nativeText(
            "NASA POWER · HISTORIQUE QUOTIDIEN · DONNÉES ESTIMÉES SUR GRILLE",
            10,
            accentColor,
            true,
        ))
        val mappedSites = sites.filter { it.latitude != null && it.longitude != null }
        if (mappedSites.isEmpty()) {
            container.addView(nativeText(
                "Aucun site géoréférencé n’est disponible. Confirmez les coordonnées dans le registre Web avant de charger les séries météo.",
                13,
                MUTED,
                false,
            ))
            return
        }
        val names = mappedSites.map { "${it.name} · ${it.code}" }
        val selector = Spinner(this).apply {
            adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_dropdown_item, names)
            val selected = mappedSites.indexOfFirst { it.id == weatherSelectedSiteId }
            setSelection(if (selected >= 0) selected else 0)
        }
        container.addView(selector)
        container.addView(nativeText(weatherStatus, 12, MUTED, false).apply {
            setPadding(0, dp(12), 0, dp(10))
        })
        val loadButton = nativeButton("Charger les 30 derniers jours") {
            val site = mappedSites.getOrNull(selector.selectedItemPosition) ?: return@nativeButton
            weatherSelectedSiteId = site.id
            val end = LocalDate.now(ZoneOffset.UTC).minusDays(1)
            val start = end.minusDays(29)
            weatherLoading = true
            weatherStatus = "Vérification du cache et actualisation NASA POWER…"
            weatherObservations = emptyList()
            showPage()
            sessionRunner.executeAuthenticated(
                operation = { token ->
                    weatherReader.load(token, site.id, start.toString(), end.toString())
                },
            ) { result ->
                weatherLoading = false
                when (result) {
                    is ProtectedOperationResult.Success -> {
                        weatherObservations = result.value
                        weatherStatus = "${weatherObservations.size} observation(s) · ${start} → ${end} · NASA POWER · résolution indicative, pas une mesure locale."
                    }
                    is ProtectedOperationResult.Failure -> {
                        weatherStatus = "NASA POWER indisponible. Vérifiez la connexion, les droits et les coordonnées du site."
                    }
                    ProtectedOperationResult.SessionUnavailable -> {
                        weatherStatus = "Une session validée est requise pour lire les observations."
                    }
                }
                showPage()
            }
        }
        loadButton.isEnabled = !weatherLoading
        container.addView(loadButton)
        weatherObservations.forEach { observation ->
            val value = observation.value?.let { String.format(java.util.Locale.FRANCE, "%.2f", it) }
                ?: "—"
            val resolution = observation.spatialResolutionMeters?.let { " · ≈ ${(it / 1000).toInt()} km" }.orEmpty()
            container.addView(nativeText(
                "${observation.variableCode}  ·  $value ${observation.unitCode}  ·  ${observation.observedAt.take(10)}$resolution",
                12,
                IVORY,
                false,
            ).apply { setPadding(0, dp(8), 0, dp(8)) })
            container.addView(nativeText(
                "${observation.sourceParameter}  ·  ${observation.qualityFlag}",
                9,
                MUTED,
                false,
            ))
        }
    }

    private fun siteLine(site: GreenTechSite): String {
        val coordinates = if (site.latitude != null && site.longitude != null)
            "${"%.5f".format(site.latitude)}, ${"%.5f".format(site.longitude)}" else "Coordonnées non renseignées"
        return "${site.name}  ·  ${site.code}  ·  $coordinates"
    }

    private fun sessionDescription(state: SessionState): String = when (state) {
        is SessionState.Authenticated -> "SESSION VALIDÉE PAR RUST  ·  ORGANISATION AUTORISÉE"
        SessionState.SignedOut -> "CONNEXION REQUISE"
        SessionState.Offline -> "RÉSEAU INDISPONIBLE  ·  SESSION À RESTAURER"
        SessionState.ReauthenticationRequired -> "SESSION REFUSÉE  ·  RECONNEXION REQUISE"
    }

    override fun onDestroy() {
        worker.shutdown()
        super.onDestroy()
    }

    private fun nativeText(value: String, size: Int, color: Int, bold: Boolean) =
        TextView(this).apply {
            text = value
            textSize = size.toFloat()
            setTextColor(color)
            typeface = if (bold) android.graphics.Typeface.DEFAULT_BOLD else android.graphics.Typeface.DEFAULT
            setLineSpacing(dp(4).toFloat(), 1f)
        }

    private fun nativeField(hintText: String) = EditText(this).apply {
        hint = hintText
        setHintTextColor(Color.rgb(130, 139, 134))
        setTextColor(IVORY)
        textSize = 14f
        setSingleLine(true)
        setPadding(dp(12), dp(10), dp(12), dp(10))
        setBackgroundColor(Color.rgb(27, 36, 38))
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        ).apply { bottomMargin = dp(10) }
    }

    private fun nativeButton(label: String, action: () -> Unit) = Button(this).apply {
        text = label
        isAllCaps = false
        textSize = 13f
        setTextColor(IVORY)
        setBackgroundColor(Color.rgb(35, 47, 43))
        setPadding(dp(14), dp(8), dp(14), dp(8))
        setOnClickListener { action() }
        layoutParams = LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
        ).apply { bottomMargin = dp(8) }
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()

    private companion object {
        val IVORY = Color.rgb(238, 233, 223)
        val MUTED = Color.rgb(181, 190, 181)
        val COPPER = Color.rgb(188, 138, 98)
    }
}
