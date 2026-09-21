package dev.ambient.translate

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * P9 Global translation policy unit tests: the pure decision logic
 * guarding sensitive boundaries (no service/Android runtime needed).
 */
class GlobalTranslationPolicyTest {

    private fun node(
        text: String = "hello world",
        pkg: String = "com.example.app",
        isPassword: Boolean = false,
        isSecureMarked: Boolean = false,
    ) = GlobalTranslationPolicy.NodeText(pkg, text, isPassword, isSecureMarked)

    @Test
    fun `disabled service skips`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.Skip,
            GlobalTranslationPolicy.decide(node(), enabled = false, userConsentGranted = true,
                excludedPackages = emptySet(), isWorkProfile = false))
    }

    @Test
    fun `no consent skips`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.Skip,
            GlobalTranslationPolicy.decide(node(), enabled = true, userConsentGranted = false,
                excludedPackages = emptySet(), isWorkProfile = false))
    }

    @Test
    fun `normal text translates`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.Translate,
            GlobalTranslationPolicy.decide(node(), enabled = true, userConsentGranted = true,
                excludedPackages = emptySet(), isWorkProfile = false))
    }

    @Test
    fun `password nodes never translate`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.Skip,
            GlobalTranslationPolicy.decide(node(isPassword = true), enabled = true,
                userConsentGranted = true, excludedPackages = emptySet(), isWorkProfile = false))
    }

    @Test
    fun `secure-marked nodes never translate`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.Skip,
            GlobalTranslationPolicy.decide(node(isSecureMarked = true), enabled = true,
                userConsentGranted = true, excludedPackages = emptySet(), isWorkProfile = false))
    }

    @Test
    fun `work profile stops the service entirely`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.StopService,
            GlobalTranslationPolicy.decide(node(), enabled = true, userConsentGranted = true,
                excludedPackages = emptySet(), isWorkProfile = true))
    }

    @Test
    fun `user-excluded package skips`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.Skip,
            GlobalTranslationPolicy.decide(node(pkg = "com.bank.app"), enabled = true,
                userConsentGranted = true, excludedPackages = setOf("com.bank.app"),
                isWorkProfile = false))
    }

    @Test
    fun `blank text skips`() {
        assertEquals(
            GlobalTranslationPolicy.Decision.Skip,
            GlobalTranslationPolicy.decide(node(text = "   "), enabled = true,
                userConsentGranted = true, excludedPackages = emptySet(), isWorkProfile = false))
    }
}
