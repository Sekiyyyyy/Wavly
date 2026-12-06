package com.wavly.music.data.spotify

import android.content.Context
import android.content.SharedPreferences
import com.wavly.music.data.model.Song
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONArray
import org.json.JSONObject

data class LocalPlaylist(
    val id: String,
    val title: String,
    val songs: List<Song>,
) {
    val browseId: String get() = "local:playlist:$id"
}

object LocalPlaylistStore {
    private const val PREF_NAME = "wavly_local_playlists"
    private const val KEY_PLAYLISTS = "playlists_json"

    private lateinit var prefs: SharedPreferences

    private val _playlists = MutableStateFlow<List<LocalPlaylist>>(emptyList())
    val playlists = _playlists.asStateFlow()

    fun init(context: Context) {
        prefs = context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
        load()
    }

    private fun load() {
        if (!this::prefs.isInitialized) return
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
                    songs.add(song)
                }
                list.add(LocalPlaylist(id, title, songs))
            }
            _playlists.value = list
        }
    }

    fun savePlaylist(title: String, songs: List<Song>): LocalPlaylist {
        val id = "sp_local_" + System.currentTimeMillis()
        val playlist = LocalPlaylist(id = id, title = title, songs = songs)
        val updated = listOf(playlist) + _playlists.value.filterNot { it.id == id }
        _playlists.value = updated
        persist(updated)
        return playlist
    }

    fun deletePlaylist(id: String) {
        val updated = _playlists.value.filterNot { it.id == id || it.browseId == id || it.id == id.removePrefix("local:playlist:") }
        _playlists.value = updated
        persist(updated)
    }

    fun renamePlaylist(id: String, newTitle: String) {
        val cleanId = id.removePrefix("local:playlist:").removePrefix("VL")
        val updated = _playlists.value.map {
            if (it.id == cleanId || it.id == id || it.browseId == id) {
                it.copy(title = newTitle)
            } else it
        }
        _playlists.value = updated
        persist(updated)
    }

    /**
     * Takes one row of [song] out of the playlist at [browseId]. The first
     * copy, when the playlist holds it twice: rows here carry no per-row id
     * to say which copy was picked, and they play the same either way.
     */
    fun removeSong(browseId: String, song: Song) {
        val cleanId = browseId.removePrefix("local:playlist:").removePrefix("VL")
        val updated = _playlists.value.map { playlist ->
            if (playlist.browseId != browseId && playlist.id != cleanId && playlist.id != browseId) return@map playlist
            val index = playlist.songs.indexOfFirst { it.videoId == song.videoId }
            if (index < 0) playlist else playlist.copy(songs = playlist.songs.filterIndexed { i, _ -> i != index })
        }
        _playlists.value = updated
        persist(updated)
    }

    /** Appends [songs] to the matching local playlist, skipping duplicates by [Song.videoId]. */
    fun addSongs(playlistId: String, songs: List<Song>): Pair<Int, Int> {
        val cleanId = playlistId.removePrefix("local:playlist:").removePrefix("VL")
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
            if (fresh.isEmpty()) playlist else playlist.copy(songs = playlist.songs + fresh)
        }
        if (added > 0) {
            _playlists.value = updated
            persist(updated)
        }
        return added to alreadyThere
    }

    fun reorderSongs(playlistId: String, reordered: List<Song>): Boolean {
        val cleanId = playlistId.removePrefix("local:playlist:").removePrefix("VL")
        var matched = false
        val updated = _playlists.value.map { playlist ->
            if (playlist.id != cleanId && playlist.id != playlistId && playlist.browseId != playlistId) {
                return@map playlist
            }
            matched = true
            playlist.copy(songs = reordered)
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

    /** Merges cloud-synced playlists into the local store, deduplicating by playlist id. */
    fun mergeFromCloud(remotePlaylists: List<LocalPlaylist>) {
        if (remotePlaylists.isEmpty()) return
        val byId = LinkedHashMap<String, LocalPlaylist>()
        for (pl in remotePlaylists) {
            if (pl.id.isNotBlank() && pl.title.isNotBlank()) byId[pl.id] = pl
        }
        for (pl in _playlists.value) {
            if (pl.id.isNotBlank() && pl.title.isNotBlank() && pl.id !in byId) {
                byId[pl.id] = pl
            }
        }
        val merged = byId.values.toList()
        _playlists.value = merged
        persist(merged)
    }

    private fun persist(list: List<LocalPlaylist>) {
        if (!this::prefs.isInitialized) return
        runCatching {
            val jsonArray = JSONArray()
            for (playlist in list) {
                val pObj = JSONObject()
                pObj.put("id", playlist.id)
                pObj.put("title", playlist.title)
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
