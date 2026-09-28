package dev.ambient.translate.subtitle

import ai.onnxruntime.NodeInfo
import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import ai.onnxruntime.TensorInfo
import java.nio.FloatBuffer
import java.nio.LongBuffer

/**
 * P10 B10 streaming zipformer transducer on ORT — the protocol
 * recovered from sherpa-onnx 1.13.8 sources and validated
 * transcript-exact against the desktop reference (see
 * tools/e2e/p10_zipformer_protocol.py):
 *
 *  - encoder: 45-frame feature windows with a 13-frame overlap
 *    (window [32k, 32k+45)), processed_lens = 32k, cached_* states
 *    fed back from new_* outputs by name
 *  - greedy decode: decoder input = last 2 tokens seeded [-1, 0];
 *    ONE joiner evaluation per encoder frame (max one token; blank=0
 *    and unk=2 both advance without emitting)
 *  - detokenize: sentencepiece ▁ -> space
 *
 * Model: sherpa-zipformer-en-2023-06-26 int8 (Apache-2.0, license
 * verified 2026-09-21 before download; manifest
 * models/manifests/sherpa-zipformer-en-2023-06-26.json).
 */
class ZipformerAsrEngine(
    encoderBytes: ByteArray,
    decoderBytes: ByteArray,
    joinerBytes: ByteArray,
    tokensText: String,
) : AutoCloseable {

    companion object {
        const val CHUNK_FRAMES = 45   // T
        const val CHUNK_SHIFT = 32    // decode_chunk_len
        const val FEATURE_DIM = 80
        const val BLANK = 0
        const val UNK = 2
    }

    /** A carried encoder state (java-array value; the tensor shape
     * is inferred from the array structure on re-feed). */
    private data class StateValue(val value: Any)

    private val env: OrtEnvironment = OrtEnvironment.getEnvironment()
    private val enc: OrtSession = env.createSession(encoderBytes)
    private val dec: OrtSession = env.createSession(decoderBytes)
    private val join: OrtSession = env.createSession(joinerBytes)

    private val encInputNames: List<String> = enc.inputNames.toList()
    private val encOutputNames: List<String> = enc.outputNames.toList()
    private val inputInfo: Map<String, NodeInfo> = enc.inputInfo

    /** name -> buffer; rebuilt each chunk from new_* outputs. */
    private val states = HashMap<String, StateValue>()
    private val tokens = arrayListOf(-1, BLANK)

    private val vocab: List<String> = tokensText.split('\n')
        .filter { it.isNotBlank() }
        .map { it.split(' ')[0] }

    /** Feed one 45-frame window; returns newly emitted token ids. */
    fun feedWindow(frames: Array<FloatArray>, processedLens: Long): IntArray {
        require(frames.size == CHUNK_FRAMES) { "need $CHUNK_FRAMES frames" }
        val flat = FloatArray(CHUNK_FRAMES * FEATURE_DIM)
        for (t in 0 until CHUNK_FRAMES) {
            System.arraycopy(frames[t], 0, flat, t * FEATURE_DIM, FEATURE_DIM)
        }

        val feeds = HashMap<String, OnnxTensor>()
        try {
            feeds["x"] = OnnxTensor.createTensor(
                env, FloatBuffer.wrap(flat),
                longArrayOf(1, CHUNK_FRAMES.toLong(), FEATURE_DIM.toLong()))
            for (name in encInputNames) {
                when (name) {
                    "x" -> {}
                    "processed_lens" -> feeds[name] = OnnxTensor.createTensor(
                        env, LongBuffer.wrap(longArrayOf(processedLens)), longArrayOf(1))
                    else -> {
                        val st = states[name] ?: zeroState(name)
                        feeds[name] = OnnxTensor.createTensor(env, st.value)
                    }
                }
            }
            enc.run(feeds).use { results ->
                for (name in encOutputNames) {
                    if (name == "encoder_out") continue
                    val tensor = results.get(name).orElseThrow()
                    states[name.removePrefix("new_")] = StateValue(tensor.value)
                }
                val encTensor = results.get("encoder_out").orElseThrow()
                @Suppress("UNCHECKED_CAST")
                val encOut = encTensor.value as Array<Array<FloatArray>>
                return decodeGreedy(encOut[0])
            }
        } finally {
            feeds.values.forEach { it.close() }
        }
    }

    /** First-call state: zeros shaped from the encoder session's
     * input metadata (all cached_* inputs have static dims except N). */
    private fun zeroState(name: String): StateValue {
        val tinfo = inputInfo.getValue(name).info as TensorInfo
        val dims = tinfo.shape.map { if (it <= 0L) 1 else it.toInt() }.toIntArray()
        require(tinfo.type == ai.onnxruntime.OnnxJavaType.FLOAT) {
            "unexpected state type for $name: ${tinfo.type}"
        }
        // reflect.Array builds the PRIMITIVE multi-dim float array
        // (boxed Array<Any> is rejected by OnnxTensor.createTensor).
        return StateValue(java.lang.reflect.Array.newInstance(java.lang.Float.TYPE, *dims))
    }

    /** Greedy transducer decode over this chunk's encoder frames. */
    private fun decodeGreedy(encFrames: Array<FloatArray>): IntArray {
        val emitted = ArrayList<Int>()
        for (t in encFrames.indices) {
            val y = longArrayOf(
                tokens[tokens.size - 2].toLong(),
                tokens[tokens.size - 1].toLong())
            OnnxTensor.createTensor(env, LongBuffer.wrap(y), longArrayOf(1, 2)).use { yT ->
                dec.run(mapOf("y" to yT)).use { decOut ->
                    @Suppress("UNCHECKED_CAST")
                    val d = (decOut[0].value as Array<FloatArray>)[0]
                    decodeFrame(encFrames[t], d, emitted)
                }
            }
        }
        return emitted.toIntArray()
    }

    private fun decodeFrame(encFrame: FloatArray, decOut: FloatArray, emitted: MutableList<Int>) {
        OnnxTensor.createTensor(env, FloatBuffer.wrap(encFrame), longArrayOf(1, encFrame.size.toLong())).use { eT ->
            OnnxTensor.createTensor(env, FloatBuffer.wrap(decOut), longArrayOf(1, decOut.size.toLong())).use { dT ->
                join.run(mapOf("encoder_out" to eT, "decoder_out" to dT)).use { lg ->
                    @Suppress("UNCHECKED_CAST")
                    val logits = (lg[0].value as Array<FloatArray>)[0]
                    var best = 0
                    for (i in logits.indices) {
                        if (logits[i] > logits[best]) best = i
                    }
                    if (best != BLANK && best != UNK) {
                        emitted.add(best)
                        tokens.add(best)
                    }
                }
            }
        }
    }

    /** Current transcript (▁ -> space, seed skipped). */
    fun transcript(): String {
        val sb = StringBuilder()
        for (t in tokens) {
            if (t <= 0 || t >= vocab.size) continue
            sb.append(vocab[t])
        }
        return sb.toString().replace('\u2581', ' ').trim()
    }

    fun reset() {
        tokens.clear()
        tokens.add(-1)
        tokens.add(BLANK)
        states.clear()
    }

    override fun close() {
        enc.close()
        dec.close()
        join.close()
    }
}
