package com.balabs.cultureops.mycology

import android.graphics.Color
import com.balabs.cultureops.shared.ProductShellActivity

class MainActivity : ProductShellActivity() {
    override val productName = "CultureOps Mycology"
    override val domainName = "Mycology"
    override val productCode = 1
    override val accentColor = Color.parseColor("#C18458")
    override val productDescription = "Gérer les souches, les cultures, les substrats et les récoltes."
}
