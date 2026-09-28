package dev.ambient.translate.subtitle

/**
 * P10 Android live-subtitle core — a faithful port of the P6 Windows
 * SubtitleStateMachine (apps/windows/Subtitle/AudioPipeline.cs), which
 * is the shared semantic source for utteranceId / revision / PARTIAL /
 * FINAL / FAST / REFINED / late-response rejection, extended with the
 * P10 session EPOCH for capture-source isolation (B13): every result
 * stamped with a dead epoch is rejected, so a stopped source's late
 * ASR partials / finals / translations can never leak into the next
 * session.
 *
 * Pure Kotlin, no Android imports — unit-testable on the JVM.
 */
class SubtitleStateMachine(startEpoch: Long = 0L) {

    enum class Stage { ASR_PARTIAL, ASR_FINAL, TRANSLATION_FAST, TRANSLATION_REFINED }

    data class SubtitleLine(
        val utteranceId: String,
        val text: String,
        val stage: Stage,
        val revision: Long,
        val timestampMs: Long,
        val isFinal: Boolean,
        val epoch: Long,
    )

    data class FeedResult(val line: SubtitleLine?, val accepted: Boolean)

    private val lines = HashMap<String, SubtitleLine>()
    private val history = ArrayList<SubtitleLine>()
    @Volatile
    var epoch: Long = startEpoch
        private set

    val snapshot: List<SubtitleLine> get() = synchronized(lock) { lines.values.toList() }
    val historySnapshot: List<SubtitleLine> get() = synchronized(lock) { history.toList() }

    private val lock = Any()

    /** Start a new session epoch; everything older is dead (B13). */
    fun advanceEpoch(): Long = synchronized(lock) {
        epoch += 1
        lines.clear() // A new session never renders stale lines.
        epoch
    }

    /**
     * Feed an ASR update. PARTIAL replaces prior PARTIAL text for the
     * same utterance; FINAL locks the utterance (no PARTIAL may
     * overwrite it). Late/dead-epoch data is rejected.
     */
    fun feedAsr(utteranceId: String, text: String, isFinal: Boolean, tsMs: Long, resultEpoch: Long): FeedResult =
        synchronized(lock) {
            if (resultEpoch != epoch) return FeedResult(null, false) // stale session
            val existing = lines[utteranceId]
            if (existing == null) {
                val created = SubtitleLine(
                    utteranceId, text,
                    if (isFinal) Stage.ASR_FINAL else Stage.ASR_PARTIAL,
                    1, tsMs, isFinal, epoch,
                )
                lines[utteranceId] = created
                if (isFinal) history.add(created)
                return FeedResult(created, true)
            }
            if (existing.isFinal) return FeedResult(existing, false) // late PARTIAL after FINAL
            if (isFinal) {
                val promoted = existing.copy(
                    text = text, stage = Stage.ASR_FINAL,
                    revision = existing.revision + 1, timestampMs = tsMs, isFinal = true,
                )
                lines[utteranceId] = promoted
                history.add(promoted)
                return FeedResult(promoted, true)
            }
            val revised = existing.copy(
                text = text, revision = existing.revision + 1, timestampMs = tsMs,
            )
            lines[utteranceId] = revised
            FeedResult(revised, true)
        }

    /**
     * Feed a translation update. FAST arrives first, REFINED later.
     * REFINED replaces FAST; never regresses back to FAST. Dead-epoch
     * and unknown-utterance results are rejected.
     */
    fun feedTranslation(utteranceId: String, text: String, isRefined: Boolean, tsMs: Long, resultEpoch: Long): FeedResult =
        synchronized(lock) {
            if (resultEpoch != epoch) return FeedResult(null, false)
            val existing = lines[utteranceId] ?: return FeedResult(null, false)
            if (existing.stage == Stage.TRANSLATION_REFINED && !isRefined) {
                return FeedResult(existing, false) // late FAST after REFINED
            }
            val updated = existing.copy(
                text = text,
                stage = if (isRefined) Stage.TRANSLATION_REFINED else Stage.TRANSLATION_FAST,
                revision = existing.revision + 1,
                timestampMs = tsMs,
            )
            lines[utteranceId] = updated
            history.add(updated)
            FeedResult(updated, true)
        }

    companion object {
        /**
         * LCP (longest common prefix) stability: fraction of `next`
         * identical to `prev`. High LCP + few new chars = stable.
         */
        fun computeLcp(prev: String, next: String): Double {
            if (prev.isEmpty() || next.isEmpty()) return 0.0
            val n = minOf(prev.length, next.length)
            var lcp = 0
            while (lcp < n && prev[lcp] == next[lcp]) lcp++
            return lcp.toDouble() / next.length
        }
    }
}
