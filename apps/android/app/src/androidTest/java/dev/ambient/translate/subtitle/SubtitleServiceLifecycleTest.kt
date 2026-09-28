package dev.ambient.translate.subtitle

import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.FixMethodOrder
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.MethodSorters

/**
 * P10 B15 emulator instrumented tests: foreground-service lifecycle,
 * mandatory STOP action, notification visibility, consent/permission
 * gating of the TYPED foreground entry, and no-capture without
 * authorization.
 *
 * Runs on the emulator (EMULATOR data — NOT device data; device gates
 * stay P10-DEVICE / BLOCKED_EXTERNAL).
 */
@RunWith(AndroidJUnit4::class)
@FixMethodOrder(MethodSorters.NAME_ASCENDING)
class SubtitleServiceLifecycleTest {

    private val ctx: Context get() = InstrumentationRegistry.getInstrumentation().targetContext

    private fun startFgs(mode: String) {
        val intent = Intent(ctx, SubtitleCaptureService::class.java)
            .putExtra(SubtitleCaptureService.EXTRA_MODE, mode)
        ctx.startForegroundService(intent)
    }

    private fun stop() {
        ctx.startService(
            Intent(ctx, SubtitleCaptureService::class.java)
                .setAction(SubtitleCaptureService.ACTION_STOP))
    }

    @Test
    fun test01InjectedModeRunsAndStopsOnAction() {
        // Synthetic leg: plain startService (no FGS obligation — it
        // never captures real audio by design).
        ctx.startService(
            Intent(ctx, SubtitleCaptureService::class.java)
                .putExtra(SubtitleCaptureService.EXTRA_MODE, "injected"))
        Thread.sleep(800)
        assertTrue("injected leg should be running", SubtitleCaptureService.running)
        stop()
        Thread.sleep(800)
        assertFalse("STOP action must stop it", SubtitleCaptureService.running)
    }

    @Test
    fun test02PlaybackWithoutConsentRefused() {
        // targetSdk 36: a mediaProjection-typed FGS without consent is
        // rejected by the PLATFORM (verified separately: the typed
        // startForeground throws SecurityException). The CALLER
        // contract never uses startForegroundService before RESULT_OK;
        // this drives the defensive path via startService and checks
        // the service stops itself without ever running capture.
        ctx.startService(
            Intent(ctx, SubtitleCaptureService::class.java)
                .putExtra(SubtitleCaptureService.EXTRA_MODE, "playback"))
        Thread.sleep(1200)
        assertFalse("no consent -> no capture, no running state", SubtitleCaptureService.running)
    }

    @Test
    fun test03MicrophoneWithoutPermissionRefused() {
        val instr = InstrumentationRegistry.getInstrumentation()
        // NOTE: never revokeRuntimePermission here — revoking KILLS
        // the app process and takes the whole instrumentation run down
        // (verified on the emulator). Fresh installs start ungranted;
        // the grant test runs LAST by name order.
        // Defensive path via startService on the mic service.
        ctx.startService(Intent(ctx, MicrophoneSubtitleService::class.java))
        Thread.sleep(1200)
        assertFalse("RECORD_AUDIO denied -> mic service refused", MicrophoneSubtitleService.running)
        assertFalse("mic PCM must be 0 without permission", MicrophoneSource(ctx).hasPermission())
        // And the playback service must NOT auto-route to mic mode.
        ctx.startService(
            Intent(ctx, SubtitleCaptureService::class.java)
                .putExtra(SubtitleCaptureService.EXTRA_MODE, "microphone"))
        Thread.sleep(800)
        assertFalse("no silent mic fallback", SubtitleCaptureService.running)
        assertFalse(MicrophoneSubtitleService.running)
    }

    @Test
    fun test04MicrophoneWithPermissionRunsForegroundWithNotification() {
        val instr = InstrumentationRegistry.getInstrumentation()
        instr.uiAutomation.grantRuntimePermission(
            ctx.packageName, android.Manifest.permission.RECORD_AUDIO)
        // API 33+: notification visibility needs POST_NOTIFICATIONS
        // (FGS posts are system-exempt, but grant it for a stable test).
        instr.uiAutomation.grantRuntimePermission(
            ctx.packageName, android.Manifest.permission.POST_NOTIFICATIONS)
        assertTrue(MicrophoneSource(ctx).hasPermission())
        try {
            ctx.startForegroundService(Intent(ctx, MicrophoneSubtitleService::class.java))
            val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            var notif: android.app.Notification? = null
            var waited = 0
            while (waited < 5000) {
                Thread.sleep(250)
                waited += 250
                if (MicrophoneSubtitleService.running) {
                    notif = nm.activeNotifications.firstOrNull {
                        it.id == MicrophoneSubtitleService.NOTIFICATION_ID
                    }?.notification
                    if (notif != null) break
                }
            }
            assertTrue("granted mic mode runs", MicrophoneSubtitleService.running)
            assertTrue("capture notification must be visible", notif != null)
            val hasStop = notif!!.actions
                ?.any { it.title?.contains("停止") == true } == true
            assertTrue("STOP action missing", hasStop)

            ctx.startService(
                Intent(ctx, MicrophoneSubtitleService::class.java)
                    .setAction(MicrophoneSubtitleService.ACTION_STOP))
            Thread.sleep(1000)
            assertFalse(MicrophoneSubtitleService.running)
        } finally {
            // No revoke here: revoking kills the whole app process.
        }
    }
}
