package dev.ambient.translate.subtitle

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import androidx.core.content.ContextCompat

/**
 * P10 B14 microphone source: fully independent authorization from
 * playback capture. Requires BOTH the user's explicit mode selection
 * AND RECORD_AUDIO permission. It is NEVER auto-selected because
 * playback capture was denied (the mode switch is a user action in
 * the UI, gated there as well).
 */
class MicrophoneSource(private val context: Context) : AudioSource {

    override val name = "microphone"

    private var record: AudioRecord? = null
    @Volatile private var running = false
    private var thread: Thread? = null

    /** B15 contract: without RECORD_AUDIO the microphone stays dead. */
    fun hasPermission(): Boolean =
        ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED

    override fun start(listener: AudioSource.Listener): Boolean {
        if (running) return true
        if (!hasPermission()) {
            listener.onBoundary(CaptureBoundary.CAPTURE_DENIED, "RECORD_AUDIO not granted; microphone PCM = 0")
            return false
        }
        val minBuf = AudioRecord.getMinBufferSize(
            16000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        @Suppress("MissingPermission")
        val rec = AudioRecord(
            MediaRecorder.AudioSource.VOICE_RECOGNITION, 16000,
            AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
            maxOf(minBuf, 8192))
        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            rec.release()
            listener.onBoundary(CaptureBoundary.UNKNOWN, "AudioRecord init failed")
            return false
        }
        record = rec
        running = true
        rec.startRecording()
        thread = Thread({
            val buf = ShortArray(1600) // 100ms at 16k
            while (running) {
                val n = rec.read(buf, 0, buf.size)
                if (n > 0) {
                    listener.onPcm(buf.copyOf(n), n)
                } else if (n < 0) {
                    listener.onBoundary(CaptureBoundary.UNKNOWN, "read error $n")
                    break
                }
            }
        }, "microphone-capture").apply { start() }
        return true
    }

    override fun stop() {
        running = false
        try {
            thread?.join(500)
        } catch (_: InterruptedException) {
        }
        thread = null
        record?.run {
            try {
                stop()
            } catch (_: IllegalStateException) {
            }
            release()
        }
        record = null
    }

    override fun queueDepthFrames(): Int = 0
}

/**
 * P10 B11 synthetic leg: replays PCM frames as if captured. Used by
 * the engineering E2E (PCM -> VAD -> ASR -> core -> renderer) with no
 * device capture at all. Synthetic PCM != real device capture PASS.
 */
class InjectedPcmSource : AudioSource {

    override val name = "injected"

    private var listener: AudioSource.Listener? = null
    @Volatile private var running = false
    private var delivered = 0

    override fun start(listener: AudioSource.Listener): Boolean {
        this.listener = listener
        running = true
        return true
    }

    /** Push a chunk into the pipeline as if the capturer read it. */
    fun inject(pcm: ShortArray) {
        if (!running) return
        delivered += pcm.size
        listener?.onPcm(pcm, pcm.size)
    }

    fun emitBoundary(boundary: CaptureBoundary, detail: String) {
        listener?.onBoundary(boundary, detail)
    }

    override fun stop() {
        running = false
        listener = null
    }

    override fun queueDepthFrames(): Int = delivered
}
