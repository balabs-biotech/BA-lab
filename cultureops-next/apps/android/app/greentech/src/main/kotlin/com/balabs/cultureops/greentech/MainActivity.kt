package com.balabs.cultureops.greentech

import android.app.AlertDialog
import android.app.DatePickerDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.widget.Toast
import org.json.JSONObject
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
import android.widget.ScrollView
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
import java.time.Instant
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
    private var fieldNotesRequestVersion = 0
    private var weatherStatus = ""
    private var weatherLoading = false
    private var weatherObservations: List<GreenTechWeatherObservation> = emptyList()
    private var weatherSelectedSiteId: String? = null
    private var activeEnvironmentalSiteId: String? = null
    private var environmentalTimeline: List<GreenTechEnvironmentalTimelineEntry> = emptyList()
    private var timelineStatus = ""
    private var timelineLoading = false
    private var timelineRequestVersion = 0
    private var satelliteStatus = ""
    private var satelliteScenes: List<GreenTechSatelliteScene> = emptyList()
    private var satelliteSelectedSiteId: String? = null
    private var satelliteLoading = false
    private var satelliteRequestVersion = 0
    private var ndviRequestVersion = 0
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
        container.addView(nativeText(if (rustRuntimeReady()) getString(R.string.engine_connected) else getString(R.string.engine_unavailable), 10, if (rustRuntimeReady()) COPPER else MUTED, true).apply { setPadding(0, dp(16), 0, dp(4)) })
        container.addView(nativeText(if (localStoreReady()) getString(R.string.storage_ready) else getString(R.string.storage_unavailable), 10, if (localStoreReady()) COPPER else MUTED, true))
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
            container.addView(nativeButton(sectionTitle(section.title)) { openSection(index) })
        }

        if (!restoreStarted) {
            restoreStarted = true
            sessionRunner.restore(::handleSessionResult)
        }
        return true
    }

    override fun renderProductSection(container: LinearLayout, section: ProductSection): Boolean {
        container.addView(nativeText(sectionTitle(section.title), 28, IVORY, true).apply {
            setPadding(0, dp(20), 0, dp(12))
        })
        container.addView(nativeText(sectionDescription(section.title), 14, MUTED, false))
        container.addView(nativeText(sessionDescription(sessionState), 11, accentColor, true).apply {
            setPadding(0, dp(22), 0, dp(12))
        })
        when (section.title) {
            "Sites" -> renderSitesSection(container)
            "Environnement" -> renderWeatherSection(container)
            "Satellite" -> renderSatelliteSection(container)
            else -> container.addView(nativeText(
                getString(R.string.section_placeholder),
                13,
                MUTED,
                false,
            ))
        }
        return true
    }

    private fun renderSitesSection(container: LinearLayout) {
        val organizationId = (sessionState as? SessionState.Authenticated)?.organizationId
        container.addView(nativeText(sitesStatus, 12, MUTED, false).apply {
            setPadding(0, dp(8), 0, dp(12))
        })
        if (sitesStatus == getString(R.string.sites_unavailable)) {
            organizationId?.let { authenticatedOrganizationId ->
                container.addView(nativeButton(getString(R.string.common_retry)) {
                    loadSitesForOrganization(authenticatedOrganizationId)
                })
            }
        }
        container.addView(nativeButton(getString(R.string.assistant_copy_prompt)) {
            val language = resources.configuration.locales[0]?.language ?: "fr"
            val prompt = GreenTechAssistantImport.prompt(language)
            val clipboard = getSystemService(CLIPBOARD_SERVICE) as ClipboardManager
            clipboard.setPrimaryClip(ClipData.newPlainText("CultureOps GreenTech prompt", prompt))
            Toast.makeText(this, getString(R.string.assistant_prompt_copied), Toast.LENGTH_LONG).show()
        })
        if (organizationId == null) {
            container.addView(nativeText(getString(R.string.login_to_manage), 13, MUTED, false))
            return
        }

        container.addView(nativeButton(getString(R.string.assistant_paste_json)) {
            showAssistantJsonImportDialog(organizationId)
        })

        container.addView(nativeText(getString(R.string.field_notes_intro), 12, MUTED, false).apply {
            setPadding(0, dp(12), 0, dp(4))
        })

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
                        replaceSites(result.value)
                        sitesStatus = getString(R.string.farm_saved)
                    }
                    is ProtectedOperationResult.Failure -> sitesStatus =
                        getString(R.string.farm_save_failed)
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
            container.addView(nativeButton(getString(R.string.field_notes_button)) {
                showFieldNotesDialog(site, organizationId)
            })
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
                                replaceSites(result.value)
                                sitesStatus = getString(R.string.coordinates_saved, site.name)
                                coordinateEditorState.close(site.id)
                            }
                            is ProtectedOperationResult.Failure -> sitesStatus =
                                getString(R.string.coordinates_failed)
                            ProtectedOperationResult.SessionUnavailable -> sitesStatus =
                                getString(R.string.session_restore_coordinates)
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
                    statusView?.text = getString(R.string.signin_network_failed)
                    signInButton?.isEnabled = true
                }
            }
        }
    }

    private fun submitSignOut() {
        signOutButton?.isEnabled = false
        sessionRunner.logout(::handleSessionResult)
    }

    private fun loadSitesForOrganization(organizationId: String) {
        if ((sessionState as? SessionState.Authenticated)?.organizationId != organizationId) return
        siteLoadStartedForOrganization = organizationId
        sitesStatus = getString(R.string.sites_loading)
        showPage()
        sessionRunner.executeAuthenticated(
            operation = { accessToken -> siteReader.list(accessToken, organizationId) },
        ) { protectedResult ->
            if ((sessionState as? SessionState.Authenticated)?.organizationId != organizationId ||
                siteLoadStartedForOrganization != organizationId
            ) return@executeAuthenticated
            when (protectedResult) {
                is ProtectedOperationResult.Success -> {
                    replaceSites(protectedResult.value)
                    sitesStatus = if (sites.isEmpty()) getString(R.string.sites_empty)
                        else getString(R.string.sites_loaded, sites.size)
                }
                is ProtectedOperationResult.Failure -> {
                    siteLoadStartedForOrganization = null
                    sitesStatus = getString(R.string.sites_unavailable)
                }
                ProtectedOperationResult.SessionUnavailable -> {
                    siteLoadStartedForOrganization = null
                    sitesStatus = getString(R.string.sites_read_denied)
                }
            }
            showPage()
        }
    }

    private fun handleSessionResult(result: SessionOperationResult) {
        when (result) {
            is SessionOperationResult.Success -> {
                sessionState = result.state
                val organizationId = (result.state as? SessionState.Authenticated)?.organizationId
                if (organizationId == null) {
                    timelineRequestVersion++
                    satelliteRequestVersion++
                    ndviRequestVersion++
                    fieldNotesRequestVersion++
                    activeEnvironmentalSiteId = null
                    siteLoadStartedForOrganization = null
                    sites = emptyList()
                    sitesStatus = getString(R.string.sites_status_default)
                    weatherLoading = false
                    weatherObservations = emptyList()
                    weatherSelectedSiteId = null
                    weatherStatus = getString(R.string.weather_login_required)
                    satelliteLoading = false
                    satelliteScenes = emptyList()
                    satelliteSelectedSiteId = null
                    satelliteStatus = getString(R.string.satellite_login_required)
                    ndviLoading = false
                    ndviPreview = null
                    ndviStatus = getString(R.string.ndvi_login_required)
                    timelineLoading = false
                    environmentalTimeline = emptyList()
                    timelineStatus = getString(R.string.weather_session_required)
                } else if (siteLoadStartedForOrganization != organizationId) {
                    timelineRequestVersion++
                    satelliteRequestVersion++
                    ndviRequestVersion++
                    fieldNotesRequestVersion++
                    activeEnvironmentalSiteId = null
                    sites = emptyList()
                    sitesStatus = getString(R.string.sites_loading)
                    weatherLoading = false
                    weatherObservations = emptyList()
                    weatherSelectedSiteId = null
                    satelliteLoading = false
                    satelliteScenes = emptyList()
                    satelliteSelectedSiteId = null
                    ndviLoading = false
                    ndviPreview = null
                    timelineLoading = false
                    environmentalTimeline = emptyList()
                    timelineStatus = getString(R.string.weather_session_required)
                    loadSitesForOrganization(organizationId)
                }
                showPage()
            }
            is SessionOperationResult.Failure -> {
                statusView?.text = getString(R.string.session_check_failed)
                signInButton?.isEnabled = true
                signOutButton?.isEnabled = true
            }
        }
    }




    private fun replaceSites(nextSites: List<GreenTechSite>) {
        fieldNotesRequestVersion++
        val previousActiveSite = sites.firstOrNull { it.id == activeEnvironmentalSiteId }
        val nextActiveId = resolveGreenTechActiveSiteId(activeEnvironmentalSiteId, nextSites.map { it.id })
        sites = nextSites
        val nextActiveSite = nextSites.firstOrNull { it.id == nextActiveId }
        if (nextActiveSite == null) {
            if (activeEnvironmentalSiteId != null) {
                timelineRequestVersion++
                satelliteRequestVersion++
                ndviRequestVersion++
                activeEnvironmentalSiteId = null
                weatherSelectedSiteId = null
                satelliteSelectedSiteId = null
                timelineLoading = false
                satelliteLoading = false
                ndviLoading = false
                environmentalTimeline = emptyList()
                weatherObservations = emptyList()
                satelliteScenes = emptyList()
                ndviPreview = null
                timelineStatus = getString(R.string.timeline_empty)
                weatherStatus = getString(R.string.choose_site_weather)
                satelliteStatus = getString(R.string.choose_site_satellite)
                ndviStatus = getString(R.string.choose_acquisition_ndvi)
            }
            return
        }
        val coordinatesChanged = previousActiveSite != null &&
            (previousActiveSite.latitude != nextActiveSite.latitude ||
                previousActiveSite.longitude != nextActiveSite.longitude)
        if (activeEnvironmentalSiteId != nextActiveSite.id || coordinatesChanged) {
            selectEnvironmentalSite(nextActiveSite, force = true)
        } else {
            weatherSelectedSiteId = nextActiveSite.id
            satelliteSelectedSiteId = nextActiveSite.id.takeIf {
                nextActiveSite.latitude != null && nextActiveSite.longitude != null
            }
        }
    }

    private fun selectEnvironmentalSite(site: GreenTechSite, force: Boolean = false) {
        if (!force && !shouldSwitchGreenTechSiteContext(activeEnvironmentalSiteId, site.id)) return
        activeEnvironmentalSiteId = site.id
        weatherSelectedSiteId = site.id
        satelliteSelectedSiteId = site.id.takeIf { site.latitude != null && site.longitude != null }
        timelineRequestVersion++
        satelliteRequestVersion++
        ndviRequestVersion++
        timelineLoading = false
        satelliteLoading = false
        ndviLoading = false
        environmentalTimeline = emptyList()
        weatherObservations = emptyList()
        satelliteScenes = emptyList()
        ndviPreview = null
        timelineStatus = getString(R.string.timeline_empty)
        weatherStatus = if (site.latitude == null || site.longitude == null) {
            getString(R.string.timeline_weather_no_coordinates)
        } else {
            ""
        }
        satelliteStatus = ""
        ndviStatus = ""
    }

    private fun showFieldNotesDialog(site: GreenTechSite, organizationId: String) {
        val requestVersion = ++fieldNotesRequestVersion
        sitesStatus = getString(R.string.field_notes_loading)
        showPage()
        sessionRunner.executeAuthenticated(
            operation = { token -> siteReader.listFieldNotes(token, organizationId, site.id) },
        ) { result ->
            val activeOrganizationId = (sessionState as? SessionState.Authenticated)?.organizationId
            if (!shouldApplyGreenTechFieldNotesResult(
                requestVersion,
                fieldNotesRequestVersion,
                organizationId,
                activeOrganizationId,
                site.id,
                sites.map { it.id },
            )) return@executeAuthenticated
            when (result) {
                is ProtectedOperationResult.Success -> {
                    val notes = result.value
                    sitesStatus = getString(R.string.field_notes_count, notes.size)
                    val categories = listOf("all", "general", "crop", "soil", "water", "weather", "equipment", "other")
                    val categoryLabels = listOf(
                        R.string.field_notes_filter_all,
                        R.string.field_notes_category_general, R.string.field_notes_category_crop,
                        R.string.field_notes_category_soil, R.string.field_notes_category_water,
                        R.string.field_notes_category_weather, R.string.field_notes_category_equipment,
                        R.string.field_notes_category_other,
                    ).map { getString(it) }
                    val origins = listOf("all", "manual", "external_llm")
                    val originLabels = listOf(
                        R.string.field_notes_filter_all,
                        R.string.field_notes_filter_manual,
                        R.string.field_notes_filter_external,
                    ).map { getString(it) }
                    val form = LinearLayout(this).apply {
                        orientation = LinearLayout.VERTICAL
                        setPadding(dp(20), dp(8), dp(20), dp(4))
                    }
                    form.addView(nativeText(getString(R.string.field_notes_filter_category), 13, MUTED, false))
                    val categorySelector = Spinner(this).apply {
                        adapter = ArrayAdapter(
                            this@MainActivity, android.R.layout.simple_spinner_dropdown_item, categoryLabels,
                        )
                    }
                    form.addView(categorySelector)
                    form.addView(nativeText(getString(R.string.field_notes_filter_origin), 13, MUTED, false))
                    val originSelector = Spinner(this).apply {
                        adapter = ArrayAdapter(
                            this@MainActivity, android.R.layout.simple_spinner_dropdown_item, originLabels,
                        )
                    }
                    form.addView(originSelector)
                    val list = LinearLayout(this).apply {
                        orientation = LinearLayout.VERTICAL
                        setPadding(0, dp(12), 0, dp(8))
                    }
                    form.addView(list)
                    fun renderFilteredNotes() {
                        val visible = filterGreenTechFieldNotes(
                            notes,
                            categories.getOrElse(categorySelector.selectedItemPosition) { "all" },
                            origins.getOrElse(originSelector.selectedItemPosition) { "all" },
                        )
                        list.removeAllViews()
                        if (visible.isEmpty()) {
                            list.addView(nativeText(getString(R.string.field_notes_filtered_empty), 13, MUTED, false))
                            return
                        }
                        visible.forEach { note ->
                            val category = when (note.category) {
                                "crop" -> getString(R.string.field_notes_category_crop)
                                "soil" -> getString(R.string.field_notes_category_soil)
                                "water" -> getString(R.string.field_notes_category_water)
                                "weather" -> getString(R.string.field_notes_category_weather)
                                "equipment" -> getString(R.string.field_notes_category_equipment)
                                "other" -> getString(R.string.field_notes_category_other)
                                else -> getString(R.string.field_notes_category_general)
                            }
                            val origin = if (note.inputMethod == "external_llm")
                                getString(R.string.field_notes_origin_external)
                            else getString(R.string.field_notes_origin_manual)
                            val entry = LinearLayout(this).apply {
                                orientation = LinearLayout.VERTICAL
                                setPadding(dp(14), dp(12), dp(14), dp(12))
                                setBackgroundColor(Color.rgb(24, 34, 32))
                                layoutParams = LinearLayout.LayoutParams(
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                    ViewGroup.LayoutParams.WRAP_CONTENT,
                                ).apply { bottomMargin = dp(9) }
                            }
                            entry.addView(nativeText(note.title, 14, IVORY, true))
                            entry.addView(nativeText(note.description, 12, MUTED, false).apply {
                                setPadding(0, dp(7), 0, dp(9))
                            })
                            entry.addView(nativeText(
                                "$category  ·  ${note.observedAt?.substringBefore('T') ?: "—"}",
                                10,
                                COPPER,
                                true,
                            ))
                            entry.addView(nativeText(origin, 10, MUTED, false).apply {
                                setPadding(0, dp(4), 0, 0)
                            })
                            list.addView(entry)
                        }
                    }
                    categorySelector.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
                        override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
                        override fun onItemSelected(
                            parent: android.widget.AdapterView<*>?, view: android.view.View?, position: Int, id: Long,
                        ) = renderFilteredNotes()
                    }
                    originSelector.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
                        override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
                        override fun onItemSelected(
                            parent: android.widget.AdapterView<*>?, view: android.view.View?, position: Int, id: Long,
                        ) = renderFilteredNotes()
                    }
                    renderFilteredNotes()
                    val journalScroll = ScrollView(this).apply {
                        isFillViewport = true
                        addView(form)
                    }
                    AlertDialog.Builder(this)
                        .setTitle(getString(R.string.field_notes_title, site.name))
                        .setView(journalScroll)
                        .setNeutralButton(getString(R.string.field_notes_add)) { _, _ ->
                            showCreateFieldNoteDialog(site, organizationId)
                        }
                        .setPositiveButton(android.R.string.ok, null)
                        .show()
                }
                is ProtectedOperationResult.Failure -> {
                    sitesStatus = getString(R.string.field_notes_error)
                    AlertDialog.Builder(this)
                        .setTitle(getString(R.string.field_notes_title, site.name))
                        .setMessage(sitesStatus)
                        .setNegativeButton(android.R.string.cancel, null)
                        .setPositiveButton(getString(R.string.common_retry)) { _, _ ->
                            showFieldNotesDialog(site, organizationId)
                        }
                        .show()
                }
                ProtectedOperationResult.SessionUnavailable -> {
                    sitesStatus = getString(R.string.session_restore)
                }
            }
            showPage()
        }
    }

    private fun showCreateFieldNoteDialog(site: GreenTechSite, organizationId: String) {
        val form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(8), dp(20), dp(4))
        }
        val titleInput = nativeField(getString(R.string.field_notes_title_hint))
        val descriptionInput = nativeField(getString(R.string.field_notes_description_hint)).apply {
            setSingleLine(false)
            minLines = 4
            maxLines = 6
            gravity = android.view.Gravity.TOP or android.view.Gravity.START
        }
        val categories = listOf("general", "crop", "soil", "water", "weather", "equipment", "other")
        val categoryLabels = listOf(
            R.string.field_notes_category_general, R.string.field_notes_category_crop,
            R.string.field_notes_category_soil, R.string.field_notes_category_water,
            R.string.field_notes_category_weather, R.string.field_notes_category_equipment,
            R.string.field_notes_category_other,
        ).map { getString(it) }
        val categorySelector = Spinner(this).apply {
            adapter = ArrayAdapter(
                this@MainActivity,
                android.R.layout.simple_spinner_dropdown_item,
                categoryLabels,
            )
        }
        var observedDate: String? = null
        val dateSelector = TextView(this).apply {
            text = getString(R.string.field_notes_date_hint)
            textSize = 14f
            setPadding(dp(12), dp(14), dp(12), dp(14))
            setTextColor(Color.WHITE)
            setBackgroundResource(android.R.drawable.edit_text)
            setOnClickListener {
                val initial = observedDate?.let { runCatching { LocalDate.parse(it) }.getOrNull() }
                    ?: LocalDate.now()
                DatePickerDialog(
                    this@MainActivity,
                    { _, year, month, day ->
                        observedDate = LocalDate.of(year, month + 1, day).toString()
                        text = observedDate
                    },
                    initial.year,
                    initial.monthValue - 1,
                    initial.dayOfMonth,
                ).show()
            }
        }
        form.addView(titleInput)
        form.addView(categorySelector)
        form.addView(dateSelector)
        form.addView(descriptionInput)
        val dialog = AlertDialog.Builder(this)
            .setTitle(getString(R.string.field_notes_add_title))
            .setView(form)
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(getString(R.string.field_notes_save), null)
            .create()
        dialog.setOnShowListener {
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
                val title = titleInput.text.toString().trim()
                val description = descriptionInput.text.toString().trim()
                if (title.isBlank() || description.isBlank()) {
                    titleInput.error = if (title.isBlank()) getString(R.string.field_notes_required) else null
                    descriptionInput.error = if (description.isBlank()) getString(R.string.field_notes_required) else null
                    return@setOnClickListener
                }
                dialog.dismiss()
                sitesStatus = getString(R.string.field_notes_loading)
                showPage()
                sessionRunner.executeAuthenticated(
                    operation = { token ->
                        siteReader.createFieldNote(
                            token, organizationId, site.id, title, description,
                            categories.getOrElse(categorySelector.selectedItemPosition) { "general" },
                            observedDate,
                            inputMethod = "manual",
                        )
                        siteReader.listFieldNotes(token, organizationId, site.id)
                    },
                ) { result ->
                    when (result) {
                        is ProtectedOperationResult.Success -> {
                            sitesStatus = getString(R.string.field_notes_saved)
                            val summary = result.value.take(8).joinToString("\n\n") { note ->
                                val category = when (note.category) {
                                    "crop" -> getString(R.string.field_notes_category_crop)
                                    "soil" -> getString(R.string.field_notes_category_soil)
                                    "water" -> getString(R.string.field_notes_category_water)
                                    "weather" -> getString(R.string.field_notes_category_weather)
                                    "equipment" -> getString(R.string.field_notes_category_equipment)
                                    "other" -> getString(R.string.field_notes_category_other)
                                    else -> getString(R.string.field_notes_category_general)
                                }
                                val origin = if (note.inputMethod == "external_llm")
                                    getString(R.string.field_notes_origin_external)
                                else getString(R.string.field_notes_origin_manual)
                                "${note.title} · $category · $origin\n${note.description}\n${note.observedAt?.substringBefore('T') ?: "—"}"
                            }.ifBlank { getString(R.string.field_notes_empty) }
                            AlertDialog.Builder(this)
                                .setTitle(getString(R.string.field_notes_title, site.name))
                                .setMessage(summary)
                                .setPositiveButton(android.R.string.ok, null)
                                .show()
                        }
                        is ProtectedOperationResult.Failure -> sitesStatus = getString(R.string.field_notes_error)
                        ProtectedOperationResult.SessionUnavailable -> sitesStatus = getString(R.string.session_restore)
                    }
                    showPage()
                }
            }
        }
        dialog.show()
    }

private data class AssistantImportBatch(
        val sites: List<GreenTechSite>,
        val imported: Int,
        val failed: Int,
        val importedNotes: Int,
    )

    private fun showAssistantJsonImportDialog(organizationId: String) {
        val jsonInput = nativeField(getString(R.string.assistant_json_hint)).apply {
            setSingleLine(false)
            minLines = 7
            maxLines = 12
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            gravity = android.view.Gravity.TOP or android.view.Gravity.START
        }
        val dialog = AlertDialog.Builder(this)
            .setTitle(getString(R.string.assistant_json_title))
            .setView(jsonInput)
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(getString(R.string.assistant_review_title), null)
            .create()
        dialog.setOnShowListener {
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
                val importDraft = runCatching { GreenTechAssistantImport.parse(jsonInput.text.toString()) }
                    .getOrElse {
                        jsonInput.error = getString(R.string.assistant_import_invalid)
                        return@setOnClickListener
                    }
                val referenceIssues = GreenTechAssistantImport.validateReferences(
                    importDraft, sites.map { it.code to it.name },
                )
                if (referenceIssues.isNotEmpty()) {
                    jsonInput.error = referenceIssues.joinToString(" · ") { issue ->
                        when (issue.type) {
                            "site_code_collision" -> "Code de site déjà utilisé par un autre site : ${issue.code}"
                            else -> "Site introuvable pour cette note de terrain : ${issue.code}"
                        }
                    }
                    return@setOnClickListener
                }
                dialog.dismiss()
                val summary = importDraft.sites.joinToString("\n\n") { draft ->
                    val coordinates = if (draft.latitude != null && draft.longitude != null)
                        "\n${draft.latitude}, ${draft.longitude}" else ""
                    val details = draft.metadata.entries.joinToString(" · ") { "${it.key}: ${it.value}" }
                    val typeLabel = when (draft.locationType) {
                        "farm" -> getString(R.string.type_farm)
                        "greenhouse" -> getString(R.string.type_greenhouse)
                        "plot" -> getString(R.string.type_plot)
                        "monitoring" -> getString(R.string.type_monitoring)
                        else -> getString(R.string.type_other)
                    }
                    "${draft.name} · ${draft.code} · $typeLabel${coordinates}" +
                        if (details.isNotBlank()) "\n$details" else ""
                }
                val notesSummary = importDraft.fieldNotes.joinToString("\n") { note ->
                    "${note.title} · ${note.siteCode} · ${note.description}"
                }
                val reviewSummary = summary +
                    (if (notesSummary.isNotBlank()) "\n\n$notesSummary" else "") +
                    "\n\n" + getString(R.string.assistant_valid, importDraft.sites.size) +
                    "\n" + getString(R.string.assistant_import_review)
                AlertDialog.Builder(this)
                    .setTitle(getString(R.string.assistant_review_title))
                    .setMessage(reviewSummary)
                    .setNegativeButton(android.R.string.cancel, null)
                    .setPositiveButton(getString(R.string.assistant_import_confirm)) { _, _ ->
                        sitesStatus = getString(R.string.assistant_importing)
                        showPage()
                        sessionRunner.executeAuthenticated(
                            operation = { token ->
                                var imported = 0
                                var importedNotes = 0
                                var failed = 0
                                val currentSites = siteReader.list(token, organizationId)
                                val currentReferences = GreenTechAssistantImport.validateReferences(
                                    importDraft, currentSites.map { it.code to it.name },
                                )
                                require(currentReferences.isEmpty()) {
                                    "Les sites ont changé depuis la prévisualisation. Vérifiez à nouveau les codes de site."
                                }
                                val locationsByCode = currentSites
                                    .associateBy { it.code.lowercase() }.toMutableMap()
                                importDraft.sites.forEach { draft ->
                                    val key = draft.code.lowercase()
                                    val existing = locationsByCode[key]
                                    if (existing != null) {
                                        if (!existing.name.equals(draft.name, ignoreCase = true)) { locationsByCode.remove(key); failed++ }
                                    } else {
                                        try {
                                            val created = siteReader.create(
                                                token, organizationId, draft.code, draft.name, draft.locationType,
                                                draft.latitude, draft.longitude, JSONObject(draft.metadata),
                                            )
                                            locationsByCode[key] = created
                                            imported++
                                        } catch (_: Exception) {
                                            failed++
                                        }
                                    }
                                }
                                importDraft.fieldNotes.forEach { note ->
                                    val location = locationsByCode[note.siteCode.lowercase()]
                                    if (location == null) {
                                        failed++
                                    } else {
                                        try {
                                            siteReader.createFieldNote(
                                                token, organizationId, location.id, note.title, note.description,
                                                note.category, note.observedAt, "external_llm",
                                            )
                                            importedNotes++
                                        } catch (_: Exception) {
                                            failed++
                                        }
                                    }
                                }
                                AssistantImportBatch(
                                    siteReader.list(token, organizationId), imported, failed, importedNotes,
                                )
                            },
                        ) { result ->
                            when (result) {
                                is ProtectedOperationResult.Success -> {
                                    replaceSites(result.value.sites)
                                    sitesStatus = getString(
                                        R.string.assistant_import_result,
                                        result.value.imported,
                                        result.value.failed,
                                    ) + " · " + getString(R.string.assistant_import_notes_result, result.value.importedNotes)
                                }
                                is ProtectedOperationResult.Failure -> sitesStatus = getString(R.string.farm_save_failed)
                                ProtectedOperationResult.SessionUnavailable -> sitesStatus = getString(R.string.session_restore)
                            }
                            showPage()
                        }
                    }
                    .show()
            }
        }
        dialog.show()
    }

    private fun renderSatelliteSection(container: LinearLayout) {
        container.addView(nativeText(
            getString(R.string.satellite_heading),
            10,
            accentColor,
            true,
        ))
        val mappedSites = sites.filter { it.latitude != null && it.longitude != null }
        if (mappedSites.isEmpty()) {
            container.addView(nativeText(
                getString(R.string.satellite_no_sites),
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
            val preferred = activeEnvironmentalSiteId ?: satelliteSelectedSiteId
            val selected = mappedSites.indexOfFirst { it.id == preferred }
            setSelection(if (selected >= 0) selected else 0)
        }
        var initialSelectionPending = true
        val initialSelectedPosition = selector.selectedItemPosition
        selector.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: android.widget.AdapterView<*>?, view: android.view.View?, position: Int, id: Long) {
                if (initialSelectionPending && position == initialSelectedPosition) {
                    initialSelectionPending = false
                    return
                }
                initialSelectionPending = false
                val site = mappedSites.getOrNull(position) ?: return
                if (shouldSwitchGreenTechSiteContext(activeEnvironmentalSiteId, site.id)) {
                    selectEnvironmentalSite(site)
                    showPage()
                }
            }
            override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
        }
        container.addView(selector)
        container.addView(nativeText(satelliteStatus, 12, MUTED, false).apply {
            setPadding(0, dp(12), 0, dp(10))
        })
        val searchButton = nativeButton(getString(R.string.satellite_search_90)) {
            val site = mappedSites.getOrNull(selector.selectedItemPosition) ?: return@nativeButton
            selectEnvironmentalSite(site)
            val requestVersion = ++satelliteRequestVersion
            ndviRequestVersion++
            satelliteSelectedSiteId = site.id
            val end = LocalDate.now(ZoneOffset.UTC).minusDays(1)
            val start = end.minusDays(89)
            satelliteLoading = true
            satelliteStatus = getString(R.string.satellite_searching)
            satelliteScenes = emptyList()
            ndviPreview = null
            ndviStatus = getString(R.string.choose_acquisition_ndvi)
            showPage()
            sessionRunner.executeAuthenticated(
                operation = { token ->
                    satelliteReader.search(token, site.id, start.toString(), end.toString(), 80.0, 10)
                },
            ) { result ->
                if (requestVersion != satelliteRequestVersion) return@executeAuthenticated
                satelliteLoading = false
                when (result) {
                    is ProtectedOperationResult.Success -> {
                        satelliteScenes = result.value
                        satelliteStatus = if (satelliteScenes.isEmpty()) {
                            getString(R.string.satellite_none)
                        } else {
                            getString(R.string.satellite_scene_summary, satelliteScenes.size, start, end)
                        }
                    }
                    is ProtectedOperationResult.Failure -> {
                        satelliteStatus = getString(R.string.satellite_unavailable)
                    }
                    ProtectedOperationResult.SessionUnavailable -> {
                        satelliteStatus = getString(R.string.satellite_session_required)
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
                getString(R.string.cloud_percent, it)
            } ?: getString(R.string.cloud_unknown)
            container.addView(nativeText(
                "${scene.platform}  ·  $date  ·  $cloud",
                13,
                IVORY,
                true,
            ).apply { setPadding(0, dp(12), 0, dp(6)) })
            container.addView(nativeText(scene.id, 9, MUTED, false))
            if (isTrustedCopernicusBrowserUrl(scene.browserUrl)) {
                container.addView(nativeButton(getString(R.string.open_copernicus)) {
                    startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(scene.browserUrl)))
                })
            }
            val previewButton = nativeButton(getString(R.string.calculate_ndvi)) {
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
                "${getString(R.string.ndvi_mean)}  $mean  ·  ${getString(R.string.valid_pixels)}  $valid  ·  ${getString(R.string.scene_clouds)}  $cloud  ·  SCL  ${if (preview.cloudMaskApplied) getString(R.string.scl_applied) else getString(R.string.scl_unavailable)}",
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
            getString(R.string.ndvi_context),
            11,
            MUTED,
            false,
        ).apply { setPadding(0, dp(18), 0, 0) })
    }


    private fun loadNdviPreview(locationId: String, date: String) {
        val requestVersion = ++ndviRequestVersion
        ndviLoading = true
        ndviPreview = null
        ndviStatus = getString(R.string.ndvi_calculating, date)
        showPage()
        sessionRunner.executeAuthenticated(
            operation = { token -> satelliteReader.previewNdvi(token, locationId, date) },
        ) { result ->
            if (requestVersion != ndviRequestVersion) return@executeAuthenticated
            ndviLoading = false
            when (result) {
                is ProtectedOperationResult.Success -> {
                    ndviPreview = result.value
                    ndviStatus = getString(R.string.ndvi_ready)
                }
                is ProtectedOperationResult.Failure -> {
                    ndviStatus = getString(R.string.ndvi_failed)
                }
                ProtectedOperationResult.SessionUnavailable -> {
                    ndviStatus = "Une session validée est requise pour calculer le NDVI."
                }
            }
            showPage()
        }
    }

    private fun renderWeatherSection(container: LinearLayout) {
        container.addView(nativeText(getString(R.string.weather_heading), 10, accentColor, true))
        container.addView(nativeText(getString(R.string.weather_provenance_hint), 11, MUTED, false).apply {
            setPadding(0, dp(6), 0, dp(12))
        })
        if (sites.isEmpty()) {
            container.addView(nativeText(getString(R.string.weather_no_sites), 13, MUTED, false))
            return
        }
        val selector = Spinner(this).apply {
            adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_dropdown_item, sites.map { "${it.name} · ${it.code}" })
            val preferred = activeEnvironmentalSiteId ?: weatherSelectedSiteId
            val selected = sites.indexOfFirst { it.id == preferred }
            setSelection(if (selected >= 0) selected else 0)
        }
        var initialSelectionPending = true
        val initialSelectedPosition = selector.selectedItemPosition
        selector.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: android.widget.AdapterView<*>?, view: android.view.View?, position: Int, id: Long) {
                if (initialSelectionPending && position == initialSelectedPosition) {
                    initialSelectionPending = false
                    return
                }
                initialSelectionPending = false
                val site = sites.getOrNull(position) ?: return
                if (shouldSwitchGreenTechSiteContext(activeEnvironmentalSiteId, site.id)) {
                    selectEnvironmentalSite(site)
                    showPage()
                }
            }
            override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
        }
        container.addView(selector)
        container.addView(nativeText(getString(R.string.timeline_intro), 11, MUTED, false).apply {
            setPadding(0, dp(12), 0, dp(8))
        })
        container.addView(nativeText(timelineStatus, 12, MUTED, false))
        container.addView(nativeButton(getString(R.string.timeline_load)) {
            val site = sites.getOrNull(selector.selectedItemPosition) ?: return@nativeButton
            selectEnvironmentalSite(site)
            val requestVersion = ++timelineRequestVersion
            weatherSelectedSiteId = site.id
            timelineLoading = true
            timelineStatus = getString(R.string.timeline_loading)
            environmentalTimeline = emptyList()
            weatherObservations = emptyList()
            weatherStatus = if (site.latitude != null && site.longitude != null)
                getString(R.string.weather_refreshing) else getString(R.string.timeline_weather_no_coordinates)
            showPage()
            val endDate = LocalDate.now(ZoneOffset.UTC).minusDays(1)
            val startDate = endDate.minusDays(29)
            val organizationId = (sessionState as? SessionState.Authenticated)?.organizationId
                ?: return@nativeButton
            sessionRunner.executeAuthenticated(
                operation = { token ->
                    val notes: Result<List<GreenTechFieldNote>> =
                        runCatching { siteReader.listFieldNotes(token, organizationId, site.id) }
                    val weather: Result<List<GreenTechWeatherObservation>> =
                        if (site.latitude != null && site.longitude != null) {
                            runCatching { weatherReader.load(token, site.id, startDate.toString(), endDate.toString()) }
                        } else {
                            Result.success(emptyList())
                        }
                    Pair(notes, weather)
                },
            ) { result ->
                if (requestVersion != timelineRequestVersion) return@executeAuthenticated
                timelineLoading = false
                when (result) {
                    is ProtectedOperationResult.Success -> {
                        val notesResult = result.value.first
                        val weatherResult = result.value.second
                        val notes = notesResult.getOrDefault(emptyList())
                        val weather = weatherResult.getOrDefault(emptyList())
                        environmentalTimeline = buildGreenTechEnvironmentalTimeline(
                            notes,
                            weather,
                            satelliteScenes.takeIf { satelliteSelectedSiteId == site.id }.orEmpty(),
                        )
                        weatherObservations = weather
                        timelineStatus = if (notesResult.isFailure || weatherResult.isFailure)
                            getString(R.string.timeline_partial)
                        else getString(R.string.timeline_count, environmentalTimeline.size)
                        weatherStatus = when {
                            weatherResult.isFailure -> getString(R.string.weather_unavailable)
                            site.latitude == null || site.longitude == null -> getString(R.string.timeline_weather_no_coordinates)
                            else -> getString(R.string.weather_summary, weather.size, startDate, endDate)
                        }
                    }
                    is ProtectedOperationResult.Failure -> {
                        timelineStatus = getString(R.string.timeline_failed)
                        weatherStatus = getString(R.string.weather_unavailable)
                    }
                    ProtectedOperationResult.SessionUnavailable -> {
                        timelineStatus = getString(R.string.weather_session_required)
                        weatherStatus = getString(R.string.weather_session_required)
                    }
                }
                showPage()
            }
        }.apply { isEnabled = !timelineLoading })
        container.addView(nativeText(weatherStatus, 11, MUTED, false).apply {
            setPadding(0, dp(8), 0, dp(10))
        })
        container.addView(nativeText(getString(R.string.timeline_title), 11, accentColor, true).apply {
            setPadding(0, dp(16), 0, dp(8))
        })
        if (environmentalTimeline.isEmpty()) {
            container.addView(nativeText(getString(R.string.timeline_empty), 12, MUTED, false))
        } else {
            environmentalTimeline.forEach { entry ->
                val card = LinearLayout(this).apply {
                    orientation = LinearLayout.VERTICAL
                    setPadding(dp(12), dp(10), dp(12), dp(10))
                    setBackgroundColor(Color.parseColor("#202B2B2B"))
                }
                val timestamp = if (entry.dateBasis == "acquisition_date") {
                    entry.timestamp.substringBefore('T')
                } else {
                    runCatching { Instant.parse(entry.timestamp).toString().replace("T", " ").removeSuffix("Z") + " UTC" }
                        .getOrDefault(entry.timestamp)
                }
                card.addView(nativeText(timestamp, 10, MUTED, true))
                if (entry.dateBasis == "acquisition_date") {
                    card.addView(nativeText(getString(R.string.timeline_acquisition_date_only), 10, MUTED, false))
                }
                val provenance = when (entry.provenance) {
                    GreenTechTimelineProvenance.USER_REPORT_MANUAL -> getString(R.string.timeline_manual)
                    GreenTechTimelineProvenance.USER_REPORT_EXTERNAL_ASSISTANT -> getString(R.string.timeline_external)
                    GreenTechTimelineProvenance.GRIDDED_ESTIMATE -> getString(R.string.timeline_weather_source)
                    GreenTechTimelineProvenance.SATELLITE_CATALOGUE_RESULT -> getString(R.string.timeline_satellite_source)
                }
                card.addView(nativeText(provenance, 10, accentColor, true).apply { setPadding(0, dp(4), 0, dp(5)) })
                card.addView(nativeText(entry.title, 13, IVORY, true))
                if (entry.type == "field_note") {
                    if (entry.description.isNotBlank()) card.addView(nativeText(entry.description, 12, MUTED, false))
                    if (entry.dateBasis == "recorded_at") {
                        card.addView(nativeText(getString(R.string.timeline_recorded_date), 10, MUTED, false))
                    }
                } else if (entry.type == "weather") {
                    val value = entry.value?.let { String.format(java.util.Locale.getDefault(), "%.2f", it) } ?: "—"
                    val resolution = entry.spatialResolutionMeters?.let { getString(R.string.spatial_resolution, (it / 1000).toInt()) }.orEmpty()
                    card.addView(nativeText("$value ${entry.unit.orEmpty()}$resolution", 13, IVORY, true))
                    card.addView(nativeText("${entry.provider} · ${entry.dataset} · ${entry.quality.orEmpty()}", 10, MUTED, false))
                } else {
                    card.addView(nativeText(entry.description, 10, IVORY, false))
                    entry.value?.let { cloud ->
                        card.addView(nativeText(getString(R.string.cloud_percent, cloud), 12, IVORY, true))
                    }
                    card.addView(nativeText(getString(R.string.timeline_satellite_not_persisted), 10, MUTED, false))
                    entry.sourceUrl?.let { sourceUrl ->
                        card.addView(nativeButton(getString(R.string.timeline_open_scene)) {
                            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(sourceUrl)))
                        })
                    }
                }
                container.addView(card, LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                ).apply { bottomMargin = dp(8) })
            }
        }
    }

    private fun sectionTitle(title: String): String = when (title) {
        "Sites" -> getString(R.string.section_sites)
        "Capteurs" -> getString(R.string.section_sensors)
        "Environnement" -> getString(R.string.section_environment)
        "Satellite" -> getString(R.string.section_satellite)
        "Veille" -> getString(R.string.section_watch)
        else -> title
    }

    private fun sectionDescription(title: String): String = when (title) {
        "Capteurs" -> getString(R.string.section_capteurs)
        "Environnement" -> getString(R.string.section_environment_desc)
        "Satellite" -> getString(R.string.section_satellite_desc)
        "Veille" -> getString(R.string.section_watch_desc)
        else -> when (title) {
            "Sites" -> getString(R.string.section_sites_desc)
            else -> title
        }
    }

    private fun siteLine(site: GreenTechSite): String {
        val coordinates = if (site.latitude != null && site.longitude != null)
            "${"%.5f".format(site.latitude)}, ${"%.5f".format(site.longitude)}" else getString(R.string.coordinates_missing)
        return "${site.name}  ·  ${site.code}  ·  $coordinates"
    }

    private fun sessionDescription(state: SessionState): String = when (state) {
        is SessionState.Authenticated -> getString(R.string.session_authenticated)
        SessionState.SignedOut -> getString(R.string.session_signed_out)
        SessionState.Offline -> getString(R.string.session_offline)
        SessionState.ReauthenticationRequired -> getString(R.string.session_reauth)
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
