package dev.ambient.translate.subtitle

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import java.nio.FloatBuffer
import java.nio.LongBuffer

/**
 * P10 B9 Silero VAD on ORT Android — a faithful port of the P6
 * Windows implementation (apps/windows/Subtitle/SileroVad.cs), which
 * established the two load-bearing details:
 *
 *  - the model input is 576 = 64 context + 512 NEW samples; without
 *    the prepended 64-sample context, probabilities collapse (~0.002)
 *  - LSTM state [2,1,128] carries between inferences; Reset() on
 *    stream restart.
 *
 * Same model artifact (silero-vad.onnx, MIT), same behavior profile
 * as the desktop DEFAULT VAD.
 */
class SileroVad(modelBytes: ByteArray, threshold: Double = 0.5, hangoverMs: Long = 300) {

    private val env: OrtEnvironment = OrtEnvironment.getEnvironment()
    private val session: OrtSession
    private var state: FloatArray = FloatArray(2 * 1 * 128)
    private val srValue = LongArray(1)

    @Volatile var threshold: Double = threshold
    private val hangover = hangoverMs
    private var lastVoiceMs = 0L
    private var everVoiced = false

    private val newSamples = 512
    private val contextSamples = 64
    private val pending = FloatArray(newSamples)
    private var pendingCount = 0
    private val context = FloatArray(contextSamples)

    init {
        srValue[0] = 16000L
        session = env.createSession(modelBytes)
    }

    /** Reset the LSTM state and context (device change / restart). */
    fun reset() {
        state = FloatArray(2 * 1 * 128)
        pendingCount = 0
        context.fill(0f)
        everVoiced = false
        lastVoiceMs = 0
    }

    fun close() {
        session.close()
    }

    /**
     * Feed PCM16 samples; returns whether the window is voiced
     * (threshold or hangover), matching the desktop IVad contract.
     */
    fun process(samples: ShortArray, count: Int = samples.size, nowMs: Long): Boolean {
        var maxProb = 0.0
        for (i in 0 until count) {
            pending[pendingCount++] = samples[i] / 32768f
            if (pendingCount == newSamples) {
                maxProb = maxOf(maxProb, infer())
                pendingCount = 0
            }
        }
        val voiced = maxProb >= threshold
        if (voiced) {
            lastVoiceMs = nowMs
            everVoiced = true
            return true
        }
        return everVoiced && nowMs - lastVoiceMs < hangover
    }

    private fun infer(): Double {
        val input = FloatArray(contextSamples + newSamples)
        System.arraycopy(context, 0, input, 0, contextSamples)
        System.arraycopy(pending, 0, input, contextSamples, newSamples)

        val inputShape = longArrayOf(1, input.size.toLong())
        val stateShape = longArrayOf(2, 1, 128)
        val srShape = longArrayOf(1)

        OnnxTensor.createTensor(env, FloatBuffer.wrap(input), inputShape).use { tInput ->
            OnnxTensor.createTensor(env, FloatBuffer.wrap(state), stateShape).use { tState ->
                OnnxTensor.createTensor(env, LongBuffer.wrap(srValue), srShape).use { tSr ->
                    session.run(
                        mapOf("input" to tInput, "state" to tState, "sr" to tSr)
                    ).use { result ->
                        @Suppress("UNCHECKED_CAST")
                        val output = (result.get(0).value as Array<FloatArray>)[0][0]
                        val stateN = result.get(1).value
                        copyState(stateN)
                        return output.toDouble()
                    }
                }
            }
        }
    }

    private fun copyState(stateN: Any?) {
        // stateN arrives as Array(2){ Array(1){ FloatArray(128) } }
        val outer = stateN as? Array<*> ?: return
        for (i in 0 until minOf(2, outer.size)) {
            val mid = outer[i] as? Array<*> ?: continue
            val inner = mid.getOrNull(0) as? FloatArray ?: continue
            System.arraycopy(inner, 0, state, i * 128, minOf(128, inner.size))
        }
    }
}
