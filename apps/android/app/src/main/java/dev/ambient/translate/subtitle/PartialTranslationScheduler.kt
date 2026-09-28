package dev.ambient.translate.subtitle

import java.util.concurrent.Executor
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * P10 port of the P6 PartialTranslationScheduler (latest-wins,
 * revision-aware, bounded): for each utterance only the most recent
 * partial revision is queued; a newer revision drops the pending one.
 * Carries the session epoch so translations completed after a session
 * switch are discarded by the state machine (B13).
 *
 * Pure JVM (no Android imports) except the executor seam.
 */
class PartialTranslationScheduler(
    private val translate: (PendingTranslation) -> Unit,
    private val minIntervalMs: Long = 200,
    private val minDeltaChars: Int = 4,
    private val minLcpRatio: Double = 0.7,
    private val executor: Executor = Executors.newSingleThreadExecutor { r ->
        Thread(r, "subtitle-translate").apply { isDaemon = true }
    },
) : AutoCloseable {

    data class PendingTranslation(
        val utteranceId: String,
        val revision: Long,
        val text: String,
        val enqueuedAtMs: Long,
        val epoch: Long,
        @Volatile var cancelled: Boolean = false,
    )

    private val pending = HashMap<String, PendingTranslation>()
    private val lock = Any()
    private val lastTranslationAt = AtomicLong(0)
    @Volatile private var lastTranslatedText: String = ""

    val droppedCount = AtomicInteger(0)
    val supersededCount = AtomicInteger(0)
    val translatedCount = AtomicInteger(0)
    val throttledCount = AtomicInteger(0)

    /**
     * Offer an ASR partial for translation. True if accepted/pending,
     * false if throttled or superseded.
     */
    fun offer(utteranceId: String, revision: Long, text: String, nowMs: Long, epoch: Long): Boolean {
        synchronized(lock) {
            if (nowMs - lastTranslationAt.get() < minIntervalMs) {
                throttledCount.incrementAndGet()
                return false
            }
            val delta = kotlin.math.abs(text.length - lastTranslatedText.length)
            if (delta < minDeltaChars && lastTranslatedText.isNotEmpty()) {
                if (SubtitleStateMachine.computeLcp(lastTranslatedText, text) >= minLcpRatio) {
                    throttledCount.incrementAndGet()
                    return false
                }
            }
            pending[utteranceId]?.let {
                it.cancelled = true
                pending.remove(utteranceId)
                supersededCount.incrementAndGet()
            }
            pending[utteranceId] = PendingTranslation(utteranceId, revision, text, nowMs, epoch)
            lastTranslationAt.set(nowMs)
            lastTranslatedText = text
        }
        executor.execute {
            val toTranslate = synchronized(lock) {
                val p = pending[utteranceId] ?: return@execute // already superseded
                pending.remove(utteranceId)
                p
            }
            if (toTranslate.cancelled) {
                droppedCount.incrementAndGet()
                return@execute
            }
            translate(toTranslate)
            translatedCount.incrementAndGet()
        }
        return true
    }

    val pendingCount: Int get() = synchronized(lock) { pending.size }

    override fun close() {
        synchronized(lock) {
            pending.values.forEach { it.cancelled = true }
            pending.clear()
        }
    }
}
