package com.wavly.music.data.spotify

import android.content.Context
import android.content.SharedPreferences
import com.wavly.music.data.model.Song
import com.wavly.music.data.model.withOwnArtistNames
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONArray
import org.json.JSONObject

data class LocalPlaylist(
    val id: String,
    val title: String,
    val songs: List<Song>,
    val description: String? = null,
    val coverImage: String? = null,
    val createdAt: Long = System.currentTimeMillis(),
    val updatedAt: Long = createdAt,
    val shareId: String? = null,
    val isPublic: Boolean = false,
) {
    val browseId: String get() = "local:playlist:$id"
}

object LocalPlaylistStore {
    private const val PREF_NAME = "wavly_local_playlists"
    private const val KEY_PLAYLISTS = "playlists_json"
    private const val KEY_DELETED_IDS = "deleted_playlists_json"

    private lateinit var prefs: SharedPreferences

    private val _playlists = MutableStateFlow<List<LocalPlaylist>>(emptyList())
    val playlists = _playlists.asStateFlow()

    @Volatile
    private var deletedIds: Map<String, Long> = emptyMap()

    fun init(context: Context) {
        prefs = context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
        load()
    }

    fun deletedPlaylistIdsSnapshot(): Map<String, Long> = deletedIds

    private fun load() {
        if (!this::prefs.isInitialized) return
        prefs.getString(KEY_DELETED_IDS, null)?.let { rawDel ->
            runCatching {
                val obj = JSONObject(rawDel)
                val map = LinkedHashMap<String, Long>()
                val keys = obj.keys()
                while (keys.hasNext()) {
                    val k = keys.next()
                    val v = obj.optLong(k, 0L)
                    if (v > 0L) map[k] = v
                }
                deletedIds = map
            }
        }
        val raw = prefs.getString(KEY_PLAYLISTS, null) ?: return
        runCatching {
            val list = mutableListOf<LocalPlaylist>()
            val jsonArray = JSONArray(raw)
            for (i in 0 until jsonArray.length()) {
                val obj = jsonArray.getJSONObject(i)
                val id = obj.getString("id")
                val title = obj.getString("title")
                val songsArray = obj.getJSONArray("songs")
                val songs = mutableListOf<Song>()
                for (j in 0 until songsArray.length()) {
                    val sObj = songsArray.getJSONObject(j)
                    val song = Song(
                        videoId = sObj.optString("videoId", ""),
                        title = sObj.optString("title", ""),
                        artist = sObj.optString("artist", ""),
                        thumbnailUrl = sObj.optString("thumbnailUrl", null).takeIf { !it.isNullOrBlank() && it != "null" },
                        durationText = sObj.optString("durationText", null).takeIf { !it.isNullOrBlank() && it != "null" },
                        artistId = sObj.optString("artistId", null).takeIf { !it.isNullOrBlank() && it != "null" },
                        albumId = sObj.optString("albumId", null).takeIf { !it.isNullOrBlank() && it != "null" },
                        albumName = sObj.optString("albumName", null).takeIf { !it.isNullOrBlank() && it != "null" },
                        isVideo = sObj.optBoolean("isVideo", false),
                    )
                    songs.add(song.withOwnArtistNames())
                }
                val createdAt = obj.optLong("createdAt", System.currentTimeMillis()).takeIf { it > 0L }
                    ?: System.currentTimeMillis()
                val updatedAt = obj.optLong("updatedAt", createdAt).takeIf { it > 0L } ?: createdAt
                list.add(
                    LocalPlaylist(
                        id = id,
                        title = title,
                        songs = songs,
                        description = obj.optString("description", "").takeIf { it.isNotBlank() && it != "null" },
                        coverImage = obj.optString("coverImage", "").takeIf { it.isNotBlank() && it != "null" },
                        createdAt = createdAt,
                        updatedAt = updatedAt,
                        shareId = obj.optString("shareId", "").takeIf { it.isNotBlank() && it != "null" },
                        isPublic = obj.optBoolean("isPublic", false),
                    ),
                )
            }
            _playlists.value = list
        }
    }

    fun savePlaylist(
        title: String,
        songs: List<Song>,
        description: String? = null,
        coverImage: String? = null,
    ): LocalPlaylist {
        val now = System.currentTimeMillis()
        val id = "pl_${now.toString(36)}_${(now % 9999).toString(36)}"
        val playlist = LocalPlaylist(
            id = id,
            title = title,
            songs = songs,
            description = description?.trim()?.takeIf { it.isNotEmpty() },
            coverImage = coverImage?.trim()?.takeIf { it.isNotEmpty() },
            createdAt = now,
            updatedAt = now,
        )
        val updated = listOf(playlist) + _playlists.value.filterNot { it.id == id }
        _playlists.value = updated
        persist(updated)
        return playlist
    }

    fun deletePlaylist(id: String) {
        val cleanId = id.removePrefix("local:playlist:").removePrefix("VL")
        val target = _playlists.value.firstOrNull {
            it.id == id || it.browseId == id || it.id == cleanId
        }
        val removedId = target?.id ?: cleanId
        val updated = _playlists.value.filterNot { it.id == id || it.browseId == id || it.id == cleanId }
        val nextDeleted = deletedIds.toMutableMap().apply { put(removedId, System.currentTimeMillis()) }
        deletedIds = nextDeleted
        _playlists.value = updated
        persist(updated)
        persistDeleted(nextDeleted)
    }

    fun renamePlaylist(id: String, newTitle: String) {
        val cleanId = id.removePrefix("local:playlist:").removePrefix("VL")
        val now = System.currentTimeMillis()
        val updated = _playlists.value.map {
            if (it.id == cleanId || it.id == id || it.browseId == id) {
                it.copy(title = newTitle, updatedAt = now)
            } else it
        }
        _playlists.value = updated
        persist(updated)
    }

    fun updateShareMeta(id: String, shareId: String?, isPublic: Boolean) {
        val cleanId = id.removePrefix("local:playlist:").removePrefix("VL")
        val now = System.currentTimeMillis()
        val updated = _playlists.value.map {
            if (it.id == cleanId || it.id == id || it.browseId == id) {
                it.copy(shareId = shareId, isPublic = isPublic, updatedAt = now)
            } else it
        }
        _playlists.value = updated
        persist(updated)
    }

    /**
     * Takes one row of [song] out of the playlist at [browseId].
     */
    fun removeSong(browseId: String, song: Song) {
        val cleanId = browseId.removePrefix("local:playlist:").removePrefix("VL")
        val now = System.currentTimeMillis()
        val updated = _playlists.value.map { playlist ->
            if (playlist.browseId != browseId && playlist.id != cleanId && playlist.id != browseId) return@map playlist
            val index = playlist.songs.indexOfFirst { it.videoId == song.videoId }
            if (index < 0) playlist else playlist.copy(
                songs = playlist.songs.filterIndexed { i, _ -> i != index },
                updatedAt = now,
            )
        }
        _playlists.value = updated
        persist(updated)
    }

    /** Appends [songs] to the matching local playlist, skipping duplicates by [Song.videoId]. */
    fun addSongs(playlistId: String, songs: List<Song>): Pair<Int, Int> {
        val cleanId = playlistId.removePrefix("local:playlist:").removePrefix("VL")
        val now = System.currentTimeMillis()
        var added = 0
        var alreadyThere = 0
        val updated = _playlists.value.map { playlist ->
            if (playlist.id != cleanId && playlist.id != playlistId && playlist.browseId != playlistId) {
                return@map playlist
            }
            val known = playlist.songs.mapTo(HashSet()) { it.videoId }
            val fresh = mutableListOf<Song>()
            for (song in songs) {
                if (song.videoId.isBlank()) continue
                if (known.add(song.videoId)) {
                    fresh += song.copy(setVideoId = null, feedbackToken = null)
                    added++
                } else {
                    alreadyThere++
                }
            }
            if (fresh.isEmpty()) playlist else playlist.copy(songs = playlist.songs + fresh, updatedAt = now)
        }
        if (added > 0) {
            _playlists.value = updated
            persist(updated)
        }
        return added to alreadyThere
    }

    fun reorderSongs(playlistId: String, reordered: List<Song>): Boolean {
        val cleanId = playlistId.removePrefix("local:playlist:").removePrefix("VL")
        val now = System.currentTimeMillis()
        var matched = false
        val updated = _playlists.value.map { playlist ->
            if (playlist.id != cleanId && playlist.id != playlistId && playlist.browseId != playlistId) {
                return@map playlist
            }
            matched = true
            playlist.copy(songs = reordered, updatedAt = now)
        }
        if (matched) {
            _playlists.value = updated
            persist(updated)
        }
        return matched
    }

    fun getPlaylist(id: String): LocalPlaylist? {
        val cleanId = id.removePrefix("local:playlist:").removePrefix("VL")
        return _playlists.value.firstOrNull { it.id == cleanId || it.id == id || it.browseId == id }
    }

    /**
     * Merges cloud-synced playlists & deletion tombstones into the local store,
     * picking the newest `updatedAt` per playlist id while preserving covers & descriptions.
     */
    fun mergeFromCloud(
        remotePlaylists: List<LocalPlaylist>,
        remoteDeletedIds: Map<String, Long> = emptyMap(),
    ) {
        val mergedDeleted = LinkedHashMap(deletedIds)
        for ((id, ts) in remoteDeletedIds) {
            val prev = mergedDeleted[id] ?: 0L
            if (ts > prev) mergedDeleted[id] = ts
        }
        deletedIds = mergedDeleted

        val byId = LinkedHashMap<String, LocalPlaylist>()
        fun consider(pl: LocalPlaylist) {
            if (pl.id.isBlank() || pl.title.isBlank()) return
            val plTs = maxOf(pl.updatedAt, pl.createdAt, 1L)
            val delTs = mergedDeleted[pl.id] ?: 0L
            if (delTs >= plTs) return
            val prev = byId[pl.id]
            if (prev == null) {
                byId[pl.id] = pl
                return
            }
            val prevTs = maxOf(prev.updatedAt, prev.createdAt, 1L)
            if (plTs > prevTs) {
                byId[pl.id] = pl.copy(
                    description = pl.description ?: prev.description,
                    coverImage = pl.coverImage ?: prev.coverImage,
                    shareId = pl.shareId ?: prev.shareId,
                    isPublic = pl.isPublic || prev.isPublic,
                )
            } else if (plTs == prevTs) {
                byId[pl.id] = prev.copy(
                    description = prev.description ?: pl.description,
                    coverImage = prev.coverImage ?: pl.coverImage,
                    shareId = prev.shareId ?: pl.shareId,
                    isPublic = prev.isPublic || pl.isPublic,
                )
            }
        }
        for (pl in _playlists.value) consider(pl)
        for (pl in remotePlaylists) consider(pl)

        val merged = byId.values.sortedByDescending { maxOf(it.updatedAt, it.createdAt) }
        _playlists.value = merged
        persist(merged)
        persistDeleted(mergedDeleted)
    }

    private fun persistDeleted(map: Map<String, Long>) {
        if (!this::prefs.isInitialized) return
        runCatching {
            val obj = JSONObject()
            for ((k, v) in map) obj.put(k, v)
            prefs.edit().putString(KEY_DELETED_IDS, obj.toString()).apply()
        }
    }

    private fun persist(list: List<LocalPlaylist>) {
        if (!this::prefs.isInitialized) return
        runCatching {
            val jsonArray = JSONArray()
            for (playlist in list) {
                val pObj = JSONObject()
                pObj.put("id", playlist.id)
                pObj.put("title", playlist.title)
                pObj.put("description", playlist.description ?: JSONObject.NULL)
                pObj.put("coverImage", playlist.coverImage ?: JSONObject.NULL)
                pObj.put("createdAt", playlist.createdAt)
                pObj.put("updatedAt", playlist.updatedAt)
                pObj.put("shareId", playlist.shareId ?: JSONObject.NULL)
                pObj.put("isPublic", playlist.isPublic)
                val songsArray = JSONArray()
                for (song in playlist.songs) {
                    val sObj = JSONObject()
                    sObj.put("videoId", song.videoId)
                    sObj.put("title", song.title)
                    sObj.put("artist", song.artist)
                    sObj.put("thumbnailUrl", song.thumbnailUrl)
                    sObj.put("durationText", song.durationText)
                    sObj.put("artistId", song.artistId)
                    sObj.put("albumId", song.albumId)
                    sObj.put("albumName", song.albumName)
                    sObj.put("isVideo", song.isVideo)
                    songsArray.put(sObj)
                }
                pObj.put("songs", songsArray)
                jsonArray.put(pObj)
            }
            prefs.edit().putString(KEY_PLAYLISTS, jsonArray.toString()).apply()
        }
    }
}
