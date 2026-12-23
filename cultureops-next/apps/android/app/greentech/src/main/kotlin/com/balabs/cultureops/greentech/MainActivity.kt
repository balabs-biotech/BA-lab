package com.balabs.cultureops.greentech

import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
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
    private var sitesStatus = "Connexion requise pour consulter les sites."
    private var siteLoadStartedForOrganization: String? = null

    override fun renderProductHome(container: LinearLayout): Boolean {
        container.addView(nativeText("BA LABS  /  CULTUREOPS NEXT", 11, COPPER, true))
        container.addView(nativeText("GreenTech", 32, IVORY, true).apply {
            setPadding(0, dp(18), 0, dp(6))
        })
        container.addView(nativeText("SITES AGRICOLES  ·  CLIMAT  ·  TÉLÉDÉTECTION", 10, accentColor, true))
        container.addView(nativeText(if (rustRuntimeReady()) "MOTEUR RUST  /  CONNECTÉ" else "MOTEUR RUST  /  INDISPONIBLE", 10, if (rustRuntimeReady()) COPPER else MUTED, true).apply { setPadding(0, dp(16), 0, dp(4)) })
        container.addView(nativeText(if (localStoreReady()) "STOCKAGE SQLITE  /  PRÊT" else "STOCKAGE SQLITE  /  INDISPONIBLE", 10, if (localStoreReady()) COPPER else MUTED, true))
        container.addView(nativeText(
            "Un espace de travail autonome, relié au moteur Rust partagé et aux services environnementaux.",
            14,
            MUTED,
            false,
        ).apply { setPadding(0, dp(18), 0, dp(22)) })

        statusView = nativeText(sessionDescription(sessionState), 12, accentColor, true)
        container.addView(statusView)

        emailInput = nativeField("Adresse e-mail").apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
            visibility = if (sessionState is SessionState.Authenticated) View.GONE else View.VISIBLE
        }
        passwordInput = nativeField("Mot de passe").apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            visibility = if (sessionState is SessionState.Authenticated) View.GONE else View.VISIBLE
        }
        container.addView(emailInput)
        container.addView(passwordInput)

        signInButton = nativeButton("Se connecter") { submitSignIn() }.apply {
            visibility = if (sessionState is SessionState.Authenticated) View.GONE else View.VISIBLE
        }
        signOutButton = nativeButton("Se déconnecter") { submitSignOut() }.apply {
            visibility = if (sessionState is SessionState.Authenticated) View.VISIBLE else View.GONE
        }
        container.addView(signInButton)
        container.addView(signOutButton)

        container.addView(nativeText("SITES & PARCELLES", 11, accentColor, true).apply {
            setPadding(0, dp(26), 0, dp(8))
        })
        container.addView(nativeText(sitesStatus, 12, MUTED, false))
        sites.forEach { site ->
            container.addView(nativeText(siteLine(site), 13, IVORY, false).apply {
                setPadding(0, dp(8), 0, dp(8))
            })
        }

        container.addView(nativeText("ESPACES MÉTIER", 11, accentColor, true).apply {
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
            "Sites" -> {
                container.addView(nativeText(sitesStatus, 12, MUTED, false))
                sites.forEach { site ->
                    container.addView(nativeText(siteLine(site), 14, IVORY, false).apply {
                        setPadding(0, dp(10), 0, dp(10))
                    })
                }
            }
            "Environnement" -> container.addView(nativeText(
                "NASA POWER : séries quotidiennes, unités, résolution et provenance. Les données restent distinctes des mesures de capteurs.",
                13,
                MUTED,
                false,
            ))
            "Satellite" -> container.addView(nativeText(
                "Sentinel-2 L2A : catalogue des acquisitions, couverture nuageuse et calcul NDVI à la demande.",
                13,
                MUTED,
                false,
            ))
            else -> container.addView(nativeText(
                "Ce volet sera activé par son adaptateur GreenTech dédié.",
                13,
                MUTED,
                false,
            ))
        }
        return true
    }

    private fun submitSignIn() {
        val email = emailInput?.text?.toString().orEmpty().trim()
        val password = passwordInput?.text?.toString().orEmpty()
        if (email.isBlank() || password.isBlank()) {
            statusView?.text = "Renseignez votre adresse e-mail et votre mot de passe."
            return
        }
        signInButton?.isEnabled = false
        statusView?.text = "Connexion Supabase en cours…"
        worker.execute {
            when (val result = passwordClient.signIn(email, password)) {
                is PasswordSignInResult.Success -> sessionRunner.establish(result.tokens, ::handleSessionResult)
                PasswordSignInResult.Rejected -> callbackExecutor.execute {
                    statusView?.text = "Connexion refusée. Vérifiez vos identifiants."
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
                    sitesStatus = "Connexion requise pour consulter les sites."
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
