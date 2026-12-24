plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// The workspace's version (Cargo.toml), which scripts/companion.sh says:
// X.Y.Z, and as Android's code, a number that only grows (X YYY ZZZ, as
// the game's).
val rustineVersion = providers.gradleProperty("rustineVersion").getOrElse("0.0.0")
val rustineCode = providers.gradleProperty("rustineCode").map(String::toInt).getOrElse(1)
// The ABIs the package holds the library for (src/main/jniLibs/, which
// scripts/companion.sh fills): phones, and the emulator.
val rustineAbis = providers.gradleProperty("rustineAbis").getOrElse("arm64-v8a,x86_64")

android {
    namespace = "net.sw_servers.rustine.companion"
    // What the app's libraries ask for at least: compiled against it,
    // still an app of Android 16 to the system (targetSdk).
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }
    // The build tools the SDK of a build holds: never fetched by Gradle
    // (a pipeline's SDK is read-only).
    buildToolsVersion = "36.1.0"

    defaultConfig {
        applicationId = "net.sw_servers.rustine.companion"
        // Android 8: notification channels, java.time.
        minSdk = 26
        targetSdk = 36
        versionCode = rustineCode
        versionName = rustineVersion
        ndk {
            abiFilters += rustineAbis.split(",")
        }
    }

    buildTypes {
        release {
            // Signed apart (scripts/sign-apk.sh), where its key is.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    // Nothing in the package but the app: no list of its libraries
    // encrypted for Google Play, where it is not.
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }

    lint {
        // The texts are the catalogues' (crates/companion/locales/), not
        // Android's: only the app's name is in res/values.
        disable += "MissingTranslation"
        abortOnError = true
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)
}

// The libraries the package holds, as Gradle resolved them, one a line
// (group:name:version): what companion/JAVA-LIBRARIES.txt lists for the
// notices, which scripts/companion.sh holds the build to. A platform (a
// list of versions that go together, the Compose BOM) is no library.
tasks.register("javaLibraries") {
    val root = configurations.named("releaseRuntimeClasspath")
        .flatMap { it.incoming.resolutionResult.rootComponent }
    doLast {
        val found = sortedSetOf<String>()
        fun walk(component: ResolvedComponentResult) {
            for (dependency in component.dependencies) {
                if (dependency !is ResolvedDependencyResult || dependency.isConstraint) continue
                val selected = dependency.selected
                val id = selected.id as? ModuleComponentIdentifier ?: continue
                if (found.add("${id.group}:${id.module}:${id.version}")) walk(selected)
            }
        }
        walk(root.get())
        found.filterNot { it.split(":")[1].endsWith("-bom") }.forEach(::println)
    }
}
