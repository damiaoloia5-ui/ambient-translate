package dev.ambient.translate

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * P9 service-level engineering tests: policy gating under the exact
 * state combinations the service passes in. No Android runtime needed
 * (the service delegates all decisions to GlobalTranslationPolicy).
 */
class GlobalTranslationServicePolicyTest {

    private fun state(
        enabled: Boolean = true,
        consent: Boolean = true,
        workProfile: Boolean = false,
    ) = GlobalTranslationPolicy.NodeText(
        pkg = "com.example.app",
        text = "The museum opens after sunrise.",
        isPassword = false,
        isSecureMarked = false,
    ).let { node ->
        Triple(node, enabled to consent, workProfile)
    }

    private fun decide(
        node: GlobalTranslationPolicy.NodeText,
        flags: Pair<Boolean, Boolean>,
        workProfile: Boolean,
    ) = GlobalTranslationPolicy.decide(
        node = node,
        enabled = flags.first,
        userConsentGranted = flags.second,
        excludedPackages = emptySet(),
        isWorkProfile = workProfile,
    )

    @Test
    fun `service not enabled skips everything`() {
        val (node, flags, wp) = state(enabled = false)
        assertEquals(GlobalTranslationPolicy.Decision.Skip, decide(node, flags, wp))
    }

    @Test
    fun `consent missing skips everything`() {
        val (node, flags, wp) = state(consent = false)
        assertEquals(GlobalTranslationPolicy.Decision.Skip, decide(node, flags, wp))
    }

    @Test
    fun `both gates open translates`() {
        val (node, flags, wp) = state()
        assertEquals(GlobalTranslationPolicy.Decision.Translate, decide(node, flags, wp))
    }

    @Test
    fun `work profile stops service even when enabled`() {
        val (node, flags, _) = state()
        assertEquals(GlobalTranslationPolicy.Decision.StopService, decide(node, flags, workProfile = true))
    }

    @Test
    fun `policy holder defaults disabled no consent`() {
        assertEquals(false, PolicyHolder.currentState.enabled)
        assertEquals(false, PolicyHolder.currentState.userConsentGranted)
    }

    @Test
    fun `policy holder state machine stays consistent`() {
        val before = PolicyHolder.currentState
        PolicyHolder.currentState = before.copy(enabled = true, userConsentGranted = true)
        val node = GlobalTranslationPolicy.NodeText("com.a", "hello world text", false, false)
        val d = GlobalTranslationPolicy.decide(
            node, true, true, emptySet(), false)
        assertEquals(GlobalTranslationPolicy.Decision.Translate, d)
        // Restore: tests must not leak state.
        PolicyHolder.currentState = before
    }
}
