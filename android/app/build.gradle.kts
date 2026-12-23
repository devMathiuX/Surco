import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// La versión de la app es la misma del workspace de Rust (Cargo.toml).
val workspaceVersion: String = rootDir.resolve("../Cargo.toml").readLines()
    .first { it.startsWith("version = ") }
    .substringAfter('"').substringBefore('"')

// 1.5.0 -> 10500: tiene que crecer en cada versión para que Android actualice.
val workspaceVersionCode: Int = workspaceVersion.split('.')
    .map { it.toInt() }
    .let { (major, minor, patch) -> major * 10_000 + minor * 100 + patch }

// Firma de release: la toma de variables de entorno (secretos de GitHub) o
// de android/keystore.properties. Sin eso, el APK de release sale sin firmar.
val keystoreProps = Properties().apply {
    val file = rootDir.resolve("keystore.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}
fun signingValue(env: String, prop: String): String? =
    System.getenv(env)?.takeIf { it.isNotBlank() } ?: keystoreProps.getProperty(prop)

android {
    namespace = "io.github.devmathiux.surco"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.devmathiux.surco"
        minSdk = 26
        targetSdk = 35
        versionCode = workspaceVersionCode
        versionName = workspaceVersion
    }

    signingConfigs {
        // Clave fija y pública para los APK de prueba (Surco Debug, otro
        // paquete): así cada APK de un PR se instala encima del anterior.
        getByName("debug") {
            storeFile = file("debug.keystore")
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
        }
        val storeFile = signingValue("SURCO_KEYSTORE", "storeFile")
        if (storeFile != null) {
            create("release") {
                this.storeFile = file(storeFile)
                storePassword = signingValue("SURCO_KEYSTORE_PASSWORD", "storePassword")
                keyAlias = signingValue("SURCO_KEY_ALIAS", "keyAlias")
                keyPassword = signingValue("SURCO_KEY_PASSWORD", "keyPassword")
            }
        }
    }

    buildTypes {
        release {
            resValue("string", "app_name", "Surco")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
        debug {
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-debug"
            resValue("string", "app_name", "Surco Debug")
        }
    }

    // Un APK por arquitectura además del universal: el de arm64 es el que
    // sirve para casi todos los teléfonos y pesa la mitad.
    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "x86_64")
            isUniversalApk = true
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
    }
    sourceSets["main"].kotlin.srcDir(layout.buildDirectory.dir("generated/uniffi"))
    testOptions {
        // Las clases de Android en los tests de la JVM devuelven valores vacíos.
        unitTests.isReturnDefaultValues = true
    }
    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
}

// ── Núcleo en Rust ──────────────────────────────────────────────────────────
// cargo-ndk compila crates/mobile para cada ABI y lo deja en jniLibs; los
// enlaces de Kotlin se generan desde la compilación del host (la de release
// va sin símbolos y UniFFI no puede leerla). Con -PskipRust se usa lo que ya
// esté compilado (CI compila el núcleo en un paso aparte).
val repoRoot = rootDir.resolve("..")
val skipRust = providers.gradleProperty("skipRust").isPresent

val cargoNdk by tasks.registering(Exec::class) {
    workingDir = repoRoot
    commandLine(
        "cargo", "ndk", "-t", "arm64-v8a", "-t", "x86_64", "--platform", "26",
        "-o", projectDir.resolve("src/main/jniLibs").absolutePath,
        "build", "-p", "surco-mobile", "--release",
    )
}

val uniffiBindings by tasks.registering(Exec::class) {
    workingDir = repoRoot
    val out = layout.buildDirectory.dir("generated/uniffi").get().asFile
    commandLine(
        "sh", "-c",
        "cargo build -p surco-mobile && cargo run -q -p surco-mobile --features cli " +
            "--bin uniffi-bindgen -- generate --library target/debug/libsurco_mobile.so " +
            "--language kotlin --no-format --out-dir '${out.absolutePath}'",
    )
}

if (!skipRust) {
    tasks.named("preBuild") { dependsOn(cargoNdk, uniffiBindings) }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2026.03.01")
    implementation(composeBom)
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.compose.ui:ui")
    // Vidrio tipo Liquid Glass de Vidrio y Brillo (Apache 2.0, Kyant0/AndroidLiquidGlass).
    implementation("io.github.kyant0:backdrop:1.0.6")
    implementation("androidx.compose.ui:ui-tooling-preview")
    debugImplementation("androidx.compose.ui:ui-tooling")

    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.core:core-ktx:1.15.0")

    val media3 = "1.5.1"
    implementation("androidx.media3:media3-exoplayer:$media3")
    implementation("androidx.media3:media3-session:$media3")
    implementation("androidx.media3:media3-datasource-okhttp:$media3")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    // Portadas (miniaturas de YouTube).
    implementation("io.coil-kt:coil-compose:2.7.0")
    // Ordenar listas arrastrando (Apache 2.0, Calvin-LL/Reorderable).
    implementation("sh.calvin.reorderable:reorderable:3.1.0")
    implementation("com.google.guava:guava:33.3.1-android")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-guava:1.9.0")
    // Motor de JavaScript (V8 de Android System WebView) para los videos +18.
    implementation("androidx.javascriptengine:javascriptengine:1.0.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.mockito:mockito-core:5.14.2")
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
    // JNA de escritorio para cargar el núcleo compilado para el host en los tests.
    testImplementation("net.java.dev.jna:jna:5.15.0")

    // UniFFI habla con la .so a través de JNA.
    implementation("net.java.dev.jna:jna:5.15.0@aar")
}
