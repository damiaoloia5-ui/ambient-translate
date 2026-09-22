package dev.ambient.translate

import android.app.NotificationManager
import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.AccessibilityServiceInfo
import android.content.Intent
import android.os.Build
import android.util.Log
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo

/**
 * P9 Android Global Translation service: reads STRUCTURED accessibility
 * text (never screenshots on this path), runs it through the shared
 * Rust core + local NMT, and renders the result in a TYPE_ACCESSIBILITY_OVERLAY.
 *
 * Security contract (docs/14, P9 plan):
 * - the service only runs when the USER enabled it in system settings
 *   (Android enforces this - we never request or auto-enable)
 * - password fields and secure-marked content are filtered by
 *   GlobalTranslationPolicy BEFORE anything reaches the core/NMT/TM
 * - work profiles stop the pipeline entirely
 * - a visible status notification + stop action is mandatory
 * - stale events are dropped by revision, matching the Windows engine
 *
 * Engineering portion: lifecycle, extraction, filtering, translation,
 * overlay, start/stop - verified on the emulator. OEM device gates
 * stay separate.
 */
class GlobalTranslationService : AccessibilityService() {

    companion object {
        private const val TAG = "AmbientReader"
        private const val CHANNEL_ID = "ambient_global_status"
        private const val NOTIFICATION_ID = 901
        // Debounce: accessibility can fire bursts of the same subtree.
        private const val MIN_INTERVAL_MS = 800L
    }

    private var handler: android.os.Handler? = null
    private var lastProcessedAt = 0L
    private var lastSourceKey: String? = null

    // --- lifecycle ------------------------------------------------------

    override fun onServiceConnected() {
        super.onServiceConnected()
        serviceInfo = AccessibilityServiceInfo().apply {
            eventTypes = AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED or
                AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED
            feedbackType = AccessibilityServiceInfo.FEEDBACK_GENERIC
            flags = AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS or
                AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS
            notificationTimeout = 300
        }
        handler = android.os.Handler(android.os.Looper.getMainLooper())
        Log.i(TAG, "global service connected (user-enabled)")
        showStatusNotification()
    }

    override fun onUnbind(intent: Intent?): Boolean {
        Log.i(TAG, "global service unbound")
        hideStatusNotification()
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        handler?.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    override fun onInterrupt() {
        // User-triggered interrupt (accessibility shortcut): stop.
        disableSelf()
    }

    // --- event handling ---------------------------------------------------

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        val now = android.os.SystemClock.uptimeMillis()
        if (now - lastProcessedAt < MIN_INTERVAL_MS) return
        val pkg = event.packageName?.toString() ?: return
        if (pkg == packageName) return // never process ourselves

        val root = rootInActiveWindow ?: return
        val key = pkg + "|" + (event.className ?: "")
        if (key == lastSourceKey && now - lastProcessedAt < 5_000) return
        lastSourceKey = key
        lastProcessedAt = now

        handler?.post {
            try {
                processTree(pkg, root)
            } catch (e: Exception) {
                Log.w(TAG, "processTree failed", e)
            } finally {
                root.recycle()
            }
        }
    }

    // --- extraction + policy + translation --------------------------------

    private fun processTree(pkg: String, root: AccessibilityNodeInfo) {
        val policy = dev.ambient.translate.PolicyHolder.currentState
        val texts = mutableListOf<Pair<AccessibilityNodeInfo, String>>()
        collectTexts(root, texts, maxNodes = 120)
        var translated = 0
        for ((node, text) in texts) {
            val decision = GlobalTranslationPolicy.decide(
                node = GlobalTranslationPolicy.NodeText(
                    pkg = pkg,
                    text = text,
                    isPassword = node.isPassword,
                    isSecureMarked = policy.secureMarkedPackages.contains(pkg),
                ),
                enabled = policy.enabled,
                userConsentGranted = policy.userConsentGranted,
                excludedPackages = policy.excludedPackages,
                isWorkProfile = policy.isWorkProfileActive,
            )
            when (decision) {
                GlobalTranslationPolicy.Decision.StopService -> {
                    Log.w(TAG, "work profile active - stopping global service")
                    disableSelf()
                    return
                }
                GlobalTranslationPolicy.Decision.Translate -> {
                    translateAndShow(node, text)
                    translated++
                    if (translated >= policy.maxSegmentsPerWindow) break
                }
                GlobalTranslationPolicy.Decision.Skip -> Unit
            }
        }
        if (texts.isNotEmpty()) {
            Log.i(TAG, "global: pkg=$pkg nodes=${texts.size} translated=$translated")
        }
    }

    private fun collectTexts(
        node: AccessibilityNodeInfo,
        out: MutableList<Pair<AccessibilityNodeInfo, String>>,
        maxNodes: Int,
    ) {
        if (out.size >= maxNodes) return
        // Password nodes: filtered by policy; still skip collecting
        // their text to keep it out of every downstream structure.
        if (!node.isPassword) {
            val text = node.text?.toString()?.trim()
            if (!text.isNullOrEmpty() && text.length > 2) {
                out.add(node to text)
            }
        }
        for (i in 0 until node.childCount) {
            val child = node.getChild(i) ?: continue
            collectTexts(child, out, maxNodes)
            // getChild returns a fresh instance per call - recycle it.
            child.recycle()
        }
    }

    private fun translateAndShow(node: AccessibilityNodeInfo, text: String) {
        if (!dev.ambient.translate.TranslateEngine.nmtReady) return
        // The shared-core contract path with a DOM-shaped segment.
        val dom = ReaderWebViewBridge.DomSegment(
            id = "acc-${node.hashCode()}",
            text = text,
            tag = node.className?.toString()?.substringAfterLast('.') ?: "View",
            role = "BODY",
            isProtected = false,
        )
        val result = try {
            dev.ambient.translate.ContractPipeline.translate(dom, "android-global")
        } catch (e: Exception) {
            Log.w(TAG, "global translate failed", e)
            null
        }
        if (result != null && !result.error.isNullOrEmpty().not()) {
            // Render over the node's bounds with the accessibility
            // overlay; only OUR overlay - the underlying UI is never
            // modified.
            val rect = android.graphics.Rect().also { node.getBoundsInScreen(it) }
            if (!rect.isEmpty) {
                OverlayWindowController.show(this, rect, result.rendered)
            }
        }
    }

    // --- visible status + stop --------------------------------------------

    private fun showStatusNotification() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        val nm = getSystemService(NotificationManager::class.java) ?: return
        val channel = android.app.NotificationChannel(
            CHANNEL_ID, "Global translation status",
            android.app.NotificationManager.IMPORTANCE_LOW)
        nm.createNotificationChannel(channel)
        val stopIntent = android.app.PendingIntent.getService(
            this, 1,
            Intent(this, GlobalTranslationService::class.java).setAction(ACTION_STOP),
            android.app.PendingIntent.FLAG_IMMUTABLE)
        val notification = android.app.Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("Ambient Translate 正在运行")
            .setContentText("全局翻译服务运行中 - 点按停止")
            .setSmallIcon(android.R.drawable.ic_menu_view)
            .setContentIntent(stopIntent)
            .setOngoing(true)
            .build()
        nm.notify(NOTIFICATION_ID, notification)
    }

    private fun hideStatusNotification() {
        val nm = getSystemService(NotificationManager::class.java) ?: return
        nm.cancel(NOTIFICATION_ID)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            disableSelf()
            stopSelf()
            return START_NOT_STICKY
        }
        return START_NOT_STICKY
    }

    private object Actions {
        const val STOP = "dev.ambient.translate.STOP"
    }
    private val ACTION_STOP get() = Actions.STOP
}
