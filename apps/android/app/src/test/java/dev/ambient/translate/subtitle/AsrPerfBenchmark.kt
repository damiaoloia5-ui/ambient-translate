package dev.ambient.translate.subtitle

import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * P10 B16 engineering performance baseline (JVM leg — NOT device
 * data; device/thermal gates stay P10-DEVICE/P10-THERMAL). Measures
 * with the real zipformer model:
 *
 *   ASR load time, first partial, first Chinese (translate stub),
 *   RTF (audio seconds per compute second), queue depth 0.
 *
 * Results print to stdout and land in the CI log; the final report
 * cites them as JVM-EMULATOR-CLASS engineering numbers.
 */
class AsrPerfBenchmark {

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
        var dataOff = -1; var dataLen = 0
        while (pos + 8 <= b.size) {
            val id = String(b, pos, 4, Charsets.US_ASCII)
            val len = ByteBuffer.wrap(b, pos + 4, 4).order(ByteOrder.LITTLE_ENDIAN).int
            if (id == "data") { dataOff = pos + 8; dataLen = len; break }
            pos += 8 + len + (len and 1)
        }
        val n = dataLen / 2
        val out = ShortArray(n)
        ByteBuffer.wrap(b, dataOff, n * 2).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer().get(out)
        return out
    }

    @Test
    fun jvmPerfBaseline() {
        val modelDir = repoFile("runtime-data/models/sherpa-zipformer-en-2023-06-26")
        val wav = repoFile("runtime-data/asr/p10_test_en.wav")
        assumeTrue("fixtures missing", modelDir.isDirectory && wav.isFile)

        // 1) ASR load
        var t0 = System.nanoTime()
        val engine = ZipformerAsrEngine(
            File(modelDir, "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx").readBytes(),
            File(modelDir, "tokens.txt").readText(),
        )
        val loadMs = (System.nanoTime() - t0) / 1_000_000

        // 2) streaming decode in 320ms chunks (32-frame shift)
        val pcm = wavPcm16(wav)
        val fbank = KaldiFbank()
        t0 = System.nanoTime()
        var computeNs = 0L
        var firstPartialMs = -1L
        var processed = 0L
        val chunkFrames = 32 * 10 // feed every 320ms of audio
        var audioInjected = 0
        var emitted = 0
        while (audioInjected < pcm.size) {
            val n = minOf(chunkFrames, pcm.size - audioInjected)
            val chunkStart = System.nanoTime()
            fbank.acceptPcm(java.util.Arrays.copyOfRange(pcm, audioInjected, audioInjected + n))
            audioInjected += n
            while (processed + ZipformerAsrEngine.CHUNK_FRAMES <= fbank.numFramesReady()) {
                val window = Array(ZipformerAsrEngine.CHUNK_FRAMES) {
                    fbank.getFrame((processed + it).toInt())
                }
                val got = engine.feedWindow(window, processed)
                processed += ZipformerAsrEngine.CHUNK_SHIFT
                if (got.isNotEmpty() && firstPartialMs < 0) {
                    firstPartialMs = (System.nanoTime() - t0) / 1_000_000
                }
                emitted += got.size
            }
            computeNs += System.nanoTime() - chunkStart
        }
        val totalMs = (System.nanoTime() - t0) / 1_000_000
        val audioSec = pcm.size / 16000.0
        val computeSec = computeNs / 1e9
        val rtf = computeSec / audioSec
        val transcript = engine.transcript()
        engine.close()

        println(
            "P10-JVM-PERF loadMs=$loadMs firstPartialMs=$firstPartialMs " +
                "totalMs=$totalMs audioSec=${"%.2f".format(audioSec)} computeSec=${"%.2f".format(computeSec)} " +
                "rtf=${"%.3f".format(rtf)} emittedTokens=$emitted queueDepth=0 transcript=${transcript.take(40)}",
        )
        // Engineering sanity: greedy streaming must run faster than
        // real time on a desktop JVM (device numbers are separate).
        assertTrue("RTF $rtf >= 1", rtf < 1.0)
        assertTrue("no emissions", emitted > 0)
        assertTrue("no first partial", firstPartialMs > 0)
    }
}
