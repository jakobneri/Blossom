package com.n3ri.blossom.update

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings as AndroidSettings
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.data.BlossomJson
import com.n3ri.blossom.data.ServerVersion
import io.ktor.client.HttpClient
import io.ktor.client.request.header
import io.ktor.client.request.request
import io.ktor.client.statement.bodyAsText
import io.ktor.http.isSuccess
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

@Serializable
data class GhAsset(val name: String, val browserDownloadUrl: String, val size: Long = 0, val digest: String? = null)

@Serializable
data class GhRelease(
    val tagName: String,
    val htmlUrl: String,
    val body: String? = null,
    val draft: Boolean = false,
    val prerelease: Boolean = false,
    val assets: List<GhAsset> = emptyList(),
)

/** Ein installierbares App-Release (GitHub-Release `android-v<Version>` mit APK). */
data class AppRelease(
    val version: String,
    val url: String,
    val notes: String,
    val apkUrl: String,
    val apkSize: Long,
    /** SHA-256 der APK laut GitHub (`digest`), falls vorhanden. */
    val sha256: String?,
)

sealed interface UpdateState {
    data object Idle : UpdateState
    data object Checking : UpdateState
    data object UpToDate : UpdateState
    data class Available(val release: AppRelease) : UpdateState
    data class Downloading(val release: AppRelease, val percent: Int) : UpdateState
    /** Android verlangt einmalig die Freigabe „Installation aus dieser Quelle“. */
    data class NeedsPermission(val release: AppRelease) : UpdateState
    /** APK übergeben; Android zeigt ggf. noch die Bestätigung. */
    data class Installing(val release: AppRelease) : UpdateState
    data class Error(val message: String, val release: AppRelease? = null) : UpdateState
}

/**
 * In-App-Update über GitHub-Releases (ADR 0024). Prüft nur auf Anfrage (kein Hintergrund-Job),
 * lädt die APK in den App-Cache und übergibt sie dem Android-PackageInstaller. Android erlaubt
 * das Update nur mit demselben Signaturschlüssel wie die installierte App, und fragt beim
 * Sideload nach (siehe [InstallResultReceiver]).
 */
class AppUpdater(private val context: Context, private val http: HttpClient) {
    private val _state = MutableStateFlow<UpdateState>(UpdateState.Idle)
    val state: StateFlow<UpdateState> = _state.asStateFlow()

    suspend fun check() {
        if (_state.value is UpdateState.Checking || _state.value is UpdateState.Downloading) return
        _state.value = UpdateState.Checking
        _state.value = try {
            val latest = fetchLatest(http)
            if (latest != null && isNewer(latest.version, BuildConfig.VERSION_NAME)) UpdateState.Available(latest)
            else UpdateState.UpToDate
        } catch (e: Exception) {
            UpdateState.Error("Prüfung fehlgeschlagen: ${e.message ?: e.javaClass.simpleName}")
        }
    }

    /** Lädt die APK, prüft sie und übergibt sie dem Installer. Erst nach erteilter Freigabe. */
    suspend fun install(release: AppRelease) {
        if (!context.packageManager.canRequestPackageInstalls()) {
            _state.value = UpdateState.NeedsPermission(release)
            return
        }
        try {
            _state.value = UpdateState.Downloading(release, 0)
            val file = withContext(Dispatchers.IO) { download(release) }
            verify(file, release)
            _state.value = UpdateState.Installing(release)
            withContext(Dispatchers.IO) { commit(file) }
        } catch (e: Exception) {
            _state.value = UpdateState.Error(e.message ?: e.javaClass.simpleName, release)
        }
    }

    /** Einstellungsseite „Unbekannte Apps installieren“ für diese App. */
    fun permissionIntent(): Intent =
        Intent(AndroidSettings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /** Vom [InstallResultReceiver] gemeldet. */
    internal fun reportInstallResult(status: Int, message: String?) {
        val release = (_state.value as? UpdateState.Installing)?.release
        when (status) {
            PackageInstaller.STATUS_SUCCESS -> Unit // Die App wird ersetzt und neu gestartet.
            PackageInstaller.STATUS_FAILURE_ABORTED -> _state.value = release?.let { UpdateState.Available(it) } ?: UpdateState.Idle
            else -> _state.value = UpdateState.Error(
                message ?: "Installation fehlgeschlagen (Code $status).",
                release,
            )
        }
    }

    private fun updateDir() = File(context.cacheDir, "updates").apply { mkdirs() }

    private fun download(release: AppRelease): File {
        val dir = updateDir()
        dir.listFiles()?.forEach { it.delete() }
        val file = File(dir, "blossom-${release.version}.apk")
        val conn = (URL(release.apkUrl).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 30_000
            instanceFollowRedirects = true
        }
        try {
            if (conn.responseCode !in 200..299) error("Download fehlgeschlagen (HTTP ${conn.responseCode})")
            val total = conn.contentLengthLong.takeIf { it > 0 } ?: release.apkSize
            val digest = MessageDigest.getInstance("SHA-256")
            var done = 0L
            conn.inputStream.use { input ->
                file.outputStream().use { out ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        digest.update(buf, 0, n)
                        done += n
                        if (total > 0) _state.value = UpdateState.Downloading(release, (done * 100 / total).toInt().coerceIn(0, 100))
                    }
                }
            }
            val actual = digest.digest().joinToString("") { "%02x".format(it) }
            release.sha256?.let { if (!it.equals(actual, ignoreCase = true)) error("Prüfsumme der APK stimmt nicht.") }
        } catch (e: Exception) {
            file.delete()
            throw e
        } finally {
            conn.disconnect()
        }
        return file
    }

    /** Sanity-Check vor der Übergabe; die Signaturprüfung macht Android selbst. */
    @Suppress("DEPRECATION")
    private fun verify(file: File, release: AppRelease) {
        val info = context.packageManager.getPackageArchiveInfo(file.path, 0) ?: error("Die heruntergeladene Datei ist keine gültige APK.")
        if (info.packageName != context.packageName) error("Die APK gehört zu einer anderen App.")
        val current = context.packageManager.getPackageInfo(context.packageName, 0)
        val newCode = if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else info.versionCode.toLong()
        val curCode = if (Build.VERSION.SDK_INT >= 28) current.longVersionCode else current.versionCode.toLong()
        if (newCode <= curCode) error("Die APK (${release.version}) ist nicht neuer als die installierte Version.")
    }

    private fun commit(file: File) {
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            // Ab Android 12 darf ein Update der selbst installierten App ohne Tipp laufen, wenn das
            // System es zulässt. Garantiert ist das nicht; sonst fragt Android nach.
            if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(params)
        installer.openSession(id).use { session ->
            file.inputStream().use { input ->
                session.openWrite("blossom.apk", 0, file.length()).use { out ->
                    input.copyTo(out)
                    session.fsync(out)
                }
            }
            val intent = Intent(context, InstallResultReceiver::class.java).setAction(InstallResultReceiver.ACTION)
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
            session.commit(PendingIntent.getBroadcast(context, id, intent, flags).intentSender)
        }
    }

    companion object {
        const val REPO = "jakobneri/Blossom"
        private const val TAG_PREFIX = "android-v"

        /** `version` ist neuer als `current` (nur bei lesbaren Versionen). */
        fun isNewer(version: String, current: String): Boolean = ServerVersion.isTooOld(current, version)

        /** Neuestes stabiles App-Release mit APK aus der GitHub-Antwort. */
        fun pickLatest(releases: List<GhRelease>): AppRelease? =
            releases.asSequence()
                .filter { !it.draft && !it.prerelease && it.tagName.startsWith(TAG_PREFIX) }
                .mapNotNull { r ->
                    val v = r.tagName.removePrefix(TAG_PREFIX)
                    val parsed = ServerVersion.parse(v) ?: return@mapNotNull null
                    val apk = r.assets.firstOrNull { it.name.endsWith(".apk") && it.browserDownloadUrl.startsWith("https://") }
                        ?: return@mapNotNull null
                    parsed to AppRelease(
                        version = v,
                        url = r.htmlUrl,
                        notes = r.body.orEmpty().take(4000),
                        apkUrl = apk.browserDownloadUrl,
                        apkSize = apk.size,
                        sha256 = apk.digest?.removePrefix("sha256:")?.takeIf { it.length == 64 },
                    )
                }
                .maxWithOrNull { a, b -> compareVersions(a.first, b.first) }
                ?.second

        private fun compareVersions(a: List<Int>, b: List<Int>): Int {
            for (i in 0 until 3) {
                val c = a.getOrElse(i) { 0 }.compareTo(b.getOrElse(i) { 0 })
                if (c != 0) return c
            }
            return 0
        }

        suspend fun fetchLatest(http: HttpClient): AppRelease? {
            val res = http.request("https://api.github.com/repos/$REPO/releases?per_page=30") {
                header("Accept", "application/vnd.github+json")
                header("User-Agent", "blossom-android/${BuildConfig.VERSION_NAME}")
            }
            if (!res.status.isSuccess()) error("GitHub antwortete mit ${res.status.value}")
            return pickLatest(BlossomJson.decodeFromString(ListSerializer(GhRelease.serializer()), res.bodyAsText()))
        }
    }
}
