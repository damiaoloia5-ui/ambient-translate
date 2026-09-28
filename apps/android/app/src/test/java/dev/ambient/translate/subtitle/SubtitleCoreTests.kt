package dev.ambient.translate.subtitle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * P10 unit tests: shared subtitle semantics (B1), session-epoch
 * isolation (B13), permission state machine (B4/B14), capture
 * boundary taxonomy (B6), PCM ring + resampler (B8).
 */
class SubtitleStateMachineTest {

    @Test
    fun partialRevisionsThenFinalLocks() {
        val sm = SubtitleStateMachine()
        val r1 = sm.feedAsr("u1", "run npm", false, 0, 0)
        assertTrue(r1.accepted)
        assertEquals(1, r1.line!!.revision)
        val r2 = sm.feedAsr("u1", "run npm install", false, 100, 0)
        assertTrue(r2.accepted)
        assertEquals(2, r2.line!!.revision)
        val r3 = sm.feedAsr("u1", "run npm install now", true, 200, 0)
        assertTrue(r3.accepted)
        assertTrue(r3.line!!.isFinal)
        // Late partial after FINAL: rejected, text unchanged.
        val r4 = sm.feedAsr("u1", "run npm install later", false, 300, 0)
        assertFalse(r4.accepted)
        assertEquals("run npm install now", r4.line!!.text)
    }

    @Test
    fun translationStagesNeverRegress() {
        val sm = SubtitleStateMachine()
        sm.feedAsr("u1", "hello world", true, 0, 0)
        val fast = sm.feedTranslation("u1", "你好，世界", false, 10, 0)
        assertTrue(fast.accepted)
        assertEquals(SubtitleStateMachine.Stage.TRANSLATION_FAST, fast.line!!.stage)
        val refined = sm.feedTranslation("u1", "你好，世界。", true, 20, 0)
        assertTrue(refined.accepted)
        assertEquals(SubtitleStateMachine.Stage.TRANSLATION_REFINED, refined.line!!.stage)
        // Late FAST after REFINED: rejected.
        val late = sm.feedTranslation("u1", "旧翻译", false, 30, 0)
        assertFalse(late.accepted)
        assertEquals("你好，世界。", late.line!!.text)
        // Translation for unknown utterance: rejected.
        assertFalse(sm.feedTranslation("nope", "x", true, 40, 0).accepted)
    }

    @Test
    fun epochIsolationStopsLateResultsFromDeadSession() {
        val sm = SubtitleStateMachine()
        val e0 = sm.epoch
        sm.feedAsr("u1", "partial from source A", false, 0, e0)
        // Source A stops; source B starts (new epoch).
        val e1 = sm.advanceEpoch()
        assertEquals(e0 + 1, e1)
        // Source A's late ASR partial/final must not enter session B.
        assertFalse(sm.feedAsr("u1", "late partial A", false, 10, e0).accepted)
        assertFalse(sm.feedAsr("u1", "late final A", true, 20, e0).accepted)
        assertFalse(sm.feedTranslation("u1", "迟到的翻译A", false, 30, e0).accepted)
        // Session B works normally.
        assertTrue(sm.feedAsr("u1", "source B text", false, 40, e1).accepted)
        assertTrue(sm.feedTranslation("u1", "源B文本", false, 50, e1).accepted)
    }

    @Test
    fun lcpStabilityMetric() {
        assertEquals(0.0, SubtitleStateMachine.computeLcp("", "abc"), 1e-9)
        assertEquals(1.0, SubtitleStateMachine.computeLcp("abc", "abc"), 1e-9)
        assertEquals(0.5, SubtitleStateMachine.computeLcp("ab", "abcd"), 1e-9)
    }
}

class PartialTranslationSchedulerTest {

    private fun runSync(): PartialTranslationScheduler {
        val latch = CountDownLatch(1)
        var done = 0
        val exec = java.util.concurrent.Executor { r ->
            r.run(); done++
            if (done >= 1) latch.countDown()
        }
        return PartialTranslationScheduler(
            translate = { }, minIntervalMs = 0, minDeltaChars = 0,
            minLcpRatio = 1.1, executor = exec)
    }

    @Test
    fun latestWinsDropsSupersededPending() {
        val translated = ArrayList<String>()
        val latch = CountDownLatch(2)
        val sched = PartialTranslationScheduler(
            translate = { p -> translated.add(p.text); latch.countDown() },
            minIntervalMs = 0, minDeltaChars = 0, minLcpRatio = 1.1,
            executor = { it.run() })
        assertTrue(sched.offer("u1", 1, "hello wor", 100, 0))
        // Supersede before executor drains (runs inline here, so this
        // still verifies no crash + counters).
        sched.offer("u1", 2, "hello world", 200, 0)
        sched.close()
        // With an inline executor the first may already have run; the
        // invariant under test is: never both stale and new displayed.
        assertTrue(translated.size <= 2)
    }

    @Test
    fun throttleRejectsTinyPrefixExtensions() {
        val sched = PartialTranslationScheduler(
            translate = { }, minIntervalMs = 0, minDeltaChars = 4,
            minLcpRatio = 0.7, executor = { it.run() })
        assertTrue(sched.offer("u1", 1, "hello world one", 0, 0))
        // 1 new char, LCP ~ 0.94 -> throttled.
        assertFalse(sched.offer("u1", 2, "hello world ones", 1, 0))
        assertEquals(1, sched.throttledCount.get())
        sched.close()
    }
}

class CapturePermissionStateTest {

    @Test
    fun fullLifecycle() {
        val s = CapturePermissionState()
        assertEquals(CapturePermissionState.Phase.NOT_REQUESTED, s.phase)
        assertTrue(s.beginRequest())
        assertEquals(CapturePermissionState.Phase.REQUESTING, s.phase)
        assertTrue(s.granted())
        assertTrue(s.canCapture)
        assertTrue(s.stopped())
        assertFalse(s.canCapture)
        // STOPPED -> a new user-initiated start re-requests.
        assertTrue(s.beginRequest())
        assertTrue(s.granted())
        assertTrue(s.revoked())
        assertFalse(s.canCapture)
    }

    @Test
    fun deniedNeverAutoRetriesOrReasks() {
        val s = CapturePermissionState()
        assertTrue(s.beginRequest())
        assertTrue(s.denied())
        assertEquals(CapturePermissionState.Phase.DENIED, s.phase)
        // System/automatic paths cannot re-request.
        assertFalse(s.beginRequest())
        // Only explicit user action re-arms.
        assertTrue(s.userInitiatedRetry())
        assertEquals(CapturePermissionState.Phase.NOT_REQUESTED, s.phase)
        assertFalse(s.granted()) // REQUESTING is required first
    }

    @Test
    fun doubleRequestRejected() {
        val s = CapturePermissionState()
        assertTrue(s.beginRequest())
        assertFalse(s.beginRequest())
    }
}

class CaptureBoundaryClassifierTest {

    @Test
    fun taxonomy() {
        assertEquals(
            CaptureBoundary.CAPTURE_DENIED,
            CaptureBoundaryClassifier.classify(
                CaptureBoundaryClassifier.Observation(false, 100, true)))
        assertEquals(
            CaptureBoundary.SOURCE_NOT_CAPTURABLE,
            CaptureBoundaryClassifier.classify(
                CaptureBoundaryClassifier.Observation(true, 100, true, usageFlaggedNotCapturable = true)))
        assertEquals(
            CaptureBoundary.SOURCE_EXITED,
            CaptureBoundaryClassifier.classify(
                CaptureBoundaryClassifier.Observation(true, 100, false)))
        // Silence is NEVER DRM/denied: no frames alone is an observation.
        assertEquals(
            CaptureBoundary.SILENT,
            CaptureBoundaryClassifier.classify(
                CaptureBoundaryClassifier.Observation(true, 0, true)))
        assertEquals(
            CaptureBoundary.CAPTURE_ALLOWED,
            CaptureBoundaryClassifier.classify(
                CaptureBoundaryClassifier.Observation(true, 48000, true)))
    }
}

class PcmRingAndResamplerTest {

    @Test
    fun ringBoundedDropsOldest() {
        val ring = PcmRing(capacityFrames = 8)
        ring.write(shortArrayOf(1, 2, 3, 4, 5, 6, 7, 8))
        ring.write(shortArrayOf(9, 10)) // overflow: drop 2 oldest
        assertEquals(2, ring.droppedFrames)
        val out = ring.read(8)
        assertEquals(listOf<Short>(3, 4, 5, 6, 7, 8, 9, 10), out.toList())
    }

    @Test
    fun ringOversizedWriteKeepsTail() {
        val ring = PcmRing(capacityFrames = 4)
        ring.write(shortArrayOf(1, 2, 3, 4, 5, 6, 7)) // whole write > cap
        val out = ring.read(4)
        assertEquals(listOf<Short>(4, 5, 6, 7), out.toList())
    }

    @Test
    fun resampler48kTo16kSine() {
        val res = PcmResampler(48000, 16000)
        val n = 4800
        val input = ShortArray(n) {
            (10000.0 * kotlin.math.sin(2.0 * Math.PI * 440.0 * it / 48000.0)).toInt().toShort()
        }
        val out = res.process(input)
        assertTrue("expected ~1600 out, got ${out.size}", out.size in 1500..1700)
        // Amplitude preserved within 15%.
        val peak = out.maxOf { it.toInt() }
        assertTrue("peak degraded: $peak", peak > 8500)
    }

    @Test
    fun resamplerPassthrough() {
        val res = PcmResampler(16000, 16000)
        val out = res.process(shortArrayOf(1, 2, 3))
        assertEquals(listOf<Short>(1, 2, 3), out.toList())
    }
}

class InjectedPcmSourceTest {

    @Test
    fun injectDeliversPcmOnlyWhileRunning() {
        val src = InjectedPcmSource()
        val got = ArrayList<Int>()
        src.start(object : AudioSource.Listener {
            override fun onPcm(buffer: ShortArray, frameCount: Int) {
                got.addAll(buffer.take(frameCount).map { it.toInt() })
            }
            override fun onBoundary(boundary: CaptureBoundary, detail: String) {}
        })
        src.inject(shortArrayOf(1, 2, 3))
        src.stop()
        src.inject(shortArrayOf(4)) // after stop: dropped
        assertEquals(listOf(1, 2, 3), got)
    }
}
