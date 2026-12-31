plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
}

// Signierschlüssel für installierbare Release-Builds liegt außerhalb des Repos
// (Pfad und Passwörter per Gradle-Property oder Umgebung). Ohne ihn: Debug-Schlüssel.
val keystorePath: String? = (findProperty("blossom.keystore") ?: System.getenv("BLOSSOM_KEYSTORE")) as String?
val keystorePassword: String? = (findProperty("blossom.keystore.password") ?: System.getenv("BLOSSOM_KEYSTORE_PASSWORD")) as String?

android {
    namespace = "com.n3ri.blossom"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.n3ri.blossom"
        minSdk = 26
        targetSdk = 36
        versionCode = 24
        versionName = "0.9.6"
        // Vorbelegung des Server-Felds beim ersten Start; standardmäßig leer, per -Pblossom.defaultServer=… setzbar.
        buildConfigField(
            "String",
            "DEFAULT_SERVER",
            "\"${findProperty("blossom.defaultServer") ?: ""}\"",
        )
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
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
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("blossom") ?: signingConfigs.getByName("debug")
        }
        // Eigene App-IDs, damit Test- und Mess-APKs neben der normalen App laufen.
        debug {
            applicationIdSuffix = ".neu"
        }
        // Misst die Bühne auf einem Gerät: gebaut wie ein Release, aber immer mit Debug-Schlüssel.
        create("messung") {
            initWith(getByName("release"))
            applicationIdSuffix = ".messung"
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
        }
    }

    sourceSets.getByName("messung").kotlin.srcDir("src/release/kotlin")
    // Beispieldaten für die FakeApi, nur im Debug-Build.
    sourceSets.getByName("debug").assets.srcDir("../../docs/neu/beispiele")

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources.excludes += setOf("/META-INF/{AL2.0,LGPL2.1}", "/META-INF/versions/9/OSGI-INF/MANIFEST.MF")
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

ksp {
    arg("room.schemaLocation", "$projectDir/schemas")
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.icons)
    implementation(libs.activity.compose)
    implementation(libs.browser)
    implementation(libs.ktor.client)
    implementation(libs.serialization.json)
    implementation(libs.room.runtime)
    ksp(libs.room.compiler)
    implementation(libs.work.runtime)
    debugImplementation(libs.compose.tooling)
    testImplementation(libs.junit)
}
