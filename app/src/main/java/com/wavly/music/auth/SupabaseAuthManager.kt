package com.wavly.music.auth

import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Base64
import com.wavly.music.data.model.Song
import com.wavly.music.data.spotify.LocalPlaylist
import com.wavly.music.data.stats.BucketMath
import com.wavly.music.data.stats.ListeningStats
import com.wavly.music.data.stats.PeerListening
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest
import java.security.SecureRandom
import java.time.Instant
import java.util.concurrent.TimeUnit

data class SupabaseUserSession(
    val accessToken: String,
    val refreshToken: String,
    val expiresAtSec: Long,
    val userId: String,
    val email: String,
    val name: String,
    val avatarUrl: String?,
)

data class CloudLibraryData(
    val liked: List<Song>,
    val history: List<Song>,
    val playlists: List<LocalPlaylist>,
    val likedAt: Map<String, Long> = emptyMap(),
    val unlikedAt: Map<String, Long> = emptyMap(),
    val deletedPlaylistIds: Map<String, Long> = emptyMap(),
    val listeningPeers: JSONObject? = null,
)

sealed class CloudPullResult {
    data object Unchanged : CloudPullResult()
    data object Empty : CloudPullResult()
    data object Error : CloudPullResult()
    data class Data(val library: CloudLibraryData) : CloudPullResult()
}

/**
 * Official Google OAuth 2.0 PKCE sign-in via Supabase + Chrome Custom Tabs
 * (`accounts.google.com/v3/signin/accountchooser` — "Pilih akun · Lanjutkan ke Wavly")
 * plus lossless Cloud Sync to `public.user_libraries` across Android, Windows Native Rust,
 * Web, and iOS.
 */
object SupabaseAuthManager {
    const val SUPABASE_URL = "https://rfzbapbrsirnvddklzuk.supabase.co"
    const val SUPABASE_PUBLISHABLE_KEY = "sb_publishable_mtjapOuo9DQK55r9a7Jd-Q_ar9JBPTO"
    private const val REDIRECT_URI = "wavly://auth-callback"

    private const val PREF_ENC = "wavly_supabase_auth"
    private const val PREF_PLAIN = "wavly_supabase_auth_plain"
    private const val KEY_SESSION = "session_json"
    private const val KEY_PKCE_VERIFIER = "pkce_verifier"
    private const val KEY_DEVICE_ID = "listening_device_id"
    private const val KEY_LAST_UPDATED_AT = "cloud_last_updated_at"
    private const val KEY_LAST_OWN_STATS_HASH = "cloud_last_own_stats_hash"

    private lateinit var prefs: SharedPreferences

    private val http: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .build()
    }

    private val _session = MutableStateFlow<SupabaseUserSession?>(null)
    val session: StateFlow<SupabaseUserSession?> = _session.asStateFlow()

    private val _pendingAuthCode = MutableStateFlow<String?>(null)
    val pendingAuthCode: StateFlow<String?> = _pendingAuthCode.asStateFlow()

    private val _authError = MutableStateFlow<String?>(null)
    val authError: StateFlow<String?> = _authError.asStateFlow()

    private val _syncing = MutableStateFlow(false)
    val syncing: StateFlow<Boolean> = _syncing.asStateFlow()

    private val _lastSyncedAt = MutableStateFlow<Long?>(null)
    val lastSyncedAt: StateFlow<Long?> = _lastSyncedAt.asStateFlow()

    private val _syncStatus = MutableStateFlow<String?>(null)
    val syncStatus: StateFlow<String?> = _syncStatus.asStateFlow()

    fun setSyncProgress(syncing: Boolean, status: String? = null, syncedNow: Boolean = false) {
        _syncing.value = syncing
        if (status != null) _syncStatus.value = status
        if (syncedNow) _lastSyncedAt.value = System.currentTimeMillis()
    }

    fun init(context: Context) {
        if (!this::prefs.isInitialized) {
            prefs = EncryptedPrefs.open(context.applicationContext, PREF_ENC, PREF_PLAIN)
        }
        _session.value = readSavedSession()
    }

    /**
     * Opens Google's official OAuth account chooser inside Chrome Custom Tabs
     * (using the user's real signed-in Google accounts on the phone, never a WebView).
     */
    fun launchGoogleOAuth(context: Context): Boolean {
        if (!this::prefs.isInitialized) init(context)
        val verifier = generateCodeVerifier()
        val challenge = codeChallengeS256(verifier)
        prefs.edit().putString(KEY_PKCE_VERIFIER, verifier).commit()
        _authError.value = null

        val authorizeUri = Uri.parse("$SUPABASE_URL/auth/v1/authorize")
            .buildUpon()
            .appendQueryParameter("provider", "google")
            .appendQueryParameter("redirect_to", REDIRECT_URI)
            .appendQueryParameter("code_challenge", challenge)
            .appendQueryParameter("code_challenge_method", "s256")
            .build()

        val intent = Intent(Intent.ACTION_VIEW, authorizeUri).apply {
            // Standard Chrome Custom Tabs extras (zero extra library dependency):
            // opens a sleek Obsidian in-app Chrome tab sharing the user's real Google cookies.
            putExtras(
                Bundle().apply {
                    putBinder("android.support.customtabs.extra.SESSION", null)
                    putInt("android.support.customtabs.extra.TOOLBAR_COLOR", 0xFF09090D.toInt())
                    putInt("android.support.customtabs.extra.SECONDARY_TOOLBAR_COLOR", 0xFF09090D.toInt())
                    putBoolean("android.support.customtabs.extra.TITLE_VISIBILITY", true)
                },
            )
            addFlags(Intent.FLAG_ACTIVITY_NO_HISTORY)
        }

        return runCatching {
            context.startActivity(intent)
            true
        }.getOrElse {
            // Plain browser fallback if Custom Tabs extras are rejected by an exotic launcher.
            runCatching {
                context.startActivity(Intent(Intent.ACTION_VIEW, authorizeUri))
                true
            }.getOrDefault(false)
        }
    }

    /** Consumes `wavly://auth-callback?code=...` delivered to MainActivity. */
    fun consumeDeepLink(intent: Intent?): Boolean {
        val data = intent?.data ?: return false
        if (data.scheme != "wavly" || data.host != "auth-callback") return false
        val code = data.getQueryParameter("code")?.trim()
        val err = data.getQueryParameter("error_description")
            ?: data.getQueryParameter("error")
        if (!code.isNullOrEmpty()) {
            _authError.value = null
            _pendingAuthCode.value = code
            return true
        }
        if (!err.isNullOrBlank()) {
            _authError.value = err
            return true
        }
        return false
    }

    fun clearPendingAuthCode() {
        _pendingAuthCode.value = null
    }

    fun clearAuthError() {
        _authError.value = null
    }

    suspend fun exchangeAuthCode(code: String): Result<SupabaseUserSession> = withContext(Dispatchers.IO) {
        if (!this@SupabaseAuthManager::prefs.isInitialized) {
            return@withContext Result.failure(IllegalStateException("Auth store not initialized"))
        }
        val verifier = prefs.getString(KEY_PKCE_VERIFIER, null).orEmpty()
        prefs.edit().remove(KEY_PKCE_VERIFIER).apply()
        if (verifier.isBlank()) {
            return@withContext Result.failure(IllegalStateException("Missing PKCE verifier"))
        }

        runCatching {
            val payload = JSONObject().apply {
                put("auth_code", code)
                put("code_verifier", verifier)
            }.toString()
            val req = Request.Builder()
                .url("$SUPABASE_URL/auth/v1/token?grant_type=pkce")
                .header("apikey", SUPABASE_PUBLISHABLE_KEY)
                .header("Content-Type", "application/json")
                .post(payload.toRequestBody("application/json".toMediaType()))
                .build()
            http.newCall(req).execute().use { res ->
                val body = res.body?.string().orEmpty()
                val json = JSONObject(body.ifBlank { "{}" })
                val parsed = parseSession(json, null)
                    ?: error(
                        json.optString("error_description")
                            .ifBlank { json.optString("msg") }
                            .ifBlank { "Google sign-in failed (HTTP ${res.code})" },
                    )
                saveSession(parsed)
                parsed
            }
        }
    }

    suspend fun ensureFreshSession(): SupabaseUserSession? = withContext(Dispatchers.IO) {
        val current = _session.value ?: return@withContext null
        val nowSec = System.currentTimeMillis() / 1000L
        if (current.accessToken.isNotBlank() && nowSec < current.expiresAtSec) {
            return@withContext current
        }
        runCatching {
            val payload = JSONObject().apply {
                put("refresh_token", current.refreshToken)
            }.toString()
            val req = Request.Builder()
                .url("$SUPABASE_URL/auth/v1/token?grant_type=refresh_token")
                .header("apikey", SUPABASE_PUBLISHABLE_KEY)
                .header("Content-Type", "application/json")
                .post(payload.toRequestBody("application/json".toMediaType()))
                .build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) {
                    if (res.code == 400 || res.code == 401) signOut()
                    return@withContext null
                }
                val json = JSONObject(res.body?.string().orEmpty().ifBlank { "{}" })
                val refreshed = parseSession(json, current.refreshToken) ?: return@withContext null
                saveSession(refreshed)
                refreshed
            }
        }.getOrNull()
    }

    private fun readLastUpdatedAt(): String? =
        if (this::prefs.isInitialized) prefs.getString(KEY_LAST_UPDATED_AT, null)?.takeIf { it.isNotBlank() } else null

    private fun saveLastUpdatedAt(ts: String?) {
        if (!this::prefs.isInitialized) return
        if (ts.isNullOrBlank()) prefs.edit().remove(KEY_LAST_UPDATED_AT).apply()
        else prefs.edit().putString(KEY_LAST_UPDATED_AT, ts).apply()
    }

    /** Returns true if this phone's local Replay listening buckets changed since the last cloud upload. */
    suspend fun hasUnsyncedLocalListening(): Boolean = withContext(Dispatchers.IO) {
        if (!this@SupabaseAuthManager::prefs.isInitialized) return@withContext false
        val own = runCatching { ListeningStats.exportAll() }.getOrDefault(emptyList())
        if (own.isEmpty()) return@withContext false
        val digest = computeOwnListeningHash(own)
        val prev = prefs.getString(KEY_LAST_OWN_STATS_HASH, null)
        digest != prev
    }

    private fun computeOwnListeningHash(buckets: List<com.wavly.music.data.stats.StoredBucket>): String {
        val sb = StringBuilder()
        for (b in buckets.takeLast(24)) {
            if (BucketMath.isEmpty(b)) continue
            sb.append(b.month).append(':').append(BucketMath.hash(BucketMath.canonicalBytes(b))).append(';')
        }
        return sb.toString()
    }

    /**
     * Pulls `user_libraries` with a lightweight ~60-byte `updated_at` pre-check when [ifChangedOnly] is true,
     * cutting Supabase egress by >95% during idle background polling.
     */
    suspend fun pullLibrary(ifChangedOnly: Boolean = false): CloudPullResult = withContext(Dispatchers.IO) {
        val sess = ensureFreshSession() ?: return@withContext CloudPullResult.Error
        runCatching {
            val cachedTs = readLastUpdatedAt()
            if (ifChangedOnly && cachedTs != null) {
                val headReq = Request.Builder()
                    .url("$SUPABASE_URL/rest/v1/user_libraries?user_id=eq.${Uri.encode(sess.userId)}&select=updated_at&limit=1")
                    .header("apikey", SUPABASE_PUBLISHABLE_KEY)
                    .header("Authorization", "Bearer ${sess.accessToken}")
                    .get()
                    .build()
                val headCheck = http.newCall(headReq).execute().use { res ->
                    if (!res.isSuccessful) null
                    else {
                        val arr = JSONArray(res.body?.string().orEmpty().ifBlank { "[]" })
                        if (arr.length() == 0) "" else arr.getJSONObject(0).optString("updated_at", "")
                    }
                }
                if (headCheck == "") return@withContext CloudPullResult.Empty
                if (headCheck != null && headCheck == cachedTs) {
                    _lastSyncedAt.value = System.currentTimeMillis()
                    _syncStatus.value = "Cloud synced"
                    return@withContext CloudPullResult.Unchanged
                }
            }

            val req = Request.Builder()
                .url("$SUPABASE_URL/rest/v1/user_libraries?user_id=eq.${Uri.encode(sess.userId)}&select=data,updated_at&limit=1")
                .header("apikey", SUPABASE_PUBLISHABLE_KEY)
                .header("Authorization", "Bearer ${sess.accessToken}")
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return@withContext CloudPullResult.Error
                val arr = JSONArray(res.body?.string().orEmpty().ifBlank { "[]" })
                if (arr.length() == 0) return@withContext CloudPullResult.Empty
                val row = arr.getJSONObject(0)
                val updatedAt = row.optString("updated_at", "").takeIf { it.isNotBlank() }
                if (updatedAt != null) saveLastUpdatedAt(updatedAt)
                val data = row.optJSONObject("data") ?: return@withContext CloudPullResult.Empty
                CloudPullResult.Data(
                    CloudLibraryData(
                        liked = decodeTracks(data.optJSONArray("liked")),
                        history = decodeTracks(data.optJSONArray("history")),
                        playlists = decodePlaylists(data.optJSONArray("playlists")),
                        likedAt = decodeTsMap(data.optJSONObject("likedAt")),
                        unlikedAt = decodeTsMap(data.optJSONObject("unlikedAt")),
                        deletedPlaylistIds = decodeTsMap(data.optJSONObject("deletedPlaylistIds")),
                        listeningPeers = data.optJSONObject("listeningPeers"),
                    ),
                )
            }
        }.getOrDefault(CloudPullResult.Error)
    }

    /** Stable per-install device ID used to isolate this phone's Replay buckets in `listeningPeers`. */
    fun listeningDeviceId(): String {
        if (!this::prefs.isInitialized) return "android_default"
        val saved = prefs.getString(KEY_DEVICE_ID, null)
        if (!saved.isNullOrBlank() && saved.matches(Regex("^[a-zA-Z0-9_-]{3,64}$"))) return saved
        val bytes = ByteArray(6)
        SecureRandom().nextBytes(bytes)
        val hex = bytes.joinToString("") { "%02x".format(it) }
        val fresh = "android_$hex"
        prefs.edit().putString(KEY_DEVICE_ID, fresh).apply()
        return fresh
    }

    /**
     * Merges Desktop, Web, and other devices' listening buckets from Supabase into [PeerListening]
     * so Android's Replay / Playtime reflects listening across every device without double-counting.
     */
    suspend fun applyRemoteListeningPeers(peersObj: JSONObject?): Boolean = withContext(Dispatchers.IO) {
        if (peersObj == null || peersObj.length() == 0) return@withContext false
        val myId = listeningDeviceId()
        val existing = PeerListening.peers().associateBy { it.deviceId }
        var changed = false
        val keys = peersObj.keys()
        while (keys.hasNext()) {
            val peerId = keys.next()
            if (peerId == myId || !peerId.matches(Regex("^[a-zA-Z0-9_-]{3,64}$"))) continue
            val peerJson = peersObj.optJSONObject(peerId) ?: continue
            val name = peerJson.optString("name").ifBlank { peerId }
            val updatedAt = peerJson.optLong("updatedAt", System.currentTimeMillis())
            val monthsObj = peerJson.optJSONObject("months") ?: continue
            val mKeys = monthsObj.keys()
            while (mKeys.hasNext()) {
                val monthKey = mKeys.next()
                if (!monthKey.matches(Regex("^\\d{4}-\\d{2}$"))) continue
                val bucketObj = monthsObj.optJSONObject(monthKey) ?: continue
                runCatching {
                    val decoded = BucketMath.decode(bucketObj.toString().toByteArray(Charsets.UTF_8))
                    if (BucketMath.isEmpty(decoded)) return@runCatching
                    val canonical = BucketMath.canonicalBytes(decoded)
                    val hash = BucketMath.hash(canonical)
                    if (existing[peerId]?.months?.get(monthKey) != hash) {
                        PeerListening.putMonth(peerId, name, updatedAt, monthKey, canonical, hash)
                        changed = true
                    }
                }
            }
        }
        if (changed) {
            ListeningStats.peersChanged()
        }
        changed
    }

    private suspend fun buildListeningPeersPayload(): JSONObject {
        val out = JSONObject()
        val myId = listeningDeviceId()
        // 1. Preserve every remote peer currently held in PeerListening so Desktop/Web playtime is never wiped.
        for (peer in PeerListening.peers()) {
            if (peer.deviceId == myId || !peer.deviceId.matches(Regex("^[a-zA-Z0-9_-]{3,64}$"))) continue
            val monthsJson = JSONObject()
            for (monthKey in peer.months.keys) {
                val raw = PeerListening.readMonthBytes(peer.deviceId, monthKey) ?: continue
                runCatching { monthsJson.put(monthKey, JSONObject(String(raw, Charsets.UTF_8))) }
            }
            if (monthsJson.length() > 0) {
                out.put(
                    peer.deviceId,
                    JSONObject().apply {
                        put("deviceId", peer.deviceId)
                        put("name", peer.name.ifBlank { peer.deviceId })
                        put("updatedAt", peer.updatedAt)
                        put("months", monthsJson)
                    },
                )
            }
        }
        // 2. Attach this Android phone's own local listening buckets (never peer copies).
        val ownBuckets = runCatching { ListeningStats.exportAll() }.getOrDefault(emptyList())
        val ownMonths = JSONObject()
        for (bucket in ownBuckets.takeLast(24)) {
            if (BucketMath.isEmpty(bucket)) continue
            runCatching {
                val raw = String(BucketMath.canonicalBytes(bucket), Charsets.UTF_8)
                ownMonths.put(bucket.month, JSONObject(raw))
            }
        }
        if (ownMonths.length() > 0) {
            val deviceLabel = Build.MODEL?.trim()?.takeIf { it.isNotEmpty() } ?: "Wavly Android"
            out.put(
                myId,
                JSONObject().apply {
                    put("deviceId", myId)
                    put("name", deviceLabel)
                    put("updatedAt", System.currentTimeMillis())
                    put("months", ownMonths)
                },
            )
        }
        return out
    }

    suspend fun pushLibrary(
        liked: List<Song>,
        history: List<Song>,
        playlists: List<LocalPlaylist>,
        likedAt: Map<String, Long> = emptyMap(),
        unlikedAt: Map<String, Long> = emptyMap(),
        deletedPlaylistIds: Map<String, Long> = emptyMap(),
    ): Boolean = withContext(Dispatchers.IO) {
        val sess = ensureFreshSession() ?: return@withContext false
        runCatching {
            val ownBuckets = runCatching { ListeningStats.exportAll() }.getOrDefault(emptyList())
            val ownHash = computeOwnListeningHash(ownBuckets)
            val peersJson = buildListeningPeersPayload()
            val dataObj = JSONObject().apply {
                put("liked", encodeTracks(liked))
                put("history", encodeTracks(history.take(100)))
                put("playlists", encodePlaylists(playlists))
                put("likedAt", encodeTsMap(likedAt))
                put("unlikedAt", encodeTsMap(unlikedAt))
                put("deletedPlaylistIds", encodeTsMap(deletedPlaylistIds))
                if (peersJson.length() > 0) {
                    put("listeningPeers", peersJson)
                }
            }
            val nowIso = Instant.now().toString()
            val bodyObj = JSONObject().apply {
                put("user_id", sess.userId)
                put("data", dataObj)
                put("updated_at", nowIso)
            }.toString()
            val req = Request.Builder()
                .url("$SUPABASE_URL/rest/v1/user_libraries?on_conflict=user_id&select=updated_at")
                .header("apikey", SUPABASE_PUBLISHABLE_KEY)
                .header("Authorization", "Bearer ${sess.accessToken}")
                .header("Content-Type", "application/json")
                .header("Prefer", "return=representation,resolution=merge-duplicates")
                .post(bodyObj.toRequestBody("application/json".toMediaType()))
                .build()
            val ok = http.newCall(req).execute().use { res ->
                if (!res.isSuccessful) return@use false
                val respArr = runCatching { JSONArray(res.body?.string().orEmpty().ifBlank { "[]" }) }.getOrNull()
                val returnedTs = if (respArr != null && respArr.length() > 0) {
                    respArr.getJSONObject(0).optString("updated_at", "").ifBlank { nowIso }
                } else nowIso
                saveLastUpdatedAt(returnedTs)
                if (this@SupabaseAuthManager::prefs.isInitialized) {
                    prefs.edit().putString(KEY_LAST_OWN_STATS_HASH, ownHash).apply()
                }
                true
            }
            if (ok) {
                _lastSyncedAt.value = System.currentTimeMillis()
                _syncStatus.value = "Cloud synced"
            }
            ok
        }.getOrDefault(false)
    }

    fun signOut() {
        _session.value = null
        _pendingAuthCode.value = null
        _authError.value = null
        if (this::prefs.isInitialized) {
            prefs.edit()
                .remove(KEY_SESSION)
                .remove(KEY_PKCE_VERIFIER)
                .remove(KEY_LAST_UPDATED_AT)
                .remove(KEY_LAST_OWN_STATS_HASH)
                .apply()
        }
    }

    private fun saveSession(sess: SupabaseUserSession) {
        _session.value = sess
        if (!this::prefs.isInitialized) return
        val json = JSONObject().apply {
            put("accessToken", sess.accessToken)
            put("refreshToken", sess.refreshToken)
            put("expiresAtSec", sess.expiresAtSec)
            put("userId", sess.userId)
            put("email", sess.email)
            put("name", sess.name)
            put("avatarUrl", sess.avatarUrl ?: JSONObject.NULL)
        }.toString()
        prefs.edit().putString(KEY_SESSION, json).apply()
    }

    private fun readSavedSession(): SupabaseUserSession? {
        if (!this::prefs.isInitialized) return null
        val raw = prefs.getString(KEY_SESSION, null) ?: return null
        return runCatching {
            val obj = JSONObject(raw)
            val refresh = obj.optString("refreshToken")
            val uid = obj.optString("userId")
            if (refresh.isBlank() || uid.isBlank()) return null
            SupabaseUserSession(
                accessToken = obj.optString("accessToken"),
                refreshToken = refresh,
                expiresAtSec = obj.optLong("expiresAtSec", 0L),
                userId = uid,
                email = obj.optString("email"),
                name = obj.optString("name").ifBlank { displayNameFromEmail(obj.optString("email")) },
                avatarUrl = obj.optString("avatarUrl", "").takeIf { it.isNotBlank() && it != "null" },
            )
        }.getOrNull()
    }

    private fun parseSession(json: JSONObject, fallbackRefresh: String?): SupabaseUserSession? {
        val access = json.optString("access_token")
        val refresh = json.optString("refresh_token").ifBlank { fallbackRefresh.orEmpty() }
        val user = json.optJSONObject("user") ?: return null
        val uid = user.optString("id")
        if (access.isBlank() || refresh.isBlank() || uid.isBlank()) return null
        val expiresIn = json.optLong("expires_in", 3600L).coerceAtLeast(120L)
        val email = user.optString("email")
        val meta = user.optJSONObject("user_metadata")
        val name = meta?.optString("full_name")?.takeIf { it.isNotBlank() }
            ?: meta?.optString("name")?.takeIf { it.isNotBlank() }
            ?: displayNameFromEmail(email)
        val avatar = meta?.optString("avatar_url")?.takeIf { it.isNotBlank() && it != "null" }
            ?: meta?.optString("picture")?.takeIf { it.isNotBlank() && it != "null" }
        return SupabaseUserSession(
            accessToken = access,
            refreshToken = refresh,
            expiresAtSec = (System.currentTimeMillis() / 1000L) + expiresIn - 60L,
            userId = uid,
            email = email,
            name = name,
            avatarUrl = avatar,
        )
    }

    private fun generateCodeVerifier(): String {
        val bytes = ByteArray(32)
        SecureRandom().nextBytes(bytes)
        return Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
    }

    private fun codeChallengeS256(verifier: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.US_ASCII))
        return Base64.encodeToString(digest, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
    }

    // ---- Cross-platform JSON encoding (matches Web & Windows Native Rust `library.json` schema!) ----

    private fun encodeTracks(songs: List<Song>): JSONArray = JSONArray().apply {
        for (s in songs) {
            if (s.videoId.isBlank()) continue
            put(
                JSONObject().apply {
                    put("videoId", s.videoId)
                    put("title", s.title)
                    put(
                        "artists",
                        JSONArray().apply {
                            if (s.artist.isNotBlank()) {
                                put(
                                    JSONObject().apply {
                                        put("name", s.artist)
                                        put("id", s.artistId ?: JSONObject.NULL)
                                    },
                                )
                            }
                        },
                    )
                    if (!s.albumName.isNullOrBlank()) {
                        put(
                            "album",
                            JSONObject().apply {
                                put("name", s.albumName)
                                put("id", s.albumId ?: JSONObject.NULL)
                            },
                        )
                    } else {
                        put("album", JSONObject.NULL)
                    }
                    put("durationSec", parseDurationSec(s.durationText) ?: JSONObject.NULL)
                    put("explicit", false)
                    put("thumbnail", s.thumbnailUrl ?: JSONObject.NULL)
                },
            )
        }
    }

    private fun decodeTracks(arr: JSONArray?): List<Song> {
        if (arr == null) return emptyList()
        return buildList(arr.length()) {
            for (i in 0 until arr.length()) {
                val obj = arr.optJSONObject(i) ?: continue
                val vid = obj.optString("videoId")
                val title = obj.optString("title")
                if (vid.isBlank() || title.isBlank()) continue
                val artistsArr = obj.optJSONArray("artists")
                val artistNames = mutableListOf<String>()
                var firstArtistId: String? = null
                if (artistsArr != null) {
                    for (a in 0 until artistsArr.length()) {
                        val aObj = artistsArr.optJSONObject(a) ?: continue
                        val aName = aObj.optString("name")
                        if (aName.isNotBlank()) artistNames += aName
                        if (firstArtistId == null) {
                            firstArtistId = aObj.optString("id", "").takeIf { it.isNotBlank() && it != "null" }
                        }
                    }
                }
                val artist = artistNames.joinToString(", ").ifBlank { obj.optString("artist") }
                val albumObj = obj.optJSONObject("album")
                val durSec = obj.optDouble("durationSec", Double.NaN)
                val durText = if (!durSec.isNaN() && durSec > 0.0) {
                    val total = durSec.toLong()
                    "${total / 60}:${(total % 60).toString().padStart(2, '0')}"
                } else {
                    obj.optString("durationText", "").takeIf { it.isNotBlank() && it != "null" }
                }
                val thumb = obj.optString("thumbnail", "")
                    .ifBlank { obj.optString("thumbnailUrl", "") }
                    .takeIf { it.isNotBlank() && it != "null" }
                add(
                    Song(
                        videoId = vid,
                        title = title,
                        artist = artist,
                        thumbnailUrl = thumb,
                        durationText = durText,
                        artistId = firstArtistId,
                        albumId = albumObj?.optString("id", "")?.takeIf { it.isNotBlank() && it != "null" },
                        albumName = albumObj?.optString("name", "")?.takeIf { it.isNotBlank() && it != "null" },
                    ),
                )
            }
        }
    }

    private fun encodeTsMap(map: Map<String, Long>): JSONObject = JSONObject().apply {
        for ((k, v) in map) {
            if (k.isNotBlank() && v > 0L) put(k, v)
        }
    }

    private fun decodeTsMap(obj: JSONObject?): Map<String, Long> {
        if (obj == null) return emptyMap()
        val out = LinkedHashMap<String, Long>()
        val keys = obj.keys()
        while (keys.hasNext()) {
            val k = keys.next()
            val v = obj.optLong(k, 0L)
            if (k.isNotBlank() && v > 0L) out[k] = v
        }
        return out
    }

    private fun encodePlaylists(playlists: List<LocalPlaylist>): JSONArray = JSONArray().apply {
        for (pl in playlists) {
            put(
                JSONObject().apply {
                    put("id", pl.id)
                    put("name", pl.title)
                    if (!pl.description.isNullOrBlank()) put("description", pl.description)
                    if (!pl.coverImage.isNullOrBlank()) put("coverImage", pl.coverImage)
                    put("tracks", encodeTracks(pl.songs))
                    put("createdAt", pl.createdAt)
                    put("updatedAt", pl.updatedAt)
                    if (!pl.shareId.isNullOrBlank()) put("shareId", pl.shareId)
                    put("isPublic", pl.isPublic)
                },
            )
        }
    }

    private fun decodePlaylists(arr: JSONArray?): List<LocalPlaylist> {
        if (arr == null) return emptyList()
        val fallbackNow = System.currentTimeMillis()
        return buildList(arr.length()) {
            for (i in 0 until arr.length()) {
                val obj = arr.optJSONObject(i) ?: continue
                val id = obj.optString("id")
                val name = obj.optString("name").ifBlank { obj.optString("title") }
                if (id.isBlank() || name.isBlank()) continue
                val createdAt = obj.optLong("createdAt", fallbackNow).takeIf { it > 0L } ?: fallbackNow
                val updatedAt = obj.optLong("updatedAt", createdAt).takeIf { it > 0L } ?: createdAt
                add(
                    LocalPlaylist(
                        id = id,
                        title = name,
                        songs = decodeTracks(obj.optJSONArray("tracks") ?: obj.optJSONArray("songs")),
                        description = obj.optString("description", "").takeIf { it.isNotBlank() && it != "null" },
                        coverImage = obj.optString("coverImage", "").takeIf { it.isNotBlank() && it != "null" },
                        createdAt = createdAt,
                        updatedAt = updatedAt,
                        shareId = obj.optString("shareId", "").takeIf { it.isNotBlank() && it != "null" },
                        isPublic = obj.optBoolean("isPublic", false),
                    ),
                )
            }
        }
    }

    private fun parseDurationSec(text: String?): Long? {
        if (text.isNullOrBlank()) return null
        val parts = text.trim().split(':').mapNotNull { it.trim().toLongOrNull() }
        return when (parts.size) {
            2 -> parts[0] * 60 + parts[1]
            3 -> parts[0] * 3600 + parts[1] * 60 + parts[2]
            else -> null
        }
    }
}
