package dev.ambient.translate.subtitle

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import dev.ambient.translate.MainActivity
import dev.ambient.translate.R

/**
 * P10 B14 microphone-mode foreground service — a SEPARATE service
 * from the mediaProjection one on purpose: independent authorization
 * (RECORD_AUDIO runtime grant required before start), and a manifest
 * type of microphone only, so the platform enforces exactly the mic
 * prerequisites. Playback-capture denial can never route here: the
 * UI only offers this after the user explicitly picks the microphone
 * mode.
 */
class MicrophoneSubtitleService : Service() {

    companion object {
        const val CHANNEL_ID = "ambient_subtitle_mic"
        const val NOTIFICATION_ID = 42
        const val ACTION_STOP = "dev.ambient.translate.subtitle.MIC_STOP"

        @Volatile var running: Boolean = false
            private set
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            running = false
            stopSelf()
            return START_NOT_STICKY
        }
        // Without RECORD_AUDIO the service refuses (caller contract:
        // check before startForegroundService; defensive stop here).
        if (!MicrophoneSource(this).hasPermission()) {
            stopSelf()
            return START_NOT_STICKY
        }
        startAsForeground()
        running = true
        // NOT_STICKY: capture sessions are user-initiated (B15).
        return START_NOT_STICKY
    }

    private fun startAsForeground() {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(
            NotificationChannel(
                CHANNEL_ID,
                getString(R.string.subtitle_capture_channel),
                NotificationManager.IMPORTANCE_LOW,
            ).apply { setShowBadge(false) })
        val stopIntent = PendingIntent.getService(
            this, 3,
            Intent(this, MicrophoneSubtitleService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val notification: Notification = Notification.Builder(this, CHANNEL_ID)
            .setContentTitle(getString(R.string.subtitle_capture_title))
            .setContentText(getString(R.string.subtitle_capture_text))
            .setSmallIcon(android.R.drawable.ic_btn_speak_now)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(
                null, getString(R.string.subtitle_capture_stop), stopIntent).build())
            .setContentIntent(PendingIntent.getActivity(
                this, 4, Intent(this, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE))
            .build()
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }
    }

    override fun onDestroy() {
        running = false
        super.onDestroy()
    }
}
