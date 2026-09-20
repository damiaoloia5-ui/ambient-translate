// Ambient Translate Android Reader (P8)
// Target: targetSdk 36, minSdk 29, compileSdk 36
// NO sensitive permissions for Reader (no Accessibility, no MediaProjection, no RECORD_AUDIO, no SYSTEM_ALERT_WINDOW)

pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "AmbientTranslate"
include(":app")
