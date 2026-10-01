package dev.ambient.translate.subtitle

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.IBinder
import dev.ambient.translate.MainActivity
import dev.ambient.translate.R

/**
 * P10 B5 foreground service backing playback capture:
 *
 *   user taps start (MainActivity)
 *     -> system MediaProjection consent (foreground activity)
 *     -> startForegroundService(this) [type mediaProjection]
 *     -> user-visible notification + STOP action (mandatory)
 *     -> PlaybackCaptureSource / MicrophoneSource / InjectedPcmSource
 *        -> SubtitlePipeline
 *
 * targetSdk 36 rules honored: FOREGROUND_SERVICE_MEDIA_PROJECTION
 * permission + android:foregroundServiceType="mediaProjection" in the
 * manifest; the service is NEVER started from the background — only
 * from the consent flow the user initiated. MediaProjection revoked
 * by the system (onStop) stops capture cleanly (B15).
 */
class SubtitleCaptureService : Service() {

    companion object {
        const val CHANNEL_ID = "ambient_subtitle_capture"
        const val NOTIFICATION_ID = 41
        const val ACTION_STOP = "dev.ambient.translate.subtitle.STOP"
        const val EXTRA_MODE = "mode" // "playback" | "microphone" | "injected"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"

        @Volatile var running: Boolean = false
            private set

        /** The app layer attaches the built source (playback/mic). */
        @Volatile var attachedSource: AudioSource? = null
    }

    private var projection: MediaProjection? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopCapture()
            stopSelf()
            return START_NOT_STICKY
        }
        val mode = intent?.getStringExtra(EXTRA_MODE)
        val hasProjectionExtras = intent != null &&
            intent.hasExtra(EXTRA_RESULT_CODE) && intent.hasExtra(EXTRA_RESULT_DATA)
        // API 34+ semantics: the FGS type (manifest mediaProjection)
        // requires the projection consent to have happened BEFORE
        // startForeground; an untyped call is interpreted as the
        // manifest type anyway. So any path without its authorization
        // simply never enters the foreground: stop immediately (the
        // FGS 5s obligation lapses with the stopped service).
        when {
            mode == null -> {
                stopSelf()
                return START_NOT_STICKY
            }
            mode == "playback" && hasProjectionExtras -> startAsForeground(
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
            mode == "microphone" -> {
                // Mic mode lives in MicrophoneSubtitleService
                // (independent authorization); never handled here.
                stopSelf()
                return START_NOT_STICKY
            }
            mode == "injected" -> {
                // Synthetic engineering leg: same typed foreground the
                // projection path uses is unavailable (no consent), so
                // the injected leg runs WITHOUT a foreground service —
                // it never captures real device audio.
                running = true
                return START_NOT_STICKY
            }
            else -> {
                // playback without consent / mic without permission:
                // refused, never enters foreground, no retry.
                stopSelf()
                return START_NOT_STICKY
            }
        }

        when (mode) {
            "playback" -> startPlaybackCapture(intent)
        }
        // Service killed -> do NOT auto-restart: a capture session is
        // user-initiated by contract (B15 lifecycle behavior).
        return START_NOT_STICKY
    }

    private fun startAsForeground(type: Int) {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(
            NotificationChannel(
                CHANNEL_ID,
                getString(R.string.subtitle_capture_channel),
                NotificationManager.IMPORTANCE_LOW,
            ).apply { setShowBadge(false) })
        val stopIntent = PendingIntent.getService(
            this, 1,
            Intent(this, SubtitleCaptureService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val notification: Notification = Notification.Builder(this, CHANNEL_ID)
            .setContentTitle(getString(R.string.subtitle_capture_title))
            .setContentText(getString(R.string.subtitle_capture_text))
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(
                null, getString(R.string.subtitle_capture_stop), stopIntent).build())
            .setContentIntent(PendingIntent.getActivity(
                this, 2, Intent(this, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE))
            .build()
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(NOTIFICATION_ID, notification, type)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    private fun startPlaybackCapture(intent: Intent) {
        val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, Int.MIN_VALUE)
        @Suppress("DEPRECATION")
        val data = intent.getParcelableExtra<Intent>(EXTRA_RESULT_DATA)
        if (resultCode == Int.MIN_VALUE || data == null) {
            stopSelf()
            return
        }
        val manager = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val projection = try {
            manager.getMediaProjection(resultCode, data)
        } catch (e: Exception) {
            null
        } ?: run {
            stopSelf()
            return
        }
        this.projection = projection
        projection.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() {
                // B15: system revoked the projection — stop cleanly.
                stopCapture()
                stopSelf()
            }
        }, null)
        running = true
        // P2 production wiring: build the REAL pipeline once and feed
        // it from this capture (assets models, same chain the mic
        // screen uses). The service context carries the projection.
        if (SubtitleEngine.isReady || SubtitleEngine.initialize(this) == null) {
            val started = SubtitleEngine.startPlaybackCapture(this, projection)
            if (!started) {
                stopCapture()
                stopSelf()
            }
        } else {
            stopCapture()
            stopSelf()
        }
    }

    private fun stopCapture() {
        running = false
        attachedSource?.stop()
        attachedSource = null
        projection?.stop()
        projection = null
    }

    override fun onDestroy() {
        stopCapture()
        super.onDestroy()
    }
}
