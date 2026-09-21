package dev.ambient.translate

import android.util.Log
import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import dev.ambient.translate.core.AmbientCore
import java.io.File
import java.nio.LongBuffer

/**
 * P8 on-device NMT: opus-mt-en-zh exported to ONNX (encoder/decoder,
 * dynamic int8) and executed by ONNX Runtime Android — fully local,
 * no PC, no cloud. Tokenization goes through the SAME pure-Rust spm
 * as the desktop pipeline via UniFFI (ID-level parity requirement,
 * docs/12).
 *
 * Decoder loop is cache-free (re-feeds the growing prefix through the
 * decoder each step) — correctness first; KV-cache tuning follows the
 * on-device measurement.
 */
object OnnxNmtEngine {
    private const val TAG = "AmbientReader"
    private const val MAX_DECODER_STEPS = 128
    private const val MARIAN_EOS: Long = 0L // </s>
    private const val MARIAN_DECODE_START: Long = 65000L // pad = decoder_start_token_id

    @Volatile private var initialized = false
    private lateinit var env: OrtEnvironment
    private var encoderSession: OrtSession? = null
    private var decoderSession: OrtSession? = null
    private var spmSource: ULong = 0u
    private var spmTarget: ULong = 0u
    private var pieceToVocab: Map<String, Long> = emptyMap()
    private var vocabToPiece: List<String> = emptyList()
    var modelLoadMs: Long = 0
        private set

    data class NmtResult(val text: String, val decodeSteps: Int, val elapsedMs: Long)

    fun initialize(modelDir: File, core: AmbientCore) {
        if (initialized) return
        val t0 = android.os.SystemClock.elapsedRealtime()
        env = OrtEnvironment.getEnvironment()
        val opts = OrtSession.SessionOptions().apply {
            setIntraOpNumThreads(2)
        }
        encoderSession = env.createSession(File(modelDir, "encoder_model.onnx").absolutePath, opts)
        decoderSession = env.createSession(File(modelDir, "decoder_model.onnx").absolutePath, opts)
        spmSource = core.spmLoad(File(modelDir, "source.spm").readBytes()).toULong()
        spmTarget = core.spmLoad(File(modelDir, "target.spm").readBytes()).toULong()
        require(spmSource != 0uL && spmTarget != 0uL) { "spm load failed" }
        // Marian vocab.json: piece -> model token id. spm ids are NOT
        // vocab ids; the ONNX model consumes vocab.json indices.
        val vocab = org.json.JSONObject(File(modelDir, "vocab.json").readText())
        val p2v = HashMap<String, Long>(vocab.length())
        var idMax = -1L
        for (key in vocab.keys()) {
            val id = vocab.getLong(key)
            p2v[key] = id
            if (id > idMax) idMax = id
        }
        val v2p = arrayOfNulls<String>((idMax + 1).toInt())
        for ((k, v) in p2v) v2p[v.toInt()] = k
        pieceToVocab = p2v
        vocabToPiece = v2p.map { it ?: "<unk>" }
        modelLoadMs = android.os.SystemClock.elapsedRealtime() - t0
        initialized = true
        Log.i(TAG, "NMT ready: modelLoad=${modelLoadMs}ms vocab=${p2v.size}")
    }

    val isReady: Boolean get() = initialized

    /** Translate one English text; empty string on failure. */
    fun translate(text: String, core: AmbientCore): NmtResult {
        check(initialized) { "engine not initialized" }
        val t0 = android.os.SystemClock.elapsedRealtime()
        // pieces -> vocab ids; </s>=0 appended (Marian source conv).
        val pieces = core.spmEncodePieces(spmSource, text)
        if (pieces.isEmpty()) return NmtResult("", 0, 0)
        val unk = pieceToVocab["<unk>"] ?: 1L
        val srcIds = LongArray(pieces.size + 1)
        for (i in pieces.indices) {
            srcIds[i] = pieceToVocab[pieces[i]] ?: unk
        }
        srcIds[srcIds.size - 1] = MARIAN_EOS

        val srcShape = longArrayOf(1, srcIds.size.toLong())
        val mask = LongArray(srcIds.size) { 1L }

        // ---- encoder ----
        val hidden: Array<Array<FloatArray>> = encoderSession!!.let { s ->
            OnnxTensor.createTensor(env, LongBuffer.wrap(srcIds), srcShape).use { tIds ->
                OnnxTensor.createTensor(env, LongBuffer.wrap(mask), srcShape).use { tMask ->
                    s.run(mapOf("input_ids" to tIds, "attention_mask" to tMask))
                }
            }
        }.use { out ->
            @Suppress("UNCHECKED_CAST")
            out[0].value as Array<Array<FloatArray>>
        }
        val hiddenDim = hidden[0][0].size.toLong()
        val hiddenShape = longArrayOf(1, srcIds.size.toLong(), hiddenDim)
        val hiddenBuffer = java.nio.FloatBuffer.allocate((srcIds.size * hiddenDim).toInt())
        for (row in hidden[0]) hiddenBuffer.put(row)
        hiddenBuffer.rewind()

        // ---- decoder greedy loop (no cache; re-feed prefix) ----
        val generated = mutableListOf(MARIAN_DECODE_START)
        var steps = 0
        while (steps < MAX_DECODER_STEPS) {
            steps++
            val dIds = generated.toLongArray()
            val dShape = longArrayOf(1, dIds.size.toLong())
            val dMask = LongArray(dIds.size) { 1L }
            val logits: Array<Array<FloatArray>> = decoderSession!!.let { s ->
                OnnxTensor.createTensor(env, LongBuffer.wrap(dIds), dShape).use { tIds ->
                    OnnxTensor.createTensor(env, LongBuffer.wrap(dMask), dShape).use { tMask ->
                        OnnxTensor.createTensor(env, LongBuffer.wrap(mask), srcShape).use { tEncMask ->
                            OnnxTensor.createTensor(env, hiddenBuffer, hiddenShape).use { tHidden ->
                                s.run(mapOf(
                                    "decoder_input_ids" to tIds,
                                    "decoder_attention_mask" to tMask,
                                    "encoder_attention_mask" to tEncMask,
                                    "encoder_hidden_states" to tHidden,
                                ))
                            }
                        }
                    }
                }
            }.use { out ->
                @Suppress("UNCHECKED_CAST")
                out[0].value as Array<Array<FloatArray>>
            }
            val last = logits[0][logits[0].size - 1]
            var best = 0
            var bestV = -Float.MAX_VALUE
            for (c in last.indices) {
                if (last[c] > bestV) {
                    bestV = last[c]
                    best = c
                }
            }
            if (best.toLong() == MARIAN_EOS) break // </s> reached
            generated.add(best.toLong())
        }
        // Detokenize: vocab ids -> pieces -> text (▁ -> space).
        val outPieces = generated.drop(1).map { vocabToPiece.getOrNull(it.toInt()) ?: "<unk>" }
        val decoded = outPieces.joinToString("")
            .replace("\u2581", " ")
            .replace("</s>", "")
            .replace("<pad>", "")
            .trim()
        val elapsed = android.os.SystemClock.elapsedRealtime() - t0
        return NmtResult(decoded, steps, elapsed)
    }
}
