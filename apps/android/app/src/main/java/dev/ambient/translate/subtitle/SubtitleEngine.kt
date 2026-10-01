package dev.ambient.translate.subtitle

import android.content.Context
import android.util.Log
import dev.ambient.translate.OnnxNmtEngine
import dev.ambient.translate.TranslateEngine
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Production wiring of the P10 subtitle chain (the Windows-P0
 * discipline: engines exist, THIS is the product glue that runs
 * them in the app process — no test harnesses).
 *
 * Models ship in assets and are copied to filesDir on first use
 * (same policy as the NMT path): a plain APK install has a working
 * chain with no external files.
 *
 *   MicrophoneSource / PlaybackCaptureSource
 *     -> SileroVad -> KaldiFbank -> ZipformerAsrEngine (int8)
 *     -> SubtitleStateMachine -> PartialTranslationScheduler
 *     -> OnnxNmtEngine (Rust-core tokenizer) -> renderer
 */
object SubtitleEngine {

    private const val TAG = "AmbientSubtitle"
    private const val SESSION_ID = "android-subtitle"

    private val initializing = AtomicBoolean(false)
    @Volatile private var pipeline: SubtitlePipeline? = null
    @Volatile private var asrEngine: ZipformerAsrEngine? = null
    @Volatile private var vad: SileroVad? = null
    @Volatile private var nmtReady = false

    /** Latest rendered line for the in-app view (thread-safe read). */
    @Volatile var lastEnglish: String = ""
        private set
    @Volatile var lastChinese: String = ""
        private set
    @Volatile var lastWasFinal: Boolean = false
        private set

    /** Listener notified on the UI-ish thread contract (callers poll
     * or post; the pipeline calls translate synchronously on its
     * capture thread, so we only cache + notify here). */
    var onLine: ((english: String, chinese: String, isFinal: Boolean) -> Unit)? = null

    val isReady: Boolean get() = pipeline != null && nmtReady

    /**
     * Copy models from assets to filesDir and build the pipeline.
     * Heavy (model load); call from a background thread. Returns
     * null on success or a human-readable failure reason.
     */
    fun initialize(context: Context): String? {
        if (isReady) return null
        if (!initializing.compareAndSet(false, true)) {
            return null // concurrent init: the other thread owns it
        }
        try {
            val appContext = context.applicationContext
            // ---- ASR + VAD models (assets -> filesDir) ----
            val asrDir = ensureAssetModels(appContext, "models/asr", listOf(
                "encoder.int8.onnx", "decoder.int8.onnx",
                "joiner.int8.onnx", "tokens.txt"))
            val vadDir = ensureAssetModels(appContext, "models/vad", listOf("silero_vad.onnx"))
            // ---- NMT models (same policy as TranslateEngine) ----
            val nmtDir = File(appContext.filesDir, "models-nmt")
            val nmtNeeded = listOf(
                "encoder_model.onnx", "decoder_model.onnx",
                "source.spm", "target.spm", "vocab.json")
            for (name in nmtNeeded) {
                val out = nmtDir.resolve(name)
                if (out.isFile) continue
                nmtDir.mkdirs()
                appContext.assets.open("models/$name").use { input ->
                    out.outputStream().use { output -> input.copyTo(output) }
                }
            }

            val engine = ZipformerAsrEngine(
                File(asrDir, "encoder.int8.onnx").readBytes(),
                File(asrDir, "decoder.int8.onnx").readBytes(),
                File(asrDir, "joiner.int8.onnx").readBytes(),
                File(asrDir, "tokens.txt").readText(),
            )
            val silero = SileroVad(File(vadDir, "silero_vad.onnx").readBytes())
            if (!OnnxNmtEngine.isReady) {
                TranslateEngine.core() // load .so + Rust core first
                OnnxNmtEngine.initialize(nmtDir, TranslateEngine.core())
            }
            nmtReady = OnnxNmtEngine.isReady

            var lastFull = ""
            val p = SubtitlePipeline(
                vad = object : SubtitlePipeline.VadGate {
                    override fun process(samples: ShortArray, count: Int, nowMs: Long) =
                        silero.process(samples, count, nowMs)
                    override fun reset() = silero.reset()
                },
                asr = object : SubtitlePipeline.AsrEngine {
                    override fun feedWindow(frames: Array<FloatArray>, processedLens: Long): String {
                        engine.feedWindow(frames, processedLens)
                        val full = engine.transcript()
                        val delta = if (full.length > lastFull.length) full.substring(lastFull.length) else ""
                        lastFull = full
                        return delta
                    }
                    override fun reset() { lastFull = ""; engine.reset() }
                    override fun close() = engine.close()
                },
                translator = { en -> OnnxNmtEngine.translate(en, TranslateEngine.core()).text },
                renderer = object : SubtitlePipeline.SubtitleRenderer {
                    override fun onSubtitle(english: String, chinese: String, bilingual: Boolean, isFinal: Boolean) {
                        lastEnglish = english
                        lastChinese = chinese
                        lastWasFinal = isFinal
                        onLine?.invoke(english, chinese, isFinal)
                    }
                    override fun clear() {
                        lastEnglish = ""
                        lastChinese = ""
                        lastWasFinal = false
                    }
                },
            )
            asrEngine = engine
            vad = silero
            pipeline = p
            Log.i(TAG, "subtitle engine ready (asr+vad+nmt)")
            return null
        } catch (t: Throwable) {
            Log.e(TAG, "engine init failed", t)
            return t.message ?: "初始化失败"
        } finally {
            initializing.set(false)
        }
    }

    /** Start capture from the microphone (RECORD_AUDIO must already
     * be granted — the UI owns the runtime request). Returns false
     * when permission/engine is missing. */
    fun startMicrophone(context: Context): Boolean {
        val p = pipeline ?: return false
        if (!nmtReady) return false
        val source = MicrophoneSource(context.applicationContext)
        val ok = source.start(object : AudioSource.Listener {
            var reads = 0
            var peak = 0
            override fun onPcm(buffer: ShortArray, frameCount: Int) {
                reads += 1
                for (i in 0 until frameCount) {
                    val a = Math.abs(buffer[i].toInt())
                    if (a > peak) peak = a
                }
                if (reads % 50 == 0) {
                    Log.i(TAG, "mic reads=$reads peak=$peak")
                    peak = 0
                }
                p.onPcm(buffer, frameCount)
            }
            override fun onBoundary(boundary: CaptureBoundary, detail: String) {
                Log.i(TAG, "boundary=$boundary detail=$detail")
                p.onBoundary(boundary, detail)
            }
        })
        if (ok) {
            activeSource = source
        }
        return ok
    }

    @Volatile private var activeSource: AudioSource? = null

    /** Playback-capture leg (MediaProjection consent obtained by the
     * service); captures device playback into the same pipeline. */
    fun startPlaybackCapture(context: Context, projection: android.media.projection.MediaProjection): Boolean {
        val p = pipeline ?: return false
        if (!nmtReady) return false
        val source = PlaybackCaptureSource(context.applicationContext, projection)
        val ok = source.start(object : AudioSource.Listener {
            var reads = 0
            var peak = 0
            override fun onPcm(buffer: ShortArray, frameCount: Int) {
                reads += 1
                for (i in 0 until frameCount) {
                    val a = Math.abs(buffer[i].toInt())
                    if (a > peak) peak = a
                }
                if (reads % 50 == 0) {
                    Log.i(TAG, "playback reads=$reads peak=$peak")
                    peak = 0
                }
                p.onPcm(buffer, frameCount)
            }
            override fun onBoundary(boundary: CaptureBoundary, detail: String) {
                Log.i(TAG, "boundary=$boundary detail=$detail")
                p.onBoundary(boundary, detail)
            }
        })
        if (ok) {
            activeSource = source
        }
        return ok
    }

    /** Stop capture and close the utterance; the engine stays warm. */
    fun stop() {
        activeSource?.stop()
        activeSource = null
        pipeline?.stopSession()
    }

    private fun ensureAssetModels(context: Context, assetDir: String, names: List<String>): File {
        val dest = File(context.filesDir, assetDir.substringAfter("models/").let { "models-$it" })
        val marker = dest.resolve(names.last())
        if (!marker.isFile) {
            dest.mkdirs()
            for (name in names) {
                val out = dest.resolve(name)
                if (out.isFile) continue
                context.assets.open("$assetDir/$name").use { input ->
                    out.outputStream().use { output -> input.copyTo(output) }
                }
            }
        }
        return dest
    }
}
