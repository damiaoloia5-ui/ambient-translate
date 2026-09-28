plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "dev.ambient.translate"
    compileSdk = 36

    // ONNX models must not be compressed: ORT mmaps them from the
    // APK asset path; AAB default compression breaks this.
    androidResources {
        noCompress.add("onnx")
        noCompress.add("spm")
    }

    defaultConfig {
        applicationId = "dev.ambient.translate"
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
    }

    composeOptions {
        kotlinCompilerExtensionVersion = "1.7.5"
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation(platform("androidx.compose:compose-bom:2024.12.01"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.webkit:webkit:1.12.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    // JNA is the FFI transport used by the UniFFI-generated Rust bindings
    // (dev.ambient.translate.core.AmbientCore).
    implementation("net.java.dev.jna:jna:5.14.0@aar")
    // On-device NMT runtime (MIT, same 1.22.0 family verified from the
    // Windows nupkg LICENSE.txt; see models/manifests P8 mobile).
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.22.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test:rules:1.6.1")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.3.0")
    // Desktop JVM ORT for the P10 zipformer/silero E2E unit tests (the
    // ai.onnxruntime API is runtime-agnostic; the app itself bundles
    // onnxruntime-android above).
    testImplementation("com.microsoft.onnxruntime:onnxruntime:1.22.0")
}
