package dev.ambient.translate

import android.content.Context

/**
 * Runtime policy state for the P9 global service. Defaults: DISABLED -
 * the user must enable both the accessibility service (system
 * settings) AND grant consent in-app before anything is processed.
 * No component auto-enables these.
 */
object PolicyHolder {
    data class State(
        val enabled: Boolean,
        val userConsentGranted: Boolean,
        val excludedPackages: Set<String>,
        val secureMarkedPackages: Set<String>,
        val isWorkProfileActive: Boolean,
        val maxSegmentsPerWindow: Int,
    )

    @Volatile
    var currentState: State = State(
        enabled = false,
        userConsentGranted = false,
        excludedPackages = emptySet(),
        secureMarkedPackages = emptySet(),
        isWorkProfileActive = false,
        maxSegmentsPerWindow = 8,
    )

    fun load(context: Context) {
        val prefs = context.getSharedPreferences("ambient_policy", Context.MODE_PRIVATE)
        currentState = State(
            enabled = prefs.getBoolean("enabled", false),
            userConsentGranted = prefs.getBoolean("consent", false),
            excludedPackages = prefs.getStringSet("excluded", emptySet()) ?: emptySet(),
            secureMarkedPackages = prefs.getStringSet("secure_marked", emptySet()) ?: emptySet(),
            isWorkProfileActive = false, // set by the service from device policy
            maxSegmentsPerWindow = prefs.getInt("max_segments", 8),
        )
    }

    fun update(context: Context, transform: (State) -> State) {
        val next = transform(currentState)
        currentState = next
        context.getSharedPreferences("ambient_policy", Context.MODE_PRIVATE)
            .edit()
            .putBoolean("enabled", next.enabled)
            .putBoolean("consent", next.userConsentGranted)
            .putStringSet("excluded", next.excludedPackages)
            .putStringSet("secure_marked", next.secureMarkedPackages)
            .putInt("max_segments", next.maxSegmentsPerWindow)
            .apply()
    }
}
