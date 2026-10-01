package dev.ambient.translate

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder

/**
 * Diagnostic mic probe (dev builds): records [durationMs] from the
 * microphone and reports the peak absolute sample amplitude — used to
 * verify on a given device/emulator whether the virtual mic receives
 * host audio (emulators often deliver digital silence: peak≈8).
 */
object MicProbe {

    @SuppressLint("MissingPermission")
    fun peakAmplitude(durationMs: Long = 2000): String {
        val minBuf = AudioRecord.getMinBufferSize(
            16000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val rec = AudioRecord(
            MediaRecorder.AudioSource.VOICE_RECOGNITION, 16000,
            AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
            maxOf(minBuf, 8192))
        if (rec.state != AudioRecord.STATE_INITIALIZED) return "init failed"
        rec.startRecording()
        val buf = ShortArray(1600)
        var peak = 0
        var sum = 0L
        var count = 0
        val t0 = System.currentTimeMillis()
        while (System.currentTimeMillis() - t0 < durationMs) {
            val n = rec.read(buf, 0, buf.size)
            for (i in 0 until n) {
                val a = Math.abs(buf[i].toInt())
                if (a > peak) peak = a
                sum += a
                count++
            }
        }
        rec.stop()
        rec.release()
        return "peak=$peak avg=${sum / maxOf(count, 1)} samples=$count"
    }
}
