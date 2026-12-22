plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
}

// Mess-App für die Feld-Engine: eigene App-ID, damit die installierte Blossom-App unberührt bleibt.
val keystorePath: String? = (findProperty("blossom.keystore") ?: System.getenv("BLOSSOM_KEYSTORE")) as String?
val keystorePassword: String? = (findProperty("blossom.keystore.password") ?: System.getenv("BLOSSOM_KEYSTORE_PASSWORD")) as String?

android {
    namespace = "com.n3ri.blossom.messung"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.n3ri.blossom.messung"
        minSdk = 26
        targetSdk = 36
        versionCode = 3
        versionName = "1.2"
    }

    signingConfigs {
        if (keystorePath != null && keystorePassword != null) {
            create("blossom") {
                storeFile = file(keystorePath)
                storePassword = keystorePassword
                keyAlias = (findProperty("blossom.keystore.alias") ?: "blossom") as String
                keyPassword = keystorePassword
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.findByName("blossom") ?: signingConfigs.getByName("debug")
        }
    }

    sourceSets.getByName("main").kotlin.srcDir(layout.buildDirectory.dir("generated/engine"))

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

// Nur die Engine wird geteilt, damit die Messung exakt dieselbe Rechnung wie die App benutzt.
val copyEngine = tasks.register<Copy>("copyEngine") {
    from("../app/src/main/kotlin/com/n3ri/blossom/neu/Engine.kt")
    into(layout.buildDirectory.dir("generated/engine"))
}
tasks.matching { it.name.startsWith("compile") && it.name.contains("Kotlin") }.configureEach { dependsOn(copyEngine) }
tasks.matching { it.name.startsWith("ksp") || it.name.contains("Lint") }.configureEach { dependsOn(copyEngine) }
