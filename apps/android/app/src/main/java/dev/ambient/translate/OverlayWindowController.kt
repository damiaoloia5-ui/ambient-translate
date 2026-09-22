package dev.ambient.translate

import android.content.Context
import android.graphics.PixelFormat
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.WindowManager

/**
 * P9 overlay: renders translated text at a screen rectangle using
 * TYPE_ACCESSIBILITY_OVERLAY (the only overlay type an
 * AccessibilityService may use without SYSTEM_ALERT_WINDOW). Only
 * THIS app's overlay is drawn - underlying UI is never modified.
 */
object OverlayWindowController {
    private const val TAG = "AmbientReader"
    private const val MAX_OVERLAYS = 4
    private val mainHandler = Handler(Looper.getMainLooper())
    private val overlays = ArrayDeque<android.view.View>()

    fun show(context: Context, rect: android.graphics.Rect, text: String) {
        mainHandler.post {
            try {
                val wm = context.getSystemService(WindowManager::class.java) ?: return@post
                // Bound the overlay count: translated regions on a busy
                // screen rotate; oldest is removed first.
                while (overlays.size >= MAX_OVERLAYS) {
                    val old = overlays.removeFirst()
                    wm.removeView(old)
                }
                val view = android.widget.TextView(context).apply {
                    setText(text)
                    setTextColor(android.graphics.Color.parseColor("#F0F0F5"))
                    setBackgroundColor(android.graphics.Color.parseColor("#CC10101E"))
                    textSize = 13f
                    setPadding(16, 8, 16, 8)
                    gravity = Gravity.CENTER
                }
                val params = WindowManager.LayoutParams(
                    WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                        WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                        WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
                    PixelFormat.TRANSLUCENT,
                ).apply {
                    gravity = Gravity.TOP or Gravity.START
                    x = rect.left
                    y = rect.bottom + 8
                    width = (rect.width()).coerceAtLeast(180)
                    height = WindowManager.LayoutParams.WRAP_CONTENT
                }
                wm.addView(view, params)
                overlays.addLast(view)
            } catch (e: Exception) {
                android.util.Log.w(TAG, "overlay show failed", e)
            }
        }
    }

    fun clearAll(context: Context) {
        mainHandler.post {
            try {
                val wm = context.getSystemService(WindowManager::class.java) ?: return@post
                while (overlays.isNotEmpty()) {
                    wm.removeView(overlays.removeFirst())
                }
            } catch (e: Exception) {
                android.util.Log.w(TAG, "overlay clear failed", e)
            }
        }
    }
}
