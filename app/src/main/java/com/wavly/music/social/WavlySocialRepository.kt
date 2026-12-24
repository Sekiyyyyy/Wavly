package com.wavly.music.social

import android.content.Intent
import android.net.Uri
import com.wavly.music.auth.SupabaseAuthManager
import com.wavly.music.data.model.Song
import com.wavly.music.data.spotify.LocalPlaylist
import com.wavly.music.data.spotify.LocalPlaylistStore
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
import java.security.SecureRandom
import java.util.concurrent.TimeUnit

data class WavlyUserProfile(
    val userId: String,
    val username: String,
    val displayName: String,
    val bio: String = "",
    val avatarUrl: String? = null,
    val bannerUrl: String? = null,
    val isPublic: Boolean = true,
)

data class WavlyFollowStats(
    val followersCount: Int = 0,
    val followingCount: Int = 0,
    val isFollowing: Boolean = false,
)

data class WavlySharedPlaylist(
    val id: String,
    val ownerId: String,
    val sourcePlaylistId: String,
    val name: String,
    val description: String = "",
    val coverImage: String? = null,
    val tracks: List<Song> = emptyList(),
    val owner: WavlyUserProfile? = null,
)

/**
 * Supabase REST client for Wavly social features:
 * - Custom Profiles (`public.user_profiles`)
 * - Follow Graph (`public.user_follows`)
 * - Spotify-style Shared Playlists (`public.shared_playlists`)
 */
object WavlySocialRepository {
    const val PUBLIC_WEB_ORIGIN = "https://wavly.kyverse.my.id"

    /** The site, and where it was before. */
    private val WEB_HOSTS = setOf("wavly.kyverse.my.id", "wavly-web.vercel.app")

    private val http: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .build()
    }

    private val _myProfile = MutableStateFlow<WavlyUserProfile?>(null)
    val myProfile: StateFlow<WavlyUserProfile?> = _myProfile.asStateFlow()

    private val _schemaMissing = MutableStateFlow(false)
    val schemaMissing: StateFlow<Boolean> = _schemaMissing.asStateFlow()

    private val _pendingSharedPlaylistId = MutableStateFlow<String?>(null)
    val pendingSharedPlaylistId: StateFlow<String?> = _pendingSharedPlaylistId.asStateFlow()

    private val _pendingProfileHandle = MutableStateFlow<String?>(null)
    val pendingProfileHandle: StateFlow<String?> = _pendingProfileHandle.asStateFlow()

    fun consumeDeepLink(intent: Intent?): Boolean {
        val data = intent?.data ?: return false
        val scheme = data.scheme?.lowercase() ?: return false
        val host = data.host?.lowercase() ?: ""
        val segs = data.pathSegments.orEmpty()

        if (scheme == "wavly") {
            if (host == "playlist" && segs.isNotEmpty()) {
                _pendingSharedPlaylistId.value = segs[0]
                return true
            }
            if (host == "u" && segs.isNotEmpty()) {
                _pendingProfileHandle.value = normalizeUsername(segs[0])
                return true
            }
        }
        if ((scheme == "https" || scheme == "http") && host in WEB_HOSTS) {
            if (segs.size >= 2 && segs[0] == "p") {
                _pendingSharedPlaylistId.value = segs[1]
                return true
            }
            if (segs.size >= 2 && segs[0] == "u") {
                _pendingProfileHandle.value = normalizeUsername(segs[1])
                return true
            }
        }
        return false
    }

    fun clearPendingSharedPlaylist() {
        _pendingSharedPlaylistId.value = null
    }

    fun clearPendingProfileHandle() {
        _pendingProfileHandle.value = null
    }

    fun clearCache() {
        _myProfile.value = null
    }

    fun normalizeUsername(raw: String): String =
        raw.trim()
            .lowercase()
            .removePrefix("@")
            .replace(Regex("[^a-z0-9._]"), "")
            .take(24)

    fun isValidUsername(username: String): Boolean =
        Regex("^[a-z0-9._]{3,24}$").matches(username)

    private fun randomShareId(): String {
        val alphabet = "abcdefghjkmnpqrstuvwxyz23456789"
        val rng = SecureRandom()
        return buildString(10) {
            repeat(10) { append(alphabet[rng.nextInt(alphabet.length)]) }
        }
    }

    private fun defaultUsername(name: String, email: String, userId: String): String {
        val fromEmail = normalizeUsername(email.substringBefore('@'))
        if (fromEmail.length >= 3) return fromEmail
        val fromName = normalizeUsername(name.replace(Regex("\\s+"), "."))
        if (fromName.length >= 3) return fromName
        return "wavly_${userId.replace("-", "").take(8)}"
    }

    private fun checkMissingTable(code: Int, body: String): Boolean {
        if (code == 404 || body.contains("PGRST205") || body.contains("does not exist")) {
            _schemaMissing.value = true
            return true
        }
        return false
    }

    private suspend fun Request.Builder.withSupabaseHeaders(includeAuth: Boolean): Request.Builder {
        header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
        if (includeAuth) {
            val sess = SupabaseAuthManager.ensureFreshSession()
            if (sess != null && sess.accessToken.isNotBlank()) {
                header("Authorization", "Bearer ${sess.accessToken}")
            }
        }
        return this
    }

    suspend fun ensureMyProfile(): WavlyUserProfile? = withContext(Dispatchers.IO) {
        val sess = SupabaseAuthManager.ensureFreshSession() ?: run {
            _myProfile.value = null
            return@withContext null
        }
        fetchProfileById(sess.userId)?.let { existing ->
            _myProfile.value = existing
            _schemaMissing.value = false
            return@withContext existing
        }
        if (_schemaMissing.value) return@withContext null

        val base = defaultUsername(sess.name, sess.email, sess.userId)
        val suffix = sess.userId.replace("-", "").take(4)
        for (candidate in listOf(base, "${base.take(19)}_$suffix")) {
            val body = JSONObject().apply {
                put("user_id", sess.userId)
                put("username", candidate)
                put("display_name", sess.name.ifBlank { candidate })
                put("bio", "")
                put("avatar_url", sess.avatarUrl ?: JSONObject.NULL)
                put("banner_url", JSONObject.NULL)
                put("is_public", true)
            }.toString()
            val req = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_profiles?on_conflict=user_id")
                .header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
                .header("Authorization", "Bearer ${sess.accessToken}")
                .header("Content-Type", "application/json")
                .header("Prefer", "return=representation,resolution=merge-duplicates")
                .post(body.toRequestBody("application/json".toMediaType()))
                .build()
            val parsed = runCatching {
                http.newCall(req).execute().use { res ->
                    val txt = res.body?.string().orEmpty()
                    if (!res.isSuccessful) {
                        checkMissingTable(res.code, txt)
                        return@use null
                    }
                    val arr = JSONArray(txt.ifBlank { "[]" })
                    if (arr.length() > 0) parseProfile(arr.getJSONObject(0)) else null
                }
            }.getOrNull()
            if (parsed != null) {
                _myProfile.value = parsed
                _schemaMissing.value = false
                return@withContext parsed
            }
        }
        null
    }

    suspend fun updateMyProfile(
        displayName: String,
        username: String,
        bio: String,
        isPublic: Boolean,
        avatarUrl: String? = null,
        bannerUrl: String? = null,
        overrideAvatar: Boolean = false,
        overrideBanner: Boolean = false,
    ): Result<WavlyUserProfile> = withContext(Dispatchers.IO) {
        val sess = SupabaseAuthManager.ensureFreshSession()
            ?: return@withContext Result.failure(IllegalStateException("Silakan login dengan akun Wavly terlebih dahulu."))
        val cleanHandle = normalizeUsername(username)
        if (!isValidUsername(cleanHandle)) {
            return@withContext Result.failure(
                IllegalArgumentException("Username harus 3–24 karakter (huruf kecil, angka, titik, underscore)."),
            )
        }
        val cleanName = displayName.trim().take(48)
        if (cleanName.isBlank()) {
            return@withContext Result.failure(IllegalArgumentException("Nama tampilan tidak boleh kosong."))
        }
        val cur = _myProfile.value
        val nextAvatar = if (overrideAvatar) avatarUrl else (cur?.avatarUrl ?: sess.avatarUrl)
        val nextBanner = if (overrideBanner) bannerUrl else cur?.bannerUrl
        val payload = JSONObject().apply {
            put("user_id", sess.userId)
            put("username", cleanHandle)
            put("display_name", cleanName)
            put("bio", bio.trim().take(220))
            put("avatar_url", nextAvatar ?: JSONObject.NULL)
            put("banner_url", nextBanner ?: JSONObject.NULL)
            put("is_public", isPublic)
        }.toString()

        runCatching {
            val req = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_profiles?on_conflict=user_id")
                .header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
                .header("Authorization", "Bearer ${sess.accessToken}")
                .header("Content-Type", "application/json")
                .header("Prefer", "return=representation,resolution=merge-duplicates")
                .post(payload.toRequestBody("application/json".toMediaType()))
                .build()
            http.newCall(req).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (!res.isSuccessful) {
                    if (checkMissingTable(res.code, txt)) {
                        error("Jalankan social_schema.sql di Supabase SQL Editor terlebih dahulu.")
                    }
                    if (res.code == 401 || res.code == 403 || txt.contains("42501")) {
                        error("Izin akses Supabase ditolak (HTTP ${res.code}) — jalankan SQL GRANT di Supabase.")
                    }
                    if (res.code == 409 || txt.contains("23505")) {
                        error("Username @$cleanHandle sudah dipakai pengguna lain.")
                    }
                    error("Gagal menyimpan profil (HTTP ${res.code}).")
                }
                val arr = JSONArray(txt.ifBlank { "[]" })
                val updated = if (arr.length() > 0) parseProfile(arr.getJSONObject(0)) else null
                if (updated == null) error("Profil tersimpan tapi gagal dibaca balik.")
                _myProfile.value = updated
                _schemaMissing.value = false
                updated
            }
        }
    }

    suspend fun fetchProfileById(userId: String): WavlyUserProfile? = withContext(Dispatchers.IO) {
        if (userId.isBlank()) return@withContext null
        runCatching {
            val req = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_profiles?user_id=eq.${Uri.encode(userId)}&select=*&limit=1")
                .withSupabaseHeaders(includeAuth = SupabaseAuthManager.session.value != null)
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (!res.isSuccessful) {
                    checkMissingTable(res.code, txt)
                    return@use null
                }
                val arr = JSONArray(txt.ifBlank { "[]" })
                if (arr.length() > 0) parseProfile(arr.getJSONObject(0)) else null
            }
        }.getOrNull()
    }

    suspend fun fetchProfileByUsername(raw: String): WavlyUserProfile? = withContext(Dispatchers.IO) {
        val handle = normalizeUsername(raw)
        if (handle.isBlank()) return@withContext null
        runCatching {
            val req = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_profiles?username=ilike.${Uri.encode(handle)}&select=*&limit=1")
                .withSupabaseHeaders(includeAuth = SupabaseAuthManager.session.value != null)
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (!res.isSuccessful) {
                    checkMissingTable(res.code, txt)
                    return@use null
                }
                val arr = JSONArray(txt.ifBlank { "[]" })
                if (arr.length() > 0) parseProfile(arr.getJSONObject(0)) else null
            }
        }.getOrNull()
    }

    suspend fun searchProfiles(rawQuery: String, limit: Int = 12): List<WavlyUserProfile> = withContext(Dispatchers.IO) {
        val q = rawQuery.trim().removePrefix("@").replace(Regex("[,*()]"), "")
        val url = if (q.isBlank()) {
            "${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_profiles?is_public=eq.true&select=*&order=updated_at.desc&limit=$limit"
        } else {
            val filter = Uri.encode("(username.ilike.*$q*,display_name.ilike.*$q*)")
            "${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_profiles?or=$filter&is_public=eq.true&select=*&order=updated_at.desc&limit=$limit"
        }
        runCatching {
            val req = Request.Builder()
                .url(url)
                .withSupabaseHeaders(includeAuth = SupabaseAuthManager.session.value != null)
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (!res.isSuccessful) {
                    checkMissingTable(res.code, txt)
                    return@use emptyList()
                }
                val arr = JSONArray(txt.ifBlank { "[]" })
                buildList(arr.length()) {
                    for (i in 0 until arr.length()) {
                        parseProfile(arr.getJSONObject(i))?.let(::add)
                    }
                }
            }
        }.getOrDefault(emptyList())
    }

    suspend fun fetchFollowStats(targetUserId: String): WavlyFollowStats = withContext(Dispatchers.IO) {
        val myId = SupabaseAuthManager.session.value?.userId
        val hasAuth = myId != null
        runCatching {
            val followersReq = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_follows?following_id=eq.${Uri.encode(targetUserId)}&select=follower_id")
                .withSupabaseHeaders(includeAuth = hasAuth)
                .get()
                .build()
            val followingReq = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${Uri.encode(targetUserId)}&select=following_id")
                .withSupabaseHeaders(includeAuth = hasAuth)
                .get()
                .build()
            val followersCount = http.newCall(followersReq).execute().use { res ->
                if (res.isSuccessful) JSONArray(res.body?.string().orEmpty().ifBlank { "[]" }).length() else 0
            }
            val followingCount = http.newCall(followingReq).execute().use { res ->
                if (res.isSuccessful) JSONArray(res.body?.string().orEmpty().ifBlank { "[]" }).length() else 0
            }
            val isFollowing = if (myId != null && myId != targetUserId) {
                val relReq = Request.Builder()
                    .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${Uri.encode(myId)}&following_id=eq.${Uri.encode(targetUserId)}&select=follower_id")
                    .withSupabaseHeaders(includeAuth = true)
                    .get()
                    .build()
                http.newCall(relReq).execute().use { res ->
                    res.isSuccessful && JSONArray(res.body?.string().orEmpty().ifBlank { "[]" }).length() > 0
                }
            } else {
                false
            }
            WavlyFollowStats(followersCount, followingCount, isFollowing)
        }.getOrDefault(WavlyFollowStats())
    }

    suspend fun listFollowProfiles(targetUserId: String, followers: Boolean): List<WavlyUserProfile> =
        withContext(Dispatchers.IO) {
            if (targetUserId.isBlank()) return@withContext emptyList()
            val hasAuth = SupabaseAuthManager.session.value != null
            runCatching {
                val url = if (followers) {
                    "${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_follows?following_id=eq.${Uri.encode(targetUserId)}&select=follower_id&limit=80"
                } else {
                    "${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${Uri.encode(targetUserId)}&select=following_id&limit=80"
                }
                val req = Request.Builder()
                    .url(url)
                    .withSupabaseHeaders(includeAuth = hasAuth)
                    .get()
                    .build()
                val ids = http.newCall(req).execute().use { res ->
                    if (!res.isSuccessful) return@use emptyList<String>()
                    val arr = JSONArray(res.body?.string().orEmpty().ifBlank { "[]" })
                    buildList(arr.length()) {
                        for (i in 0 until arr.length()) {
                            val id = arr.optJSONObject(i)?.optString(if (followers) "follower_id" else "following_id")
                            if (!id.isNullOrBlank()) add(id)
                        }
                    }
                }
                if (ids.isEmpty()) return@withContext emptyList()
                val inExpr = ids.joinToString(",") { "\"$it\"" }
                val profReq = Request.Builder()
                    .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_profiles?user_id=in.(${Uri.encode(inExpr)})&select=*")
                    .withSupabaseHeaders(includeAuth = hasAuth)
                    .get()
                    .build()
                http.newCall(profReq).execute().use { res ->
                    if (!res.isSuccessful) return@use emptyList()
                    val arr = JSONArray(res.body?.string().orEmpty().ifBlank { "[]" })
                    buildList(arr.length()) {
                        for (i in 0 until arr.length()) {
                            parseProfile(arr.getJSONObject(i))?.let(::add)
                        }
                    }
                }
            }.getOrDefault(emptyList())
        }

    suspend fun toggleFollow(targetUserId: String, currentlyFollowing: Boolean): Result<Boolean> =
        withContext(Dispatchers.IO) {
            val sess = SupabaseAuthManager.ensureFreshSession()
                ?: return@withContext Result.failure(IllegalStateException("Login akun Wavly untuk follow pengguna."))
            if (sess.userId == targetUserId) return@withContext Result.success(false)
            runCatching {
                if (currentlyFollowing) {
                    val req = Request.Builder()
                        .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${Uri.encode(sess.userId)}&following_id=eq.${Uri.encode(targetUserId)}")
                        .header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
                        .header("Authorization", "Bearer ${sess.accessToken}")
                        .delete()
                        .build()
                    http.newCall(req).execute().use { res ->
                        if (!res.isSuccessful) error("Gagal unfollow")
                    }
                    false
                } else {
                    val body = JSONObject().apply {
                        put("follower_id", sess.userId)
                        put("following_id", targetUserId)
                    }.toString()
                    val req = Request.Builder()
                        .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/user_follows")
                        .header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
                        .header("Authorization", "Bearer ${sess.accessToken}")
                        .header("Content-Type", "application/json")
                        .header("Prefer", "resolution=ignore-duplicates")
                        .post(body.toRequestBody("application/json".toMediaType()))
                        .build()
                    http.newCall(req).execute().use { res ->
                        val txt = res.body?.string().orEmpty()
                        if (!res.isSuccessful) {
                            checkMissingTable(res.code, txt)
                            error("Gagal follow")
                        }
                    }
                    true
                }
            }
        }

    suspend fun publishSharedPlaylist(playlist: LocalPlaylist): Result<String> = withContext(Dispatchers.IO) {
        val sess = SupabaseAuthManager.ensureFreshSession()
            ?: return@withContext Result.failure(
                IllegalStateException("Masuk dengan akun Wavly terlebih dahulu untuk membagikan playlist."),
            )
        if (_myProfile.value == null) ensureMyProfile()

        val shareId = playlist.shareId?.takeIf { it.isNotBlank() } ?: randomShareId()
        val tracksArr = JSONArray().apply {
            for (s in playlist.songs) {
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
                        put("album", JSONObject.NULL)
                        put("durationSec", JSONObject.NULL)
                        put("explicit", false)
                        put("thumbnail", s.thumbnailUrl ?: JSONObject.NULL)
                    },
                )
            }
        }
        val payload = JSONObject().apply {
            put("id", shareId)
            put("owner_id", sess.userId)
            put("source_playlist_id", playlist.id)
            put("name", playlist.title)
            put("description", playlist.description.orEmpty())
            put("cover_image", playlist.coverImage ?: JSONObject.NULL)
            put("tracks", tracksArr)
            put("is_public", true)
        }.toString()

        runCatching {
            // 1. Check if already shared so the public link stays stable across devices.
            val lookupReq = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/shared_playlists?owner_id=eq.${Uri.encode(sess.userId)}&source_playlist_id=eq.${Uri.encode(playlist.id)}&select=id&limit=1")
                .header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
                .header("Authorization", "Bearer ${sess.accessToken}")
                .get()
                .build()
            var existingId: String? = null
            http.newCall(lookupReq).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (res.isSuccessful) {
                    existingId = JSONArray(txt.ifBlank { "[]" }).optJSONObject(0)?.optString("id")?.takeIf { it.isNotBlank() }
                } else if (res.code == 401 || res.code == 403 || txt.contains("42501")) {
                    error("Izin akses Supabase ditolak (HTTP ${res.code}) — jalankan SQL GRANT di Supabase.")
                }
            }

            val finalShareId = existingId ?: shareId
            val req = if (existingId != null) {
                val patchBody = JSONObject().apply {
                    put("name", playlist.title)
                    put("description", playlist.description.orEmpty())
                    put("cover_image", playlist.coverImage ?: JSONObject.NULL)
                    put("tracks", tracksArr)
                    put("is_public", true)
                }.toString()
                Request.Builder()
                    .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/shared_playlists?id=eq.${Uri.encode(existingId)}")
                    .header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
                    .header("Authorization", "Bearer ${sess.accessToken}")
                    .header("Content-Type", "application/json")
                    .header("Prefer", "return=representation")
                    .patch(patchBody.toRequestBody("application/json".toMediaType()))
                    .build()
            } else {
                Request.Builder()
                    .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/shared_playlists")
                    .header("apikey", SupabaseAuthManager.SUPABASE_PUBLISHABLE_KEY)
                    .header("Authorization", "Bearer ${sess.accessToken}")
                    .header("Content-Type", "application/json")
                    .header("Prefer", "return=representation")
                    .post(payload.toRequestBody("application/json".toMediaType()))
                    .build()
            }
            http.newCall(req).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (!res.isSuccessful) {
                    if (checkMissingTable(res.code, txt)) {
                        error("Jalankan social_schema.sql di Supabase SQL Editor terlebih dahulu.")
                    }
                    if (res.code == 401 || res.code == 403 || txt.contains("42501")) {
                        error("Izin akses Supabase ditolak (HTTP ${res.code}) — jalankan SQL GRANT di Supabase.")
                    }
                    error("Gagal membagikan playlist (HTTP ${res.code}).")
                }
                val arr = JSONArray(txt.ifBlank { "[]" })
                val returnedId = arr.optJSONObject(0)?.optString("id")?.takeIf { it.isNotBlank() } ?: finalShareId
                LocalPlaylistStore.updateShareMeta(playlist.id, returnedId, isPublic = true)
                "$PUBLIC_WEB_ORIGIN/p/${Uri.encode(returnedId)}"
            }
        }
    }

    suspend fun fetchSharedPlaylist(shareId: String): WavlySharedPlaylist? = withContext(Dispatchers.IO) {
        if (shareId.isBlank()) return@withContext null
        runCatching {
            val req = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/shared_playlists?id=eq.${Uri.encode(shareId)}&select=*&limit=1")
                .withSupabaseHeaders(includeAuth = SupabaseAuthManager.session.value != null)
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (!res.isSuccessful) {
                    checkMissingTable(res.code, txt)
                    return@use null
                }
                val arr = JSONArray(txt.ifBlank { "[]" })
                val obj = arr.optJSONObject(0) ?: return@use null
                val ownerId = obj.optString("owner_id")
                val owner = if (ownerId.isNotBlank()) fetchProfileById(ownerId) else null
                parseSharedPlaylist(obj, owner)
            }
        }.getOrNull()
    }

    suspend fun fetchPublicPlaylistsByOwner(ownerId: String): List<WavlySharedPlaylist> = withContext(Dispatchers.IO) {
        if (ownerId.isBlank()) return@withContext emptyList()
        runCatching {
            val req = Request.Builder()
                .url("${SupabaseAuthManager.SUPABASE_URL}/rest/v1/shared_playlists?owner_id=eq.${Uri.encode(ownerId)}&is_public=eq.true&select=*&order=updated_at.desc&limit=25")
                .withSupabaseHeaders(includeAuth = SupabaseAuthManager.session.value != null)
                .get()
                .build()
            http.newCall(req).execute().use { res ->
                val txt = res.body?.string().orEmpty()
                if (!res.isSuccessful) return@use emptyList()
                val arr = JSONArray(txt.ifBlank { "[]" })
                buildList(arr.length()) {
                    for (i in 0 until arr.length()) {
                        parseSharedPlaylist(arr.getJSONObject(i), null)?.let(::add)
                    }
                }
            }
        }.getOrDefault(emptyList())
    }

    private fun parseProfile(obj: JSONObject): WavlyUserProfile? {
        val uid = obj.optString("user_id")
        val handle = obj.optString("username")
        if (uid.isBlank() || handle.isBlank()) return null
        return WavlyUserProfile(
            userId = uid,
            username = handle,
            displayName = obj.optString("display_name").ifBlank { handle },
            bio = obj.optString("bio", ""),
            avatarUrl = obj.optString("avatar_url", "").takeIf { it.isNotBlank() && it != "null" },
            bannerUrl = obj.optString("banner_url", "").takeIf { it.isNotBlank() && it != "null" },
            isPublic = obj.optBoolean("is_public", true),
        )
    }

    private fun parseSharedPlaylist(obj: JSONObject, owner: WavlyUserProfile?): WavlySharedPlaylist? {
        val id = obj.optString("id")
        val name = obj.optString("name")
        if (id.isBlank() || name.isBlank()) return null
        val tracksArr = obj.optJSONArray("tracks")
        val tracks = buildList {
            if (tracksArr != null) {
                for (i in 0 until tracksArr.length()) {
                    val t = tracksArr.optJSONObject(i) ?: continue
                    val vid = t.optString("videoId")
                    val title = t.optString("title")
                    if (vid.isBlank() || title.isBlank()) continue
                    val artistsArr = t.optJSONArray("artists")
                    val artistNames = mutableListOf<String>()
                    if (artistsArr != null) {
                        for (a in 0 until artistsArr.length()) {
                            artistsArr.optJSONObject(a)?.optString("name")?.takeIf { it.isNotBlank() }?.let(artistNames::add)
                        }
                    }
                    val artist = artistNames.joinToString(", ").ifBlank { t.optString("artist") }
                    val thumb = t.optString("thumbnail", "")
                        .ifBlank { t.optString("thumbnailUrl", "") }
                        .takeIf { it.isNotBlank() && it != "null" }
                    add(
                        Song(
                            videoId = vid,
                            title = title,
                            artist = artist,
                            thumbnailUrl = thumb,
                        ),
                    )
                }
            }
        }
        return WavlySharedPlaylist(
            id = id,
            ownerId = obj.optString("owner_id"),
            sourcePlaylistId = obj.optString("source_playlist_id", id),
            name = name,
            description = obj.optString("description", ""),
            coverImage = obj.optString("cover_image", "").takeIf { it.isNotBlank() && it != "null" },
            tracks = tracks,
            owner = owner,
        )
    }
}
