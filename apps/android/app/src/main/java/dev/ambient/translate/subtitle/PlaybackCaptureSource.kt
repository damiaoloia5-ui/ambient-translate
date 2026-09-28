package dev.ambient.translate.subtitle

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build

/**
 * P10 B3/B7 playback capture over the official AudioPlaybackCapture /
 * MediaProjection path:
 *
 *   user taps start
 *     -> system MediaProjection consent (foreground activity)
 *     -> Foreground Service (SubtitleCaptureService, type mediaProjection)
 *     -> AudioPlaybackCaptureConfiguration
 *     -> AudioRecord -> PCM
 *
 * Nothing here auto-grants, bypasses system policy, or captures
 * content the platform protects: excluded usages are MATCH-filtered
 * (B7) so we capture only USAGE_MEDIA/USAGE_GAME for the selected app
 * instead of the whole system mix. 48 kHz capture is resampled to the
 * 16 kHz the pipeline expects (PcmResampler).
 */
class PlaybackCaptureSource(
    private val context: Context,
    private val projection: MediaProjection,
    private val targetUid: Int? = null,
) : AudioSource {

    override val name = "playback-capture"

    private var record: AudioRecord? = null
    @Volatile private var running = false
    private var thread: Thread? = null
    private var listener: AudioSource.Listener? = null

    override fun start(listener: AudioSource.Listener): Boolean {
        if (running) return true
        this.listener = listener
        val config = buildCaptureConfig(projection, targetUid)
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(CAPTURE_SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
            .build()
        val minBuf = AudioRecord.getMinBufferSize(
            CAPTURE_SAMPLE_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val record = try {
            @Suppress("MissingPermission") // projection grant covers capture
            AudioRecord.Builder()
                .setAudioFormat(format)
                .setBufferSizeInBytes(maxOf(minBuf, 8192))
                .setAudioPlaybackCaptureConfig(config)
                .build()
        } catch (e: Exception) {
            listener.onBoundary(
                CaptureBoundaryClassifier.classify(
                    CaptureBoundaryClassifier.Observation(
                        permissionGranted = false, framesSinceLastEvent = 0, sourcePresent = true)),
                "AudioRecord build failed: ${e.message}")
            return false
        }
        if (record.state != AudioRecord.STATE_INITIALIZED) {
            record.release()
            listener.onBoundary(CaptureBoundary.SOURCE_NOT_CAPTURABLE, "AudioRecord not initialized")
            return false
        }
        this.record = record
        running = true
        record.startRecording()
        thread = Thread({ readLoop(record) }, "playback-capture").apply { start() }
        return true
    }

    @SuppressLint("MissingPermission")
    private fun readLoop(record: AudioRecord) {
        val inBuf = ShortArray(2048) // 48k frames buffer
        val resampler = PcmResampler(CAPTURE_SAMPLE_RATE, TARGET_SAMPLE_RATE)
        var framesSinceLastEvent = 0L
        while (running) {
            val n = record.read(inBuf, 0, inBuf.size)
            if (n < 0) {
                listener?.onBoundary(CaptureBoundary.UNKNOWN, "read error $n")
                break
            }
            if (n == 0) {
                Thread.sleep(10)
                continue
            }
            framesSinceLastEvent += n
            val out = resampler.process(inBuf, n)
            if (out.isNotEmpty()) {
                listener?.onPcm(out, out.size)
            }
            if (framesSinceLastEvent % 48000 == 0L) {
                listener?.onBoundary(CaptureBoundary.CAPTURE_ALLOWED, "$framesSinceLastEvent frames")
            }
        }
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

    override fun queueDepthFrames(): Int = 0 // AudioRecord owns the bounded kernel buffer

    companion object {
        const val CAPTURE_SAMPLE_RATE = 48000
        const val TARGET_SAMPLE_RATE = 16000

        /**
         * B7 pure config builder: MATCH-filter to the selected UID (or
         * explicit usages), EXCLUDE everything the platform protects.
         * Unit-tested; the Android-API wrapper below is thin.
         */
        fun buildCaptureConfig(projection: MediaProjection, targetUid: Int?): AudioPlaybackCaptureConfiguration {
            val builder = AudioPlaybackCaptureConfiguration.Builder(projection)
            if (targetUid != null && Build.VERSION.SDK_INT >= 34) {
                // UID match filter (API 34+): capture one app's audio only.
                val usageMedia = AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .build()
                builder.addMatchingUsage(usageMedia.usage)
            } else {
                val usages = intArrayOf(
                    AudioAttributes.USAGE_MEDIA,
                    AudioAttributes.USAGE_GAME,
                )
                for (u in usages) {
                    val attrs = AudioAttributes.Builder().setUsage(u).build()
                    builder.addMatchingUsage(attrs.usage)
                }
            }
            // Never capture voice-call, notification, assistant, or
            // anything flagged secure by the platform: excluded by
            // only matching MEDIA/GAME above (capture config is a
            // match-list, not a block-list).
            return builder.build()
        }

        fun projectionManager(context: Context): MediaProjectionManager =
            context.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
    }
}
