package com.balabs.cultureops.shared

import android.app.Activity
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.view.Gravity
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/**
 * Minimal native shell shared by the three separately installed CultureOps products.
 * Domain-specific screens are deliberately supplied by each product module.
 */
abstract class ProductShellActivity : Activity() {
    protected abstract val productName: String
    protected abstract val domainName: String
    protected abstract val accentColor: Int
    protected abstract val productDescription: String
    protected abstract val productCode: Int

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.statusBarColor = Color.rgb(11, 17, 27)
        window.navigationBarColor = Color.rgb(11, 17, 27)
        window.decorView.setBackgroundColor(Color.rgb(11, 17, 27))

        val page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(28), dp(36), dp(28), dp(28))
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        page.addView(text("BA LABS  /  CULTUREOPS", 12, Color.rgb(188, 163, 107), true))
        page.addView(text(productName, 32, Color.rgb(238, 233, 223), true).apply {
            setPadding(0, dp(18), 0, dp(8))
        })
        page.addView(text(domainName.uppercase(), 12, accentColor, true))
        page.addView(text(productDescription, 16, Color.rgb(192, 193, 189), false).apply {
            setPadding(0, dp(22), 0, 0)
        })
        page.addView(text("Application autonome · noyau métier partagé", 12, Color.rgb(167, 169, 168), false).apply {
            setPadding(0, dp(36), 0, 0)
        })
        val rustProfile = runCatching {
            NativeProductBridge.nativeProfileJson(productCode)
        }.getOrNull()
        val localStoreReady = runCatching {
            NativeProductBridge.nativeOpenLocalStore(filesDir.resolve("cultureops-next.sqlite").absolutePath)
        }.getOrDefault(false)
        val rustConnected = runCatching {
            rustProfile?.let { JSONObject(it).optString("display_name") == productName } == true
        }.getOrDefault(false)
        page.addView(
            text(
                if (rustConnected) "MOTEUR RUST  /  CONNECTÉ" else "MOTEUR RUST  /  INDISPONIBLE",
                11,
                if (rustConnected) Color.rgb(188, 163, 107) else Color.rgb(192, 120, 96),
                true,
            ).apply {
                setPadding(0, dp(28), 0, 0)
            },
        )
        page.addView(
            text(
                if (localStoreReady) "STOCKAGE LOCAL SQLITE  /  PRÊT" else "STOCKAGE LOCAL SQLITE  /  INDISPONIBLE",
                11,
                if (localStoreReady) Color.rgb(188, 163, 107) else Color.rgb(192, 120, 96),
                true,
            ).apply { setPadding(0, dp(12), 0, 0) },
        )
        setContentView(page)
    }

    private fun text(value: String, sizeSp: Int, color: Int, bold: Boolean) =
        TextView(this).apply {
            text = value
            textSize = sizeSp.toFloat()
            setTextColor(color)
            typeface = if (bold) Typeface.create("sans-serif", Typeface.BOLD) else Typeface.create("sans-serif", Typeface.NORMAL)
            setLineSpacing(dp(5).toFloat(), 1f)
        }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}
