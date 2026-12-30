package com.balabs.cultureops.laboratory

import android.graphics.Color
import com.balabs.cultureops.shared.ProductShellActivity
import com.balabs.cultureops.shared.ProductSection

class MainActivity : ProductShellActivity() {
    override val productName = "CultureOps Laboratory"
    override val domainName = "Laboratory"
    override val productCode = 2
    override val localDatabaseFileName = "cultureops-laboratory.sqlite"
    override val accentColor = Color.parseColor("#BCA36B")
    override val productDescription = "Structurer les protocoles, expériences, échantillons et mesures."
    override val sections = listOf(
        ProductSection("Protocoles", "Référentiels et versions des protocoles."),
        ProductSection("Expériences", "Organisation des expériences et unités expérimentales."),
        ProductSection("Échantillons et mesures", "Suivi des échantillons et de leurs mesures."),
        ProductSection("Stocks et production", "Lots, mouvements et opérations de production."),
        ProductSection("Équipements", "Inventaire, utilisation et échéances de maintenance."),
    )
}
