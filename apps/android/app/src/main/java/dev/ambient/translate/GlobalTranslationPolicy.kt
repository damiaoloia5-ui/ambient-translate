package dev.ambient.translate

/**
 * P9 Global Text Translation service skeleton (engineering portion).
 *
 * Security contract (docs/14, P9 requirements):
 * - AccessibilityService reads STRUCTURED text only (node tree text),
 *   never screenshots, for the accessibility path
 * - secure content (isPassword, FLAG_SECURE-adjacent package
 *   exclusions, work profiles) is NEVER translated or stored
 * - prominent disclosure + explicit user consent before enable;
 *   no auto-enable, no permission nagging
 * - a visible running state and a stop control are mandatory
 *
 * The engineering scope (build, lifecycle, fixtures, permission-state
 * logic on emulator) proceeds; OEM device gates stay separate.
 */
object GlobalTranslationPolicy {

    /** Packages excluded from ANY reading (banking/work-profile sets
     * are user-configurable; these are the hard defaults). */
    val hardBlockedPackages: Set<String> = emptySet()

    data class NodeText(
        val pkg: String,
        val text: String,
        val isPassword: Boolean,
        val isSecureMarked: Boolean,
    )

    sealed class Decision {
        data object Translate : Decision()
        data object Skip : Decision()
        data object StopService : Decision()
    }

    /** Pure decision logic - unit-testable without any service. */
    fun decide(
        node: NodeText,
        enabled: Boolean,
        userConsentGranted: Boolean,
        excludedPackages: Set<String>,
        isWorkProfile: Boolean,
    ): Decision {
        if (!enabled || !userConsentGranted) return Decision.Skip
        if (isWorkProfile) return Decision.StopService
        if (node.isPassword || node.isSecureMarked) return Decision.Skip
        if (node.pkg in hardBlockedPackages) return Decision.Skip
        if (node.pkg in excludedPackages) return Decision.Skip
        if (node.text.isBlank()) return Decision.Skip
        return Decision.Translate
    }
}
