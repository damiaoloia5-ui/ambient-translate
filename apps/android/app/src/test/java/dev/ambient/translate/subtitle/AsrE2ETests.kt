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
 * P10 B10 ASR validation on the JVM: the Kotlin KaldiFbank +
 * ZipformerAsrEngine must reproduce the desktop sherpa-onnx 1.13.8
 * reference transcript for the same WAV and models (protocol
 * validated in Python first — tools/e2e/p10_zipformer_protocol.py).
 *
 * Reference: runtime-data/asr/p10_ref.txt ("RUN IN P M IN STALL TO
 * ADD THE DEPENDENCIES BEFORE YOU START THE DEAF SERVER").
 *
 * Runs only when the local model/audio fixtures exist (repo checkout);
 * silently skips otherwise (CI without fixtures).
 */
class ZipformerAsrEngineE2ETest {

    private fun repoFile(rel: String): File {
        var dir: File? = File(javaClass.protectionDomain.codeSource.location.toURI())
        var hops = 0
        while (dir != null && hops++ < 12) {
            if (File(dir, "runtime-data").isDirectory) return File(dir, rel)
            dir = dir.parentFile
        }
        return File("Z:/no-repo/$rel") // forces assumeTrue skip
    }

    @Test
    fun transcriptMatchesSherpaReference() {
        val modelDir = repoFile("runtime-data/models/sherpa-zipformer-en-2023-06-26")
        val wav = repoFile("runtime-data/asr/p10_test_en.wav")
        val refFile = repoFile("runtime-data/asr/p10_ref.txt")
        assumeTrue("fixtures missing", modelDir.isDirectory && wav.isFile && refFile.isFile)

        val engine = ZipformerAsrEngine(
            File(modelDir, "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "tokens.txt").readText(),
        )
        val fbank = KaldiFbank()

        val pcm = readPcm16(wav)
        // sherpa protocol: 0.5s tail padding before the final windows.
        fbank.acceptPcm(pcm)
        fbank.acceptPcm(ShortArray(8000))

        var processed = 0L
        val total = fbank.numFramesReady()
        while (processed + ZipformerAsrEngine.CHUNK_FRAMES <= total) {
            val window = Array(ZipformerAsrEngine.CHUNK_FRAMES) {
                fbank.getFrame((processed + it).toInt())
            }
            engine.feedWindow(window, processed)
            processed += ZipformerAsrEngine.CHUNK_SHIFT
        }
        val got = engine.transcript()
        val ref = refFile.readText().trim()
        engine.close()

        // Greedy decode over identical inputs must match the reference.
        assertEquals(ref, got)
    }

    @Test
    fun speechSegmentsDetectedOnEnglishUtterance() {
        val modelDir = repoFile("runtime-data/models/sherpa-zipformer-en-2023-06-26")
        val wav = repoFile("runtime-data/asr/p10_test_en.wav")
        assumeTrue("fixtures missing", modelDir.isDirectory && wav.isFile)

        val engine = ZipformerAsrEngine(
            File(modelDir, "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "tokens.txt").readText(),
        )
        val fbank = KaldiFbank()
        fbank.acceptPcm(readPcm16(wav))
        // SILENCE-only feed: no emissions, transcript stays empty.
        var processed = 0L
        val total = fbank.numFramesReady()
        while (processed + ZipformerAsrEngine.CHUNK_FRAMES <= total) {
            val window = Array(ZipformerAsrEngine.CHUNK_FRAMES) {
                fbank.getFrame((processed + it).toInt())
            }
            engine.feedWindow(window, processed)
            processed += ZipformerAsrEngine.CHUNK_SHIFT
        }
        // The fixture is the npm-install utterance: must contain RUN.
        assertTrue("no transcript produced", engine.transcript().contains("RUN"))
        engine.close()
    }

    /** Minimal RIFF/WAVE PCM16 reader (javax.sound is absent from the
     * android.jar unit-test classpath). */
    private fun readPcm16(f: File): ShortArray {
        val b = f.readBytes()
        require(String(b, 0, 4, Charsets.US_ASCII) == "RIFF") { "not a wav" }
        var pos = 12
        var dataOff = -1
        var dataLen = 0
        var fmt: ByteArray? = null
        while (pos + 8 <= b.size) {
            val id = String(b, pos, 4, Charsets.US_ASCII)
            val len = ByteBuffer.wrap(b, pos + 4, 4).order(ByteOrder.LITTLE_ENDIAN).int
            when (id) {
                "fmt " -> fmt = b.copyOfRange(pos + 8, pos + 8 + len)
                "data" -> { dataOff = pos + 8; dataLen = len; break }
            }
            pos += 8 + len + (len and 1)
        }
        require(dataOff > 0 && fmt != null) { "wav chunks missing" }
        val channels = ByteBuffer.wrap(fmt, 2, 2).order(ByteOrder.LITTLE_ENDIAN).short.toInt()
        require(channels == 1) { "fixture must be mono, got $channels" }
        val n = dataLen / 2
        val out = ShortArray(n)
        ByteBuffer.wrap(b, dataOff, n * 2).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer().get(out)
        return out
    }
}

/**
 * P10 B9 Silero VAD JVM validation: Kotlin port matches the desktop
 * behavior profile — silence stays silent, and a pure tone (not
 * speech) is rejected too.
 */
class SileroVadJvmTest {

    private fun repoFile(rel: String): File {
        var dir: File? = File(javaClass.protectionDomain.codeSource.location.toURI())
        var hops = 0
        while (dir != null && hops++ < 12) {
            if (File(dir, "runtime-data").isDirectory) return File(dir, rel)
            dir = dir.parentFile
        }
        return File("Z:/no-repo/$rel")
    }

    @Test
    fun silenceAndToneStayUnvoiced() {
        val model = repoFile("runtime-data/models/silero-vad/silero_vad.onnx")
        assumeTrue("silero model missing", model.isFile)
        val vad = SileroVad(model.readBytes(), threshold = 0.5)

        val zeros = ShortArray(16000)
        assertFalse(vad.process(zeros, 16000, 0)) // 1s silence: not voiced

        // Pure 440Hz tone is NOT speech for Silero: stays silent. This
        // guards against broken model wiring that fires on anything.
        val tone = ShortArray(16000) {
            (8000.0 * kotlin.math.sin(2.0 * Math.PI * 440.0 * it / 16000.0)).toInt().toShort()
        }
        vad.reset()
        assertFalse(vad.process(tone, 16000, 1000))
        vad.close()
    }
}
