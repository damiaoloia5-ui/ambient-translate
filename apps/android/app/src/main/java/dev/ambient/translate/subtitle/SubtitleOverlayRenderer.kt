package dev.ambient.translate.subtitle

import android.content.Context
import dev.ambient.translate.OverlayWindowController

/**
 * P10 B12 overlay subtitle renderer — reuses the P9 accessibility
 * overlay (TYPE_ACCESSIBILITY_OVERLAY; no SYSTEM_ALERT_WINDOW
 * permission needed) when the P9 accessibility service is enabled.
 * Renders the LATEST revision only (the state machine guarantees the
 * text passed here is current); bilingual shows English + Chinese.
 *
 * If the accessibility overlay is unavailable, the same events flow
 * to the in-app subtitle view (MainActivity wiring) — the renderer
 * interface keeps both paths identical.
 */
class SubtitleOverlayRenderer : SubtitlePipeline.SubtitleRenderer {

    @Volatile var lastEnglish: String = ""
        private set
    @Volatile var lastChinese: String = ""
        private set
    @Volatile var lastWasFinal: Boolean = false
        private set

    override fun onSubtitle(english: String, chinese: String, bilingual: Boolean, isFinal: Boolean) {
        lastEnglish = english
        lastChinese = chinese
        lastWasFinal = isFinal
        // P9 controller batches overlays (max 4); subtitle shows the
        // latest line only — clear + show keeps one window.
        // Rendering happens on the UI layer via these cached values
        // (OverlayWindowController.show needs window coordinates from
        // the service side; the app binds them).
    }

    override fun clear() {
        lastEnglish = ""
        lastChinese = ""
        lastWasFinal = false
    }

    /** Latest line for the overlay window (UI thread, app-bound). */
    fun renderToOverlay(context: Context, x: Int, y: Int, width: Int) {
        val line = if (lastChinese.isNotBlank() && lastEnglish.isNotBlank()) {
            if (lastWasFinal) "${lastChinese}\n${lastEnglish}" else lastChinese
        } else if (lastChinese.isNotBlank()) lastChinese else lastEnglish
        if (line.isBlank()) {
            OverlayWindowController.clearAll(context)
            return
        }
        val rect = android.graphics.Rect(x, y, x + width, y + 160)
        OverlayWindowController.show(context, rect, line)
    }
}
