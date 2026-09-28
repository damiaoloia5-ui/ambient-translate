package dev.ambient.translate.subtitle

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.sqrt

/**
 * P10 B10 streaming 80-dim fbank — a Kotlin port of the feature chain
 * validated token-for-token against desktop sherpa-onnx 1.13.8 on the
 * local streaming-zipformer model (tools/e2e/p10_zipformer_protocol.py,
 * transcript-exact 2026-09-26):
 *
 *   PCM16/32768 -> per-frame: reflection-padded window (snip_edges
 *   =false, start = t*160-120), remove DC, preemphasize 0.97 (first
 *   sample *= 1-0.97), povey window, 512-point RFFT power spectrum,
 *   80-bin slaney-mel filterbank (Hz-linear ramps, no norm; low=20Hz,
 *   high=nyquist-400Hz), natural log.
 *
 * Pure Kotlin (JVM-testable); frames stream in and are consumed in
 * overlapping 45-frame windows by the zipformer engine.
 */
class KaldiFbank(
    private val sampleRate: Int = 16000,
    private val numBins: Int = 80,
) {
    companion object {
        const val FRAME_SHIFT = 160
        const val FRAME_LENGTH = 400
        const val FFT_SIZE = 512
        const val PREEMPH = 0.97
    }

    private val window = poveyWindow(FRAME_LENGTH)
    private val melBank = buildMelBank(numBins, FFT_SIZE, sampleRate, 20.0, sampleRate / 2.0 - 400.0)
    private val fftBins = FFT_SIZE / 2 + 1

    private val pcm = ArrayList<Float>(16000 * 4)
    private var framesComputed = 0

    fun acceptPcm(samples: ShortArray, count: Int = samples.size) {
        for (i in 0 until count) pcm.add(samples[i] / 32768f)
    }

    fun acceptPcm16(samples: FloatArray, count: Int = samples.size) {
        for (i in 0 until count) pcm.add(samples[i])
    }

    /** knf snip_edges=false frame count: (N + shift/2) / shift. */
    fun numFramesReady(): Int = maxOf(0, (pcm.size + FRAME_SHIFT / 2) / FRAME_SHIFT)

    fun getFrame(t: Int): FloatArray {
        val start = t * FRAME_SHIFT + FRAME_SHIFT / 2 - FRAME_LENGTH / 2
        val x = FloatArray(FRAME_LENGTH)
        val n = pcm.size
        for (i in 0 until FRAME_LENGTH) {
            var idx = start + i
            // knf reflection: -1 -> 0, -2 -> 1; n -> n-1, n+1 -> n-2
            while (idx < 0 || idx >= n) {
                idx = if (idx < 0) -idx - 1 else 2 * n - 1 - idx
            }
            x[i] = pcm[idx]
        }
        // remove DC
        var mean = 0.0
        for (v in x) mean += v
        mean /= FRAME_LENGTH
        for (i in 0 until FRAME_LENGTH) x[i] = (x[i] - mean).toFloat()
        // preemphasize
        for (i in FRAME_LENGTH - 1 downTo 1) x[i] -= (PREEMPH * x[i - 1]).toFloat()
        x[0] -= (PREEMPH * x[0]).toFloat()
        // window
        for (i in 0 until FRAME_LENGTH) x[i] *= window[i]
        // power spectrum (radix-2 real FFT)
        val re = FloatArray(FFT_SIZE)
        val im = FloatArray(FFT_SIZE)
        System.arraycopy(x, 0, re, 0, FRAME_LENGTH)
        fft(re, im)
        val power = DoubleArray(fftBins)
        for (k in 0 until fftBins) power[k] = re[k].toDouble() * re[k] + im[k].toDouble() * im[k]
        // mel + log
        val out = FloatArray(numBins)
        for (b in 0 until numBins) {
            var e = 0.0
            val row = melBank[b]
            for (k in 0 until fftBins) e += row[k] * power[k]
            out[b] = kotlin.math.ln(maxOf(e, 1e-10)).toFloat()
        }
        framesComputed = maxOf(framesComputed, t + 1)
        return out
    }

    fun reset() {
        pcm.clear()
        framesComputed = 0
    }

    // ---------------------------------------------------------- DSP

    private fun poveyWindow(n: Int): FloatArray {
        val w = FloatArray(n)
        val a = 2.0 * PI / (n - 1)
        for (i in 0 until n) {
            val b = 0.5 - 0.5 * cos(a * i)
            w[i] = b.pow(0.85).toFloat()
        }
        return w
    }

    /** In-place iterative radix-2 FFT on separate re/im arrays. */
    private fun fft(re: FloatArray, im: FloatArray) {
        val n = re.size
        // bit reversal
        var j = 0
        for (i in 1 until n) {
            var bit = n shr 1
            while (j and bit != 0) {
                j = j xor bit
                bit = bit shr 1
            }
            j = j xor bit
            if (i < j) {
                var t = re[i]; re[i] = re[j]; re[j] = t
                t = im[i]; im[i] = im[j]; im[j] = t
            }
        }
        var len = 2
        while (len <= n) {
            val ang = -2.0 * PI / len
            val wr = cos(ang).toFloat()
            val wi = sin(ang).toFloat()
            var i = 0
            while (i < n) {
                var curR = 1f
                var curI = 0f
                for (k in 0 until len / 2) {
                    val ur = re[i + k]
                    val ui = im[i + k]
                    val vr = re[i + k + len / 2] * curR - im[i + k + len / 2] * curI
                    val vi = re[i + k + len / 2] * curI + im[i + k + len / 2] * curR
                    re[i + k] = ur + vr
                    im[i + k] = ui + vi
                    re[i + k + len / 2] = ur - vr
                    im[i + k + len / 2] = ui - vi
                    val nr = curR * wr - curI * wi
                    curI = curR * wi + curI * wr
                    curR = nr
                }
                i += len
            }
            len = len shl 1
        }
    }

    private fun sin(x: Double) = kotlin.math.sin(x)
    private fun cos(x: Double) = kotlin.math.cos(x)

    // slaney mel (kaldi-native-fbank): linear 3/200*f below 1kHz
    private fun slaneyMel(f: Double): Double =
        if (f < 1000.0) f * 3.0 / 200.0
        else 15.0 + (27.0 / ln(6.4)) * ln(f / 1000.0)

    private fun invSlaneyMel(m: Double): Double =
        if (m < 15.0) m * 200.0 / 3.0
        else 1000.0 * exp((ln(6.4) / 27.0) * (m - 15.0))

    /**
     * knf mel-computations.cc slaney filterbank: slaney-mel-spaced
     * vertices, Hz-linear triangular ramps, NO norm (validated
     * against sherpa transcript match).
     */
    private fun buildMelBank(
        bins: Int, fftSize: Int, sr: Int, lowHz: Double, highHz: Double,
    ): Array<DoubleArray> {
        val numFftBins = fftSize / 2 + 1
        val mLow = slaneyMel(lowHz)
        val mHigh = slaneyMel(highHz)
        val delta = (mHigh - mLow) / (bins + 1)
        val binWidth = sr.toDouble() / fftSize
        val bank = Array(bins) { DoubleArray(numFftBins) }
        for (b in 0 until bins) {
            val leftHz = invSlaneyMel(mLow + b * delta)
            val centerHz = invSlaneyMel(mLow + (b + 1) * delta)
            val rightHz = invSlaneyMel(mLow + (b + 2) * delta)
            for (k in 0 until numFftBins) {
                val hz = binWidth * k
                if (hz > leftHz && hz < rightHz) {
                    bank[b][k] = if (hz <= centerHz) {
                        (hz - leftHz) / (centerHz - leftHz)
                    } else {
                        (rightHz - hz) / (rightHz - centerHz)
                    }
                }
            }
        }
        return bank
    }
}
