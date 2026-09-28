package dev.ambient.translate.subtitle

/**
 * P10 B2 audio-source abstraction. Android implements the platform
 * input layer only; the shared subtitle core consumes PCM.
 *
 * Two REAL sources exist (playback capture, microphone) and they are
 * INDEPENDENTLY authorized — a denial of one never switches to the
 * other. InjectedPcmSource is the synthetic leg for engineering tests
 * (synthetic PCM != real device capture PASS).
 */
interface AudioSource {
    /** 16 kHz mono PCM16 source identity (for logging/diagnostics). */
    val name: String

    /** Start delivering PCM. Returns false when not permitted. */
    fun start(listener: Listener): Boolean

    fun stop()

    /** Bounded internal queue depth (frames) for B16 diagnostics. */
    fun queueDepthFrames(): Int

    interface Listener {
        /**
         * PCM16 little-endian buffer at 16 kHz mono. Called on the
         * capture thread; the callee must copy what it keeps.
         */
        fun onPcm(buffer: ShortArray, frameCount: Int)

        /** Categorised capture end / failure (B6). */
        fun onBoundary(boundary: CaptureBoundary, detail: String)
    }
}

/**
 * P10 B6 capture boundary taxonomy. "no PCM" alone is NEVER
 * classified as DRM/secure: apps simply may not be capturable, or
 * nothing is playing.
 */
enum class CaptureBoundary {
    /** Frames flowing normally. */
    CAPTURE_ALLOWED,

    /** The user/system denied the projection or record permission. */
    CAPTURE_DENIED,

    /**
     * The platform refused capture for the selected source (USAGE
     * not capturable, or the app opted out) — distinct from denial.
     */
    SOURCE_NOT_CAPTURABLE,

    /** The captured audio source exited (stream/app ended). */
    SOURCE_EXITED,

    /** Silence/no frames yet — an observation, not an error. */
    SILENT,

    /** Anything we cannot classify; surfaced with detail text. */
    UNKNOWN,
}

/**
 * Pure classification of capture health (B6): callers feed observed
 * facts (permission state, frames since last event, whether the
 * playback source disappeared) and get the boundary taxonomy. No
 * DRM guesswork from silence alone.
 */
object CaptureBoundaryClassifier {

    data class Observation(
        val permissionGranted: Boolean,
        val framesSinceLastEvent: Long,
        val sourcePresent: Boolean,
        val usageFlaggedNotCapturable: Boolean = false,
    )

    fun classify(o: Observation): CaptureBoundary = when {
        !o.permissionGranted -> CaptureBoundary.CAPTURE_DENIED
        o.usageFlaggedNotCapturable -> CaptureBoundary.SOURCE_NOT_CAPTURABLE
        !o.sourcePresent -> CaptureBoundary.SOURCE_EXITED
        o.framesSinceLastEvent == 0L -> CaptureBoundary.SILENT
        else -> CaptureBoundary.CAPTURE_ALLOWED
    }
}
