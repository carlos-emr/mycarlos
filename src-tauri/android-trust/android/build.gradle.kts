plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

// The platform verifier's Kotlin half (rustls-platform-verifier-android 0.2.0) is compiled from the
// reviewed source in src-tauri/vendor/rustls-platform-verifier-android-kotlin, not fetched as a
// prebuilt .aar. Upstream's class builds its Android trust manager from the AndroidCAStore key store, and
// Android's trust manager factory then ignores the app's network security configuration; the one-line
// patch (src-tauri/vendor/rustls-platform-verifier-android-kotlin.patch) uses the platform's default
// trust manager instead, so that configuration applies: the system authorities only in a release
// build, and the debug build's test root in a debug build. scripts/verify-native-vendor.py rebuilds
// the vendored files from the pinned upstream commit plus that patch. The Rust half is still the
// crate of the same version (Cargo.lock), and the class and package names are unchanged, so the
// crate's JNI calls find it. No Maven repository is added for it: nothing here is downloaded at build time.
android {
    namespace = "ca.carlos.mycarlos.trust"
    compileSdk = 34

    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }

    sourceSets {
        getByName("main") {
            // src-tauri/android-trust/android -> src-tauri/vendor/...
            java.srcDir("../../vendor/rustls-platform-verifier-android-kotlin/android/rustls-platform-verifier/src/main/java")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
}

dependencies {
    implementation(project(":tauri-android"))
    // The periodic "is a new document waiting?" check (#643): WorkManager only, no Google Play services
    // (the same build serves Google Play and a direct APK). 2.9.1 is the last release that builds against
    // compileSdk 34.
    implementation("androidx.work:work-runtime:2.9.1")
}
