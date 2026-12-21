package com.balabs.cultureops.mycology

import android.graphics.Color
import com.balabs.cultureops.shared.ProductShellActivity
import com.balabs.cultureops.shared.ProductSection

class MainActivity : ProductShellActivity() {
    override val productName = "CultureOps Mycology"
    override val domainName = "Mycology"
    override val productCode = 1
    override val accentColor = Color.parseColor("#C18458")
    override val productDescription = "Gérer les souches, les cultures, les substrats et les récoltes."
    override val sections = listOf(
        ProductSection("Souches", "Catalogue des souches et références biologiques."),
        ProductSection("Cultures", "Suivi des cultures et de leur cycle de vie."),
        ProductSection("Substrats", "Suivi des substrats et des matières utilisées."),
        ProductSection("Récoltes", "Enregistrement des récoltes et rendements."),
    )
}
