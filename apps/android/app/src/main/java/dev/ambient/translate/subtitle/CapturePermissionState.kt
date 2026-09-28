package dev.ambient.translate.subtitle

/**
 * P10 B4 permission state machine for the capture grant that backs
 * PlaybackCapture (MediaProjection) and the separate microphone path.
 *
 * Transitions:
 *   NOT_REQUESTED -> REQUESTING (user tapped start)
 *   REQUESTING    -> GRANTED | DENIED
 *   GRANTED       -> REVOKED (system revokes the projection)
 *   GRANTED       -> STOPPED  (user tapped stop)
 *   STOPPED       -> NOT_REQUESTED (next start re-requests)
 *   DENIED        -> NOT_REQUESTED ONLY via explicit user action
 *
 * Hard rules encoded here:
 *  - DENIED never auto-retries and never falls over to the other
 *    source (no permission nagging, no silent microphone switch).
 *  - Only [userInitiatedRetry] leaves DENIED.
 */
class CapturePermissionState {

    enum class Phase { NOT_REQUESTED, REQUESTING, GRANTED, DENIED, REVOKED, STOPPED }

    @Volatile
    var phase: Phase = Phase.NOT_REQUESTED
        private set

    var denialCount: Int = 0
        private set

    fun beginRequest(): Boolean {
        synchronized(this) {
            return when (phase) {
                Phase.NOT_REQUESTED, Phase.STOPPED -> {
                    phase = Phase.REQUESTING
                    true
                }
                // Never stack a second request; never re-ask after DENIED.
                else -> false
            }
        }
    }

    fun granted() = synchronized(this) {
        if (phase == Phase.REQUESTING) {
            phase = Phase.GRANTED
            true
        } else false
    }

    fun denied(): Boolean = synchronized(this) {
        if (phase == Phase.REQUESTING) {
            phase = Phase.DENIED
            denialCount++
            true
        } else false
    }

    fun revoked() = synchronized(this) {
        if (phase == Phase.GRANTED || phase == Phase.REQUESTING) {
            phase = Phase.REVOKED
            true
        } else false
    }

    fun stopped() = synchronized(this) {
        if (phase == Phase.GRANTED) {
            phase = Phase.STOPPED
            true
        } else false
    }

    /** Explicit user action re-arms a DENIED state. */
    fun userInitiatedRetry(): Boolean = synchronized(this) {
        if (phase == Phase.DENIED) {
            phase = Phase.NOT_REQUESTED
            true
        } else false
    }

    val canCapture: Boolean get() = phase == Phase.GRANTED
}
