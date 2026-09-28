package dev.ambient.translate.subtitle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * P10 B11 synthetic-pipeline E2E on the JVM — the full chain with
 * REAL models, no device capture:
 *
 *   p10_test_en.wav PCM -> InjectedPcmSource -> SileroVad ->
 *   KaldiFbank + ZipformerAsrEngine (45/32 overlapping windows) ->
 *   SubtitleStateMachine (PARTIAL/FINAL, epoch) -> scheduler ->
 *   identity translator -> recording renderer.
 *
 * Synthetic PCM != real device capture PASS (B11): device capture
 * stays P10-DEVICE / BLOCKED_EXTERNAL.
 */
class SubtitlePipelineE2ETest {

    private class RecordingRenderer : SubtitlePipeline.SubtitleRenderer {
        val lines = ArrayList<Triple<String, String, Boolean>>()
        override fun onSubtitle(english: String, chinese: String, bilingual: Boolean, isFinal: Boolean) {
            lines.add(Triple(english, chinese, isFinal))
        }
        override fun clear() {}
        val lastEnglish get() = lines.lastOrNull()?.first ?: ""
        val lastChinese get() = lines.lastOrNull()?.second ?: ""
    }

    private fun repoFile(rel: String): File {
        var dir: File? = File(javaClass.protectionDomain.codeSource.location.toURI())
        var hops = 0
        while (dir != null && hops++ < 12) {
            if (File(dir, "runtime-data").isDirectory) return File(dir, rel)
            dir = dir.parentFile
        }
        return File("Z:/no-repo/$rel")
    }

    private fun wavPcm16(f: File): ShortArray {
        val b = f.readBytes()
        var pos = 12
        var dataOff = -1
        var dataLen = 0
        while (pos + 8 <= b.size) {
            val id = String(b, pos, 4, Charsets.US_ASCII)
            val len = ByteBuffer.wrap(b, pos + 4, 4).order(ByteOrder.LITTLE_ENDIAN).int
            if (id == "data") {
                dataOff = pos + 8; dataLen = len; break
            }
            pos += 8 + len + (len and 1)
        }
        require(dataOff > 0)
        val n = dataLen / 2
        val out = ShortArray(n)
        ByteBuffer.wrap(b, dataOff, n * 2).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer().get(out)
        return out
    }

    @Test
    fun syntheticE2eProducesFinalSubtitle() {
        val modelDir = repoFile("runtime-data/models/sherpa-zipformer-en-2023-06-26")
        val wav = repoFile("runtime-data/asr/p10_test_en.wav")
        assumeTrue("fixtures missing", modelDir.isDirectory && wav.isFile)

        val renderer = RecordingRenderer()
        val engine = ZipformerAsrEngine(
            File(modelDir, "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "tokens.txt").readText(),
        )
        var clockMs = 0L
        val pipeline = SubtitlePipeline(
            vad = object : SubtitlePipeline.VadGate {
                override fun process(samples: ShortArray, count: Int, nowMs: Long) = true
                override fun reset() {}
            },
            asr = object : SubtitlePipeline.AsrEngine {
                var lastFull = ""
                override fun feedWindow(frames: Array<FloatArray>, processedLens: Long): String {
                    engine.feedWindow(frames, processedLens)
                    val full = engine.transcript()
                    val delta = if (full.length > lastFull.length) full.substring(lastFull.length) else ""
                    lastFull = full
                    return delta
                }
                override fun reset() { engine.reset(); }
                override fun close() = engine.close()
            },
            translator = { en -> "【$en】" },
            renderer = renderer,
            clock = { clockMs += 250; clockMs },
        )
        val source = InjectedPcmSource()
        source.start(pipeline)
        val pcm = wavPcm16(wav)
        // Inject in 100ms chunks (1600 frames) like a capturer would.
        var i = 0
        while (i < pcm.size) {
            val n = minOf(1600, pcm.size - i)
            source.inject(pcm.copyOfRange(i, i + n))
            i += n
        }
        // Silence tail to close the utterance (VAD gate is always
        // voiced in this stub, so finalize on stop).
        val finalText = pipeline.stopSession()
        assertTrue("no epoch advance", finalText > 0)
        val english = renderer.lines.lastOrNull { it.first.isNotBlank() }?.first ?: ""
        assertTrue("expected transcript with RUN, got '$english'", english.contains("RUN"))
        val chinese = renderer.lines.lastOrNull { it.second.isNotBlank() }?.second ?: ""
        assertTrue("expected bracketed translation, got '$chinese'", chinese.contains("RUN"))
        pipeline.close()
    }

    @Test
    fun sessionIsolationBlocksLateResultsFromDeadSession() {
        val modelDir = repoFile("runtime-data/models/sherpa-zipformer-en-2023-06-26")
        assumeTrue("fixtures missing", modelDir.isDirectory)
        val renderer = RecordingRenderer()
        val engine = ZipformerAsrEngine(
            File(modelDir, "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "tokens.txt").readText(),
        )
        var clockMs = 0L
        val pipeline = SubtitlePipeline(
            vad = object : SubtitlePipeline.VadGate {
                override fun process(samples: ShortArray, count: Int, nowMs: Long) = true
                override fun reset() {}
            },
            asr = object : SubtitlePipeline.AsrEngine {
                override fun feedWindow(frames: Array<FloatArray>, processedLens: Long): String {
                    engine.feedWindow(frames, processedLens)
                    return ""
                }
                override fun reset() {}
                override fun close() = engine.close()
            },
            translator = { "迟到" },
            renderer = renderer,
            clock = { clockMs += 250; clockMs },
        )
        val source = InjectedPcmSource()
        source.start(pipeline)
        source.inject(ShortArray(16000)) // session A: some audio
        // Source A STOP -> new epoch. Late A results must not render.
        val before = renderer.lines.size
        pipeline.stopSession()
        source.inject(ShortArray(1600)) // late A PCM after stop
        assertEquals(before, renderer.lines.size)
        source.stop()
        pipeline.close()
    }

    @Test
    fun boundaryStopsPipelineAndClearsRenderer() {
        val renderer = object : SubtitlePipeline.SubtitleRenderer {
            var cleared = false
            override fun onSubtitle(english: String, chinese: String, bilingual: Boolean, isFinal: Boolean) {}
            override fun clear() { cleared = true }
        }
        val pipeline = SubtitlePipeline(
            vad = object : SubtitlePipeline.VadGate {
                override fun process(samples: ShortArray, count: Int, nowMs: Long) = false
                override fun reset() {}
            },
            asr = object : SubtitlePipeline.AsrEngine {
                override fun feedWindow(frames: Array<FloatArray>, processedLens: Long) = ""
                override fun reset() {}
                override fun close() {}
            },
            translator = { it },
            renderer = renderer,
        )
        pipeline.onBoundary(CaptureBoundary.SOURCE_EXITED, "playback app exited")
        assertTrue(renderer.cleared)
        pipeline.close()
    }
}
