package dev.ambient.translate

import android.util.Log
import dev.ambient.translate.core.AmbientCore
import org.json.JSONArray
import org.json.JSONObject

/**
 * P8 full-contract translation pipeline for Android: the SAME
 * TranslationSegment / ProtectedSpan / RenderPlan / QualityGuard path
 * as the desktop broker, driven through the UniFFI facade
 * (analyze -> prepare -> local NMT -> accept). Android only owns the
 * WebView, bridge, lifecycle, and rendering.
 */
object ContractPipeline {
    private const val TAG = "AmbientReader"

    data class SegmentResult(
        val id: String,
        val action: String,
        val original: String,
        val rendered: String,
        val runs: List<Run>,
        val usedFallback: Boolean,
        val error: String?,
    ) {
        data class Run(val text: String, val isProtected: Boolean)
    }

    /** Provider stats for the dynamic-DOM no-retranslate check. */
    @Volatile var nmtCalls: Int = 0
        private set

    fun resetStats() { nmtCalls = 0 }

    /**
     * Translate one DOM segment through the full shared-core contract.
     * KEEP/BLOCK segments return the original rendered as protected.
     */
    fun translate(dom: ReaderWebViewBridge.DomSegment, sessionId: String): SegmentResult {
        val core = TranslateEngine.core()
        val segJson = TranslateEngine.buildSegmentJsonFor(dom, sessionId)
        val original = dom.text

        // 1. analyze (decision engine: sensitivity, protection, class)
        val action = try {
            val env = JSONObject(core.analyzeJson(segJson))
            if (env.optBoolean("ok")) {
                env.getJSONObject("report").optString("action", "?")
            } else {
                return keep(dom.id, original, env.optJSONObject("error")?.optString("code") ?: "analyze-error")
            }
        } catch (e: Exception) {
            return keep(dom.id, original, "analyze-exception")
        }
        if (action != "TRANSLATE" && action != "PARTIAL_TRANSLATE") {
            return keep(dom.id, original, action)
        }

        // 2. prepare (protected tokenization with nonces)
        val requestJson = try {
            val input = JSONObject().apply {
                put("requestId", "p8-${System.nanoTime()}")
                put("profileId", "android-cpu-baseline")
                put("segments", JSONArray().put(JSONObject(segJson)))
                put("capabilities", capabilitiesJson())
                put("glossarySnapshotId", "gloss-v1")
                put("deadlineMonoMs", 0)
                put("policyVersion", "pv1")
            }
            val env = JSONObject(core.prepareJson(input.toString()))
            if (!env.optBoolean("ok")) {
                return keep(dom.id, original, env.optJSONObject("error")?.optString("code") ?: "prepare-error")
            }
            env.getJSONObject("request")
        } catch (e: Exception) {
            return keep(dom.id, original, "prepare-exception")
        }

        // 3. local NMT over the nonce-bearing run text
        val runText = requestJson.getJSONArray("preparedRuns").getJSONObject(0).optString("text")
        val nmt = try {
            nmtCalls++
            OnnxNmtEngine.translate(runText, core)
        } catch (e: Exception) {
            Log.w(TAG, "nmt failed", e)
            null
        }
        if (nmt == null || nmt.text.isBlank()) {
            return keep(dom.id, original, "nmt-failed")
        }
        val providerText = core.foldRepetition(nmt.text)

        // 4. accept -> RenderPlan (restore + QualityGuard inside)
        return try {
            val response = JSONObject().apply {
                put("requestId", requestJson.optString("requestId"))
                put("providerId", "ort-opus-en-zh")
                put("modelRevision", "opus-mt-en-zh@onnx-int8")
                put("segments", JSONArray().put(JSONObject().apply {
                    put("id", dom.id)
                    put("sourceRevision", 1)
                    put("textOrRuns", providerText)
                    put("status", "OK")
                }))
            }
            val acceptIn = JSONObject().apply {
                put("response", response)
                put("request", requestJson)
                put("originals", JSONArray().put(JSONObject(segJson)))
                put("mode", "REPLACE_TEXT")
            }
            val env = JSONObject(core.acceptJson(acceptIn.toString()))
            if (env.optBoolean("ok")) {
                val plan = env.getJSONArray("plans").getJSONObject(0)
                val runsArr = plan.getJSONArray("runs")
                val runs = (0 until runsArr.length()).map {
                    val r = runsArr.getJSONObject(it)
                    SegmentResult.Run(r.getString("text"), r.getBoolean("isProtected"))
                }
                val rendered = runs.joinToString("") { run -> run.text }
                SegmentResult(dom.id, action, original, rendered, runs, false, null)
            } else {
                // QualityGuard rejection: fall back to the original,
                // exactly like the broker's safe-subspan path.
                keep(dom.id, original, env.optJSONObject("error")?.optString("code") ?: "guard-reject")
            }
        } catch (e: Exception) {
            keep(dom.id, original, "accept-exception")
        }
    }

    private fun keep(id: String, original: String, action: String) = SegmentResult(
        id = id, action = action, original = original,
        rendered = original,
        runs = listOf(SegmentResult.Run(original, true)),
        usedFallback = true, error = action,
    )

    private fun capabilitiesJson(): JSONObject = JSONObject().apply {
        put("providerId", "ort-opus-en-zh")
        put("languages", JSONArray().put("en").put("zh-Hans"))
        put("offline", true)
        put("supportsContext", false)
        put("supportsStructuredTokens", true)
        put("supportsPartial", false)
        put("maxInputTokens", 256)
        put("maxBatchBytes", 16384)
        put("modelRevision", "opus-mt-en-zh@onnx-int8")
        put("licenseStatus", "APPROVED")
    }
}
