import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

android {
    compileSdk = 37
    namespace = "fr.gouv.social.alpaga"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "fr.gouv.social.alpaga"
        minSdk = 26
        targetSdk = 37
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    // Version signée : la clé reste hors du dépôt, chez l'utilisateur. La CI
    // (.github/workflows/build.yml) donne son chemin et son mot de passe par
    // ALPAGA_ANDROID_KEYSTORE et ALPAGA_ANDROID_KEYSTORE_PASSWORD, depuis ses
    // secrets ; à la main, les exporter avant `tauri android build`. Sans eux,
    // l'APK de version sort non signé.
    signingConfigs {
        System.getenv("ALPAGA_ANDROID_KEYSTORE")?.let { keystore ->
            create("release") {
                storeFile = file(keystore)
                storePassword = System.getenv("ALPAGA_ANDROID_KEYSTORE_PASSWORD")
                keyAlias = "alpaga"
                keyPassword = System.getenv("ALPAGA_ANDROID_KEYSTORE_PASSWORD")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            signingConfigs.findByName("release")?.let { signingConfig = it }
            optimization {
               enable = true
            }
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    buildFeatures {
        buildConfig = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
    }
}

rust {
    rootDirRel = "../../../"
}

// Composant Java de rustls-platform-verifier : reqwest (matrix-sdk) vérifie
// les certificats des serveurs par le système Android. Sa version doit être
// celle de la crate rustls-platform-verifier-android du Cargo.lock.
repositories {
    maven {
        url = uri("https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven/")
    }
}

abstract class RustlsVersion : ValueSource<String, RustlsVersion.Params> {
    interface Params : ValueSourceParameters {
        val lockFile: RegularFileProperty
    }

    companion object {
        const val CRATE_NAME = "rustls-platform-verifier-android"
    }

    override fun obtain(): String {
        val lines = parameters.lockFile.get().asFile.readLines()
        val nameIdx = lines.indexOfFirst { it.trim() == "name = \"$CRATE_NAME\"" }
        val version = if (nameIdx < 0) null else lines.drop(nameIdx + 1)
            .firstOrNull { it.trimStart().startsWith("version = ") }
            ?.substringAfter('"', "")
            ?.substringBefore('"', "")
            ?.takeIf { it.isNotEmpty() }
        return version ?: error("$CRATE_NAME absent du Cargo.lock")
    }
}

val rustlsPlatformVerifierVersion = providers.of(RustlsVersion::class.java) {
    parameters.lockFile.set(layout.projectDirectory.file("../../../Cargo.lock"))
}

configurations.configureEach {
    resolutionStrategy.eachDependency {
        if (requested.group == "org.rustls" && requested.name == "rustls-platform-verifier") {
            useVersion(rustlsPlatformVerifierVersion.get())
            because("le composant Java doit avoir la version de ${RustlsVersion.CRATE_NAME}")
        }
    }
}

dependencies {
    implementation("org.rustls:rustls-platform-verifier:+")
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

// Dans la CI (.github/workflows/build.yml), `tauri android build` vient de compiler le moteur et
// de poser sa bibliothèque dans jniLibs quand il lance Gradle. Le second appel, fait d'ici pour
// Android Studio, le recompilerait pour rien (#1148) : les scripts de build de tauri et de wry
// surveillent des fichiers Kotlin qu'ils viennent d'écrire. Sans bibliothèque, l'APK n'aurait
// pas d'architecture, et outils/verifier-apk.sh le refuserait.
if (System.getenv("ALPAGA_RUST_DEJA_COMPILE") == "1") {
    tasks.withType<BuildTask>().configureEach { enabled = false }
}

apply(from = file("tauri.build.gradle.kts"))
