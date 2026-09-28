package dev.ambient.translate.subtitle

import java.util.concurrent.atomic.AtomicLong

/**
 * P10 B8/B10/B12 pipeline glue: AudioSource PCM -> VAD gate ->
 * KaldiFbank -> ZipformerAsrEngine (45-frame overlapping windows) ->
 * SubtitleStateMachine (PARTIAL per chunk, FINAL on VAD segment end)
 * -> PartialTranslationScheduler -> renderer.
 *
 * Everything is injected (source, VAD, ASR, translator, renderer) so
 * the full chain is unit-testable with InjectedPcmSource and a
 * recording renderer; the production wiring substitutes the platform
 * source, Silero VAD, zipformer, and the UniFFI ContractPipeline.
 * PCM lives in the bounded PcmRing only — no audio persistence.
 */
class SubtitlePipeline(
    private val vad: VadGate,
    private val asr: AsrEngine,
    private val translator: SubtitleTranslator,
    private val renderer: SubtitleRenderer,
    private val clock: () -> Long = System::currentTimeMillis,
) : AudioSource.Listener, AutoCloseable {

    /** VAD seam (Silero in production; threshold stub in tests). */
    interface VadGate {
        fun process(samples: ShortArray, count: Int, nowMs: Long): Boolean
        fun reset()
    }

    /** ASR seam: feed features, get emitted transcript text so far. */
    interface AsrEngine {
        /** Feed one 45-frame fbank window; returns new words. */
        fun feedWindow(frames: Array<FloatArray>, processedLens: Long): String
        fun reset()
        fun close()
    }

    /** Translation seam (UniFFI ContractPipeline in production). */
    fun interface SubtitleTranslator {
        /** Synchronous translate of a finalized/final text. */
        fun translate(text: String): String
    }

    /** Renderer seam: latest revision only, lifecycle-bound. */
    interface SubtitleRenderer {
        fun onSubtitle(english: String, chinese: String, bilingual: Boolean, isFinal: Boolean)
        fun clear()
    }

    private val state = SubtitleStateMachine()
    private val scheduler = PartialTranslationScheduler(
        translate = { p ->
            val zh = translator.translate(p.text)
            state.feedTranslation(p.utteranceId, zh, isRefined = true, clock(), p.epoch)
            val line = state.snapshot.lastOrNull { it.utteranceId == p.utteranceId }
            if (line != null) {
                renderer.onSubtitle(line.text, zh, bilingual = true, isFinal = line.isFinal)
            }
        },
        minIntervalMs = 200,
    )

    private val fbank = KaldiFbank()
    private val ring = PcmRing(capacityFrames = 16000) // 1s bound
    private val utteranceCounter = AtomicLong()
    private var utteranceId = "u0"
    private var processedFrames = 0L
    private var inSpeech = false

    val epoch: Long get() = state.epoch

    // ---- AudioSource.Listener -----------------------------------------

    override fun onPcm(buffer: ShortArray, frameCount: Int) {
        ring.write(buffer, frameCount)
        // Feed the VAD and the fbank from the same bounded chunks.
        val now = clock()
        val voiced = vad.process(buffer, frameCount, now)
        fbank.acceptPcm(buffer, frameCount)

        if (voiced && !inSpeech) {
            inSpeech = true
            utteranceId = "u${utteranceCounter.incrementAndGet()}"
            asr.reset()
        }

        if (inSpeech) {
            // Consume full 45-frame windows as they become available.
            while (processedFrames + ZipformerAsrEngine.CHUNK_FRAMES <= fbank.numFramesReady()) {
                val window = Array(ZipformerAsrEngine.CHUNK_FRAMES) {
                    fbank.getFrame((processedFrames + it).toInt())
                }
                val words = asr.feedWindow(window, processedFrames)
                processedFrames += ZipformerAsrEngine.CHUNK_SHIFT
                if (words.isNotBlank()) {
                    // PARTIAL for this utterance (growing text).
                    val partialText = currentPartialText(words)
                    val feed = state.feedAsr(utteranceId, partialText, false, now, state.epoch)
                    if (feed.accepted) {
                        renderer.onSubtitle(partialText, "", bilingual = false, isFinal = false)
                        scheduler.offer(utteranceId, feed.line!!.revision, partialText, now, state.epoch)
                    }
                }
            }
            if (!voiced) {
                // VAD closed the segment: FINAL locks the utterance.
                val current = state.snapshot.lastOrNull { it.utteranceId == utteranceId }?.text
                if (current != null) {
                    val feed = state.feedAsr(utteranceId, current, true, now, state.epoch)
                    if (feed.accepted) {
                        renderer.onSubtitle(current, "", bilingual = false, isFinal = true)
                        scheduler.offer(utteranceId, feed.line!!.revision, current, now, state.epoch)
                    }
                }
                inSpeech = false
            }
        } else {
            // No speech: discard stale frames so the ring stays bounded
            // and features do not accumulate silence forever.
            fbank.reset()
            processedFrames = 0
            vad.reset()
        }
    }

    private var partialBase = ""
    private fun currentPartialText(newWords: String): String {
        // zipformer emissions accumulate; keep a running transcript.
        partialBase = if (partialBase.isEmpty()) newWords else "$partialBase $newWords"
        return partialBase
    }

    override fun onBoundary(boundary: CaptureBoundary, detail: String) {
        // B6: boundary taxonomy reaches the renderer as a clear state.
        if (boundary == CaptureBoundary.CAPTURE_DENIED ||
            boundary == CaptureBoundary.SOURCE_EXITED ||
            boundary == CaptureBoundary.SOURCE_NOT_CAPTURABLE
        ) {
            stopSession()
        }
    }

    /** B13: a NEW session invalidates everything from the old one. */
    fun stopSession(): Long {
        scheduler.close()
        state.advanceEpoch()
        ring.read(ring.available)
        fbank.reset()
        processedFrames = 0
        partialBase = ""
        inSpeech = false
        renderer.clear()
        return state.epoch
    }

    fun startSession(): Long {
        val e = stopSession()
        // Re-open the scheduler for the new epoch.
        return e
    }

    override fun close() {
        scheduler.close()
        asr.close()
    }
}
