package com.balabs.cultureops.greentech

import android.graphics.Color
import com.balabs.cultureops.shared.AndroidSupabaseSessionFactory
import com.balabs.cultureops.shared.ProductSection
import com.balabs.cultureops.shared.ProductShellActivity
import com.balabs.cultureops.shared.SupabaseSessionOperationRunner
import java.util.concurrent.Executor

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

    /** Creates the GreenTech-only session pipeline using this app's public Supabase configuration. */
    internal fun createSessionOperations(
        worker: Executor,
        callbackExecutor: Executor,
    ): SupabaseSessionOperationRunner = AndroidSupabaseSessionFactory.create(
        context = applicationContext,
        projectUrl = BuildConfig.SUPABASE_URL,
        publishableKey = BuildConfig.SUPABASE_PUBLISHABLE_KEY,
        worker = worker,
        callbackExecutor = callbackExecutor,
    )
}
