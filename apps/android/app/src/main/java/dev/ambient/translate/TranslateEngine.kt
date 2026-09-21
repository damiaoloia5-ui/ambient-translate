package dev.ambient.translate

import android.util.Log
import dev.ambient.translate.core.AmbientCore
import org.json.JSONArray
import org.json.JSONObject

/**
 * P8 on-device engine: loads the Rust translation core via UniFFI and runs
 * the real decision pipeline (validate + analyze) over extracted DOM
 * segments. All calls stay on-device; nothing leaves the process.
 *
 * The local NMT provider (P8-NMT) is not wired yet; this stage proves the
 * Rust core executes on Android with contract-faithful segments.
 */
object TranslateEngine {
    private const val TAG = "AmbientReader"
    private const val SESSION_ID = "android-reader"

    @Volatile
    private var core: AmbientCore? = null

    /** Load the .so and the Rust core; safe to call from any thread. */
    fun core(): AmbientCore {
        return core ?: synchronized(this) {
            core ?: AmbientCore().also {
                core = it
                Log.i(TAG, "Rust core loaded, contract=${it.contractVersion()}")
            }
        }
    }

    data class AnalyzedSegment(
        val id: String,
        val rawText: String,
        val action: String,
        val kind: String,
        val role: String,
        val protectedCount: Int,
        val ok: Boolean,
        val error: String?,
    )

    /**
     * Build a contract-faithful TranslationSegment JSON from a DOM segment
     * and run it through the Rust analyze pipeline.
     */
    fun analyze(dom: ReaderWebViewBridge.DomSegment, sessionId: String = SESSION_ID): AnalyzedSegment {
        val text = dom.text
        val segmentJson = buildSegmentJson(dom, text, sessionId)
        return try {
            val envelope = JSONObject(core().analyzeJson(segmentJson))
            if (envelope.optBoolean("ok")) {
                val report = envelope.getJSONObject("report")
                AnalyzedSegment(
                    id = dom.id,
                    rawText = text,
                    action = report.optString("action", "?"),
                    kind = if (dom.isProtected) "MIXED_CONTENT" else "PROSE",
                    role = dom.role,
                    protectedCount = if (report.optLong("coveredBytes", 0) > 0) 1 else 0,
                    ok = true,
                    error = null,
                )
            } else {
                AnalyzedSegment(dom.id, text, "ERROR", "?", "?", 0, false, envelope.optString("error", "unknown"))
            }
        } catch (e: Exception) {
            AnalyzedSegment(dom.id, text, "EXCEPTION", "?", "?", 0, false, e.message)
        }
    }

    fun analyzeAll(segments: List<ReaderWebViewBridge.DomSegment>): List<AnalyzedSegment> {
        return segments.map { analyze(it) }
    }

    /** Expose the contract-faithful segment JSON builder (shared with
     * ContractPipeline). */
    fun buildSegmentJsonFor(dom: ReaderWebViewBridge.DomSegment, sessionId: String): String =
        buildSegmentJson(dom, dom.text, sessionId)

    /**
     * Initialize the on-device ONNX NMT (models under modelDir). Safe
     * to call repeatedly. Throws on missing/corrupt models.
     */
    fun initializeNmt(modelDir: java.io.File) {
        OnnxNmtEngine.initialize(modelDir, core())
    }

    val nmtReady: Boolean get() = OnnxNmtEngine.isReady

    /** Translate one segment through the on-device NMT; null when the
     * engine is not ready or translation fails. */
    fun nmtTranslate(text: String): OnnxNmtEngine.NmtResult? {
        if (!OnnxNmtEngine.isReady) return null
        return try {
            OnnxNmtEngine.translate(text, core())
        } catch (e: Exception) {
            Log.w(TAG, "nmt translate failed", e)
            null
        }
    }

    private fun buildSegmentJson(dom: ReaderWebViewBridge.DomSegment, text: String, sessionId: String): String {
        val role = when (dom.role) {
            "HEADING" -> "HEADING"
            "NAVIGATION" -> "NAVIGATION"
            "BUTTON" -> "BUTTON"
            else -> "BODY"
        }
        val byteLen = text.toByteArray(Charsets.UTF_8).size
        val segment = JSONObject().apply {
            put("schemaVersion", "1.0")
            put("id", dom.id)
            put("stableKey", "dom:$sessionId:${dom.id}")
            put("sessionId", sessionId)
            put("documentEpoch", 1)
            put("revision", 1)
            put("sourceType", "DOM")
            put("sourceLanguage", JSONObject().apply {
                put("tag", "en")
                put("status", "EXPLICIT")
                put("confidence", 1.0)
            })
            put("targetLanguage", "zh-Hans")
            put("rawText", text)
            put("normalizedText", text)
            put("normalizationMap", JSONArray().put(JSONObject().apply {
                put("normalizedStart", 0)
                put("normalizedEnd", byteLen)
                put("rawStart", 0)
                put("rawEnd", byteLen)
                put("kind", "IDENTITY")
            }))
            put("semantic", JSONObject().apply {
                put("kind", if (dom.isProtected) "MIXED_CONTENT" else "PROSE")
                put("role", role)
                put("entityType", JSONObject.NULL)
                put("confidence", 0.9)
                put("evidence", JSONArray().put("dom-extraction"))
            })
            put("protectedSpans", JSONArray())
            put("contextRef", JSONObject().apply {
                put("groupId", "doc:$sessionId")
                put("version", 1)
                put("beforeIds", JSONArray())
                put("afterIds", JSONArray())
            })
            put("observedAtUtc", java.time.Instant.now().toString())
            put("capturedAtMonoMs", android.os.SystemClock.uptimeMillis())
            put("renderHint", "REPLACE_TEXT")
            put("sensitive", JSONObject().apply {
                put("status", "SAFE")
                put("reasons", JSONArray())
                put("scope", "")
            })
        }
        return segment.toString()
    }
}
