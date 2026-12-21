package com.balabs.cultureops.laboratory

import android.graphics.Color
import com.balabs.cultureops.shared.ProductShellActivity

class MainActivity : ProductShellActivity() {
    override val productName = "CultureOps Laboratory"
    override val domainName = "Laboratory"
    override val productCode = 2
    override val accentColor = Color.parseColor("#BCA36B")
    override val productDescription = "Structurer les protocoles, expériences, échantillons et mesures."
}
