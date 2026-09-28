package dev.ambient.translate

import android.app.Activity
import android.webkit.WebView
import android.view.View
import android.view.ViewGroup
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.Base64
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * P8/P12 product-level Reader E2E on the emulator: type an inline
 * fixture URL, open the reader, then read the LIVE WebView DOM via
 * evaluateJavascript (WebView text never enters the accessibility
 * tree, so JS extraction is the honest assertion) and verify the
 * ON-DEVICE translation rendered: protected span byte-exact +
 * Chinese present.
 */
@RunWith(AndroidJUnit4::class)
class ReaderE2ETest {

    @Test
    fun readerTranslatesInlinePage() {
        val inst = InstrumentationRegistry.getInstrumentation()
        val device = UiDevice.getInstance(inst)
        val ctx = inst.targetContext

        device.pressHome()
        val html = "<html><body>" +
            "<p>Run npm install to add the dependencies.</p>" +
            "<p>The compiler emits warnings for unused variables.</p>" +
            "</body></html>"
        val url = "inline:" + Base64.getEncoder().encodeToString(html.toByteArray())
        // Pre-fill via the SEND path (Compose text-field SET_TEXT is
        // unreliable through UiAutomator): sharedUrl lands in the URL
        // field on cold start.
        ctx.startActivity(
            android.content.Intent(android.content.Intent.ACTION_SEND)
                .setType("text/plain")
                .putExtra(android.content.Intent.EXTRA_TEXT, url)
                .setClass(ctx, MainActivity::class.java)
                .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
        assertTrue(device.wait(Until.hasObject(By.text("Open Reader")), 15_000))

        val open = device.findObject(By.text("Open Reader"))
        assertTrue("Open Reader button not found", open != null)
        assertTrue("Open Reader disabled (URL not prefilled)", open!!.isEnabled)
        open.click()

        // Poll the live WebView DOM for up to 3 minutes (on-device
        // NMT on an emulator is slow).
        val deadline = System.currentTimeMillis() + 180_000
        var sawNpm = false
        var sawChinese = false
        while (System.currentTimeMillis() < deadline && !(sawNpm && sawChinese)) {
            val body = webViewBodyText()
            println("POLL body=" + (body?.take(160) ?: "<null>"))
            if (body != null) {
                sawNpm = sawNpm || body.contains("npm install")
                sawChinese = sawChinese || body.any { it.code in 0x4E00..0x9FFF }
            }
            if (!(sawNpm && sawChinese)) Thread.sleep(2_000)
        }
        assertTrue("protected span 'npm install' not in DOM after 180s", sawNpm)
        assertTrue("no Chinese in DOM after 180s", sawChinese)
    }

    private fun currentActivityOnly(): Activity? {
        val acts = ArrayList<Activity>()
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            acts.addAll(
                ActivityLifecycleMonitorRegistry.getInstance().getActivitiesInStage(Stage.RESUMED))
        }
        return acts.lastOrNull()
    }

    private fun findWebView(view: View?): WebView? {
        if (view == null) return null
        if (view is WebView) return view
        if (view is ViewGroup) {
            for (i in 0 until view.childCount) {
                findWebView(view.getChildAt(i))?.let { return it }
            }
        }
        return null
    }

    /** body.innerText of the foreground activity's WebView (null if absent). */
    private fun webViewBodyText(): String? {
        var text: String? = null
        val done = CountDownLatch(1)
        // Resolve the activity FIRST (own main-sync hop), then the
        // WebView + JS on a second hop — never nested.
        val activity = currentActivityOnly()
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            val wv = findWebView(activity?.findViewById(android.R.id.content))
            if (wv != null) {
                wv.evaluateJavascript("(function(){return document.body && document.body.innerText})()") { v ->
                    text = if (v.isNullOrBlank() || v == "null") null else v.trim('"')
                    done.countDown()
                }
            } else {
                done.countDown()
            }
        }
        done.await(5, TimeUnit.SECONDS)
        return text
    }
}
