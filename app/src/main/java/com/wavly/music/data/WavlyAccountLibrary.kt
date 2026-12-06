package com.wavly.music.data

import android.content.Context
import android.content.SharedPreferences
import com.wavly.music.data.model.LikeStatus
import com.wavly.music.data.model.Song
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/**
 * Persistent on-device library (Liked Songs & Listening History) for native Wavly
 * Google accounts — zero YouTube Music session cookie required.
 *
 * Partitioned by account key (e.g. `google:user@gmail.com`) so switching Google
 * accounts keeps each listener's likes and history isolated, and signing back in
 * with the same Gmail restores everything immediately.
 */
object WavlyAccountLibrary {
    private const val PREF_NAME = "wavly_account_library"
    private const val KEY_PREFIX_LIKED = "liked:"
    private const val KEY_PREFIX_HISTORY = "history:"
    private const val DEFAULT_ACCOUNT_KEY = "default"
    private const val MAX_HISTORY = 100

    private lateinit var prefs: SharedPreferences
    private val lock = Any()
    private val io = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    @Volatile
    private var activeKey: String = DEFAULT_ACCOUNT_KEY

    private val _likedSongs = MutableStateFlow<List<Song>>(emptyList())
    val likedSongs: StateFlow<List<Song>> = _likedSongs.asStateFlow()

    private val _history = MutableStateFlow<List<Song>>(emptyList())
    val history: StateFlow<List<Song>> = _history.asStateFlow()

    fun init(context: Context, initialAccountKey: String? = null) {
        if (!this::prefs.isInitialized) {
            prefs = context.applicationContext.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
        }
        setActiveAccount(initialAccountKey)
    }

    fun setActiveAccount(accountKey: String?) {
        val nextKey = accountKey?.trim()?.lowercase()?.takeIf { it.isNotEmpty() } ?: DEFAULT_ACCOUNT_KEY
        synchronized(lock) {
            activeKey = nextKey
            if (!this::prefs.isInitialized) return
            _likedSongs.value = decodeSongs(prefs.getString(KEY_PREFIX_LIKED + nextKey, null))
            _history.value = decodeSongs(prefs.getString(KEY_PREFIX_HISTORY + nextKey, null))
        }
    }

    fun isLiked(videoId: String): Boolean =
        _likedSongs.value.any { it.videoId == videoId }

    /** Seeds [LikeState] with every song currently liked in the active Wavly account. */
    fun seedLikeState() {
        _likedSongs.value.forEach { song ->
            LikeState.rememberStated(song.videoId, LikeStatus.LIKE)
        }
    }

    fun setLiked(song: Song, liked: Boolean) {
        if (song.videoId.isBlank()) return
        val key: String
        val updated: List<Song>
        synchronized(lock) {
            key = activeKey
            val current = _likedSongs.value
            updated = if (liked) {
                listOf(song.sanitized()) + current.filterNot { it.videoId == song.videoId }
            } else {
                current.filterNot { it.videoId == song.videoId }
            }
            _likedSongs.value = updated
        }
        persistAsync(KEY_PREFIX_LIKED + key, updated)
    }

    fun setLikedById(videoId: String, liked: Boolean, fallbackSong: Song? = null) {
        if (videoId.isBlank()) return
        val existing = _likedSongs.value.firstOrNull { it.videoId == videoId }
            ?: _history.value.firstOrNull { it.videoId == videoId }
            ?: fallbackSong
        if (liked) {
            val song = existing ?: Song(
                videoId = videoId,
                title = videoId,
                artist = "",
                thumbnailUrl = null,
            )
            setLiked(song, true)
        } else {
            val key: String
            val updated: List<Song>
            synchronized(lock) {
                key = activeKey
                updated = _likedSongs.value.filterNot { it.videoId == videoId }
                _likedSongs.value = updated
            }
            persistAsync(KEY_PREFIX_LIKED + key, updated)
        }
    }

    fun recordPlay(song: Song) {
        if (song.videoId.isBlank() || song.title.isBlank()) return
        val key: String
        val updated: List<Song>
        synchronized(lock) {
            key = activeKey
            val current = _history.value
            val clean = song.sanitized()
            updated = (listOf(clean) + current.filterNot { it.videoId == clean.videoId })
                .take(MAX_HISTORY)
            _history.value = updated
        }
        persistAsync(KEY_PREFIX_HISTORY + key, updated)
    }

    fun removeFromHistory(videoId: String) {
        if (videoId.isBlank()) return
        val key: String
        val updated: List<Song>
        synchronized(lock) {
            key = activeKey
            updated = _history.value.filterNot { it.videoId == videoId }
            _history.value = updated
        }
        persistAsync(KEY_PREFIX_HISTORY + key, updated)
    }

    /** Merges cloud-synced liked songs and history with on-device records without duplicates. */
    fun mergeFromCloud(remoteLiked: List<Song>, remoteHistory: List<Song>) {
        val key: String
        val mergedLiked: List<Song>
        val mergedHistory: List<Song>
        synchronized(lock) {
            key = activeKey
            val likedSeen = HashSet<String>()
            mergedLiked = (remoteLiked + _likedSongs.value)
                .filter { it.videoId.isNotBlank() && likedSeen.add(it.videoId) }
                .map { it.sanitized() }
            val histSeen = HashSet<String>()
            mergedHistory = (remoteHistory + _history.value)
                .filter { it.videoId.isNotBlank() && histSeen.add(it.videoId) }
                .map { it.sanitized() }
                .take(MAX_HISTORY)
            _likedSongs.value = mergedLiked
            _history.value = mergedHistory
        }
        persistAsync(KEY_PREFIX_LIKED + key, mergedLiked)
        persistAsync(KEY_PREFIX_HISTORY + key, mergedHistory)
        seedLikeState()
    }

    private fun Song.sanitized(): Song = copy(
        setVideoId = null,
        feedbackToken = null,
    )

    private fun persistAsync(prefKey: String, songs: List<Song>) {
        if (!this::prefs.isInitialized) return
        val snapshot = songs.toList()
        io.launch {
            runCatching {
                prefs.edit().putString(prefKey, encodeSongs(snapshot)).apply()
            }
        }
    }

    private fun encodeSongs(songs: List<Song>): String {
        val arr = JSONArray()
        for (song in songs) {
            arr.put(
                JSONObject().apply {
                    put("videoId", song.videoId)
                    put("title", song.title)
                    put("artist", song.artist)
                    put("thumbnailUrl", song.thumbnailUrl ?: JSONObject.NULL)
                    put("durationText", song.durationText ?: JSONObject.NULL)
                    put("artistId", song.artistId ?: JSONObject.NULL)
                    put("albumId", song.albumId ?: JSONObject.NULL)
                    put("albumName", song.albumName ?: JSONObject.NULL)
                    put("isVideo", song.isVideo)
                },
            )
        }
        return arr.toString()
    }

    private fun decodeSongs(raw: String?): List<Song> {
        if (raw.isNullOrBlank()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList(arr.length()) {
                for (i in 0 until arr.length()) {
                    val obj = arr.getJSONObject(i)
                    val videoId = obj.optString("videoId", "")
                    if (videoId.isBlank()) continue
                    add(
                        Song(
                            videoId = videoId,
                            title = obj.optString("title", ""),
                            artist = obj.optString("artist", ""),
                            thumbnailUrl = obj.optString("thumbnailUrl", "").takeIf { it.isNotBlank() && it != "null" },
                            durationText = obj.optString("durationText", "").takeIf { it.isNotBlank() && it != "null" },
                            artistId = obj.optString("artistId", "").takeIf { it.isNotBlank() && it != "null" },
                            albumId = obj.optString("albumId", "").takeIf { it.isNotBlank() && it != "null" },
                            albumName = obj.optString("albumName", "").takeIf { it.isNotBlank() && it != "null" },
                            isVideo = obj.optBoolean("isVideo", false),
                        ),
                    )
                }
            }
        }.getOrDefault(emptyList())
    }
}
