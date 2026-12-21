package com.balabs.cultureops.greentech

import android.graphics.Color
import com.balabs.cultureops.shared.ProductShellActivity

class MainActivity : ProductShellActivity() {
    override val productName = "CultureOps GreenTech"
    override val domainName = "GreenTech"
    override val productCode = 3
    override val accentColor = Color.parseColor("#83A9BB")
    override val productDescription = "Relier les sites, observations terrain, données satellites et veille."
}
