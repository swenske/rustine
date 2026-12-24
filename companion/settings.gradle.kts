// The Rustine companion, an Android app (Kotlin and Jetpack Compose)
// around the library of crates/companion: scripts/companion.sh builds
// both. Its libraries come from Google's and Maven's repositories, and
// their versions are in gradle/libs.versions.toml.
pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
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

rootProject.name = "rustine-companion"
include(":app")
