package com.wavly.music.data.spotify

import com.wavly.music.data.Http
import com.wavly.music.data.YtMusicRepository
import com.wavly.music.data.model.SearchFilter
import com.wavly.music.data.model.SearchResult
import com.wavly.music.data.model.Song
import com.wavly.music.data.sources.TrackMatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Request
import java.util.concurrent.atomic.AtomicInteger

/** Single track metadata extracted from a Spotify playlist. */
data class SpotifyImportTrack(
    val title: String,
    val artist: String,
)

/** The result of fetching and resolving a Spotify playlist's tracks. */
data class SpotifyImportResult(
    val title: String,
    val description: String,
    val thumbnailUrl: String?,
    val totalTracks: Int,
    val resolvedVideoIds: List<String>,
    val unmatchedTracks: List<SpotifyImportTrack>,
)

/** Supported external playlist/album sources for universal import. */
enum class ExternalPlaylistKind(val label: String) {
    SPOTIFY_PLAYLIST("Spotify"),
    SPOTIFY_ALBUM("Spotify"),
    APPLE_MUSIC("Apple Music"),
    DEEZER_PLAYLIST("Deezer"),
    DEEZER_ALBUM("Deezer"),
    SOUNDCLOUD("SoundCloud"),
    YOUTUBE_MUSIC("YouTube Music"),
}

data class ExternalPlaylistSource(
    val kind: ExternalPlaylistKind,
    val id: String,
    val url: String,
)

data class ExternalPlaylistFetch(
    val title: String,
    val tracks: List<SpotifyImportTrack> = emptyList(),
    val directSongs: List<Song> = emptyList(),
)

object SpotifyImporter {

    private const val USER_AGENT =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"

    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    /** A Spotify playlist id is 22 base-62 characters. */
    private val PLAYLIST_ID = Regex("""[A-Za-z0-9]{22}""")

    private fun isSpotifyHost(host: String) =
        host == "spotify.com" || host.endsWith(".spotify.com")

    /** Parses a raw user string or link into a Spotify playlist ID if valid. */
    fun extractPlaylistId(input: String): String? {
        val trimmed = input.trim()
        if (trimmed.isEmpty()) return null

        if (trimmed.startsWith("spotify:playlist:")) {
            val id = trimmed.removePrefix("spotify:playlist:").substringBefore("?").substringBefore("/")
            return id.takeIf { PLAYLIST_ID.matches(it) }
        }

        val uri = runCatching { java.net.URI(trimmed) }.getOrNull() ?: return null
        if (uri.scheme?.lowercase() !in setOf("http", "https")) return null
        if (!isSpotifyHost(uri.host?.lowercase().orEmpty())) return null
        val segments = uri.path.orEmpty().split('/').filter { it.isNotEmpty() }
        val playlistIdx = segments.indexOf("playlist")
        if (playlistIdx == -1 || playlistIdx + 1 >= segments.size) return null
        return segments[playlistIdx + 1].takeIf { PLAYLIST_ID.matches(it) }
    }

    /**
     * Fetches public Spotify playlist details from Spotify's embed endpoint.
     */
    suspend fun fetchPlaylistTracks(playlistId: String): Pair<String, List<SpotifyImportTrack>> =
        withContext(Dispatchers.IO) {
            val url = "https://open.spotify.com/embed/playlist/$playlistId"
            val request = Request.Builder()
                .url(url)
                .header("User-Agent", USER_AGENT)
                .build()

            val html = Http.client.newCall(request).execute().use { response ->
                val body = response.body?.string().orEmpty()
                if (!response.isSuccessful || body.isBlank()) {
                    error("Failed to load Spotify playlist (HTTP ${response.code})")
                }
                body
            }

            // Extract <script id="__NEXT_DATA__" type="application/json">...</script>
            val scriptRegex = Regex("""<script id="__NEXT_DATA__" type="application/json">(.*?)</script>""", RegexOption.DOT_MATCHES_ALL)
            val match = scriptRegex.find(html)
                ?: error("Could not parse Spotify playlist metadata. Make sure the playlist is public.")

            val jsonString = match.groupValues[1]
            val root = json.parseToJsonElement(jsonString).jsonObject

            val props = root["props"]?.jsonObject
                ?.get("pageProps")?.jsonObject
            val stateData = props?.get("state")?.jsonObject
                ?.get("data")?.jsonObject
                ?.get("entity")?.jsonObject
                ?: props?.get("entity")?.jsonObject
                ?: error("Spotify playlist entity missing or private")

            val playlistTitle = stateData["name"]?.jsonPrimitive?.content
                ?: stateData["title"]?.jsonPrimitive?.content
                ?: "Imported Spotify Playlist"

            val trackListJson = stateData["trackList"]?.jsonArray
                ?: stateData["tracks"]?.jsonArray
                ?: JsonArray(emptyList())

            val tracks = mutableListOf<SpotifyImportTrack>()
            for (element in trackListJson) {
                val obj = element.jsonObject
                val title = obj["title"]?.jsonPrimitive?.content
                    ?: obj["name"]?.jsonPrimitive?.content
                    ?: continue
                val subtitle = obj["subtitle"]?.jsonPrimitive?.content
                    ?: obj["artists"]?.jsonArray?.joinToString(", ") {
                        it.jsonObject["name"]?.jsonPrimitive?.content.orEmpty()
                    }
                    ?: ""
                if (title.isNotBlank()) {
                    tracks.add(SpotifyImportTrack(title = title.trim(), artist = subtitle.trim()))
                }
            }

            if (tracks.isEmpty()) {
                error("No tracks found in public Spotify playlist.")
            }

            // The embed page stops at its first 100 tracks. The web player's
            // own query, with the anonymous token the embed hands out, pages
            // through the rest; if it refuses, the 100 already read stand.
            if (tracks.size >= EMBED_TRACK_LIMIT) {
                val token = props?.get("state")?.jsonObject
                    ?.get("settings")?.jsonObject
                    ?.get("session")?.jsonObject
                    ?.get("accessToken")?.jsonPrimitive?.content
                if (token != null) {
                    runCatching { fetchRemainingTracks(playlistId, token, tracks.size) }
                        .getOrNull()
                        ?.let { tracks.addAll(it) }
                }
            }

            Pair(playlistTitle, tracks)
        }

    /**
     * The YouTube Music song that is [track], or null if there is none: the
     * best candidate by title, artist, length and album, and failing that the
     * search's first hit.
     */
    suspend fun matchTrack(track: SpotifyTrack): Song? {
        val query = listOf(track.title, track.artist).filter { it.isNotBlank() }.joinToString(" ")
        val candidates = YtMusicRepository.search(query, SearchFilter.SONGS).getOrNull()
            ?.filterIsInstance<SearchResult.Track>()
            ?.map { it.song }
            .orEmpty()
        return TrackMatcher.best(
            candidates,
            TrackMatcher.Target(
                title = track.title,
                artist = track.artist,
                durationSec = track.durationMs.takeIf { it > 0 }?.div(1000),
                album = track.album,
            ),
        ) ?: candidates.firstOrNull()
    }

    /** Tracks the embed page lists before it cuts off. */
    private const val EMBED_TRACK_LIMIT = 100
    private const val PAGE_SIZE = 100
    private const val PATHFINDER_URL = "https://api-partner.spotify.com/pathfinder/v1/query"
    private const val FETCH_PLAYLIST_HASH = "19ff1327c29e99c208c86d7a9d8f1929cfdf3d3202a0ff4253c821f1901aa94d"

    /** Tracks from [start] to the end of the playlist, a page at a time. */
    private fun fetchRemainingTracks(
        playlistId: String,
        token: String,
        start: Int,
    ): List<SpotifyImportTrack> {
        val out = mutableListOf<SpotifyImportTrack>()
        var offset = start
        while (true) {
            val variables = """{"uri":"spotify:playlist:$playlistId","offset":$offset,"limit":$PAGE_SIZE,"enableWatchFeedEntrypoint":false}"""
            val extensions = """{"persistedQuery":{"version":1,"sha256Hash":"$FETCH_PLAYLIST_HASH"}}"""
            val url = PATHFINDER_URL.toHttpUrl().newBuilder()
                .addQueryParameter("operationName", "fetchPlaylist")
                .addQueryParameter("variables", variables)
                .addQueryParameter("extensions", extensions)
                .build()
            val request = Request.Builder()
                .url(url)
                .header("User-Agent", USER_AGENT)
                .header("Authorization", "Bearer $token")
                .header("App-platform", "WebPlayer")
                .header("Accept", "application/json")
                .build()
            val body = Http.client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) error("HTTP ${response.code}")
                response.body?.string().orEmpty()
            }
            val content = json.parseToJsonElement(body).jsonObject["data"]?.jsonObject
                ?.get("playlistV2")?.jsonObject?.get("content")?.jsonObject
                ?: break
            val items = content["items"]?.jsonArray ?: break
            for (item in items) {
                val data = item.jsonObject["itemV2"]?.jsonObject?.get("data")?.jsonObject ?: continue
                val title = data["name"]?.jsonPrimitive?.content?.trim().orEmpty()
                if (title.isEmpty()) continue
                val artist = data["artists"]?.jsonObject?.get("items")?.jsonArray
                    ?.mapNotNull { it.jsonObject["profile"]?.jsonObject?.get("name")?.jsonPrimitive?.content }
                    ?.joinToString(", ")
                    .orEmpty()
                out.add(SpotifyImportTrack(title = title, artist = artist))
            }
            val total = content["totalCount"]?.jsonPrimitive?.content?.toIntOrNull() ?: break
            offset += items.size
            if (items.isEmpty() || offset >= total) break
        }
        return out
    }

    /**
     * Resolves a list of Spotify tracks to full Song objects using Innertube search.
     * Optionally filters or prioritizes matches by specified [language].
     * Reports real-time progress via [onProgress].
     */
    suspend fun resolveToSongs(
        tracks: List<SpotifyImportTrack>,
        language: String? = null,
        onProgress: (completed: Int, total: Int) -> Unit,
    ): Pair<List<Song>, List<SpotifyImportTrack>> = coroutineScope {
        val total = tracks.size
        val completedCount = AtomicInteger(0)
        val semaphore = Semaphore(4) // Bounded concurrency for search queries

        val cleanLang = language?.trim()?.takeIf {
            !it.equals("No Preference", ignoreCase = true) &&
            !it.equals("Multilingual", ignoreCase = true) &&
            it.isNotBlank()
        }

        val knownLanguages = listOf(
            "Tamil", "Telugu", "Kannada", "Malayalam", "Hindi",
            "English", "Punjabi", "Marathi", "Bengali", "Bhojpuri", "Gujarati"
        )

        val deferredResults = tracks.map { track ->
            async(Dispatchers.IO) {
                semaphore.withPermit {
                    val query = if (cleanLang != null) {
                        "${track.title} ${track.artist} $cleanLang".trim()
                    } else {
                        "${track.title} ${track.artist}".trim()
                    }

                    val searchResult = YtMusicRepository.search(query, SearchFilter.SONGS).getOrNull()
                    val candidates = searchResult?.filterIsInstance<SearchResult.Track>()?.map { it.song }.orEmpty()

                    val target = TrackMatcher.Target(
                        title = track.title,
                        artist = track.artist,
                    )
                    val bestMatch = TrackMatcher.best(candidates, target) ?: candidates.firstOrNull()

                    val matchedSong = if (cleanLang != null && candidates.isNotEmpty()) {
                        val conflictingLangs = knownLanguages.filter { !it.equals(cleanLang, ignoreCase = true) }
                        val nonConflictingCandidates = candidates.filter { candidate ->
                            val meta = "${candidate.title} ${candidate.artist} ${candidate.albumName.orEmpty()}".lowercase()
                            !conflictingLangs.any {
                                meta.contains("(${it.lowercase()})") ||
                                meta.contains("${it.lowercase()} version") ||
                                meta.contains("${it.lowercase()} song")
                            }
                        }
                        TrackMatcher.best(nonConflictingCandidates, target)
                            ?: nonConflictingCandidates.firstOrNull()
                            ?: bestMatch
                    } else {
                        bestMatch
                    }

                    val done = completedCount.incrementAndGet()
                    onProgress(done, total)

                    if (matchedSong != null) {
                        Pair(matchedSong, null)
                    } else {
                        Pair(null, track)
                    }
                }
            }
        }

        val results = deferredResults.awaitAll()
        val songs = results.mapNotNull { it.first }
        val unmatched = results.mapNotNull { it.second }

        Pair(songs, unmatched)
    }

    /** Detects a public playlist/album URL from Spotify, Apple Music, Deezer, YouTube Music, or SoundCloud. */
    fun detectExternalSource(input: String): ExternalPlaylistSource? {
        val trimmed = input.trim()
        if (trimmed.isEmpty()) return null

        extractPlaylistId(trimmed)?.let { id ->
            return ExternalPlaylistSource(
                kind = ExternalPlaylistKind.SPOTIFY_PLAYLIST,
                id = id,
                url = "https://open.spotify.com/playlist/$id",
            )
        }
        if (trimmed.startsWith("spotify:album:")) {
            val id = trimmed.removePrefix("spotify:album:").substringBefore("?").substringBefore("/")
            if (PLAYLIST_ID.matches(id)) {
                return ExternalPlaylistSource(
                    kind = ExternalPlaylistKind.SPOTIFY_ALBUM,
                    id = id,
                    url = "https://open.spotify.com/album/$id",
                )
            }
        }

        val uri = runCatching { java.net.URI(trimmed) }.getOrNull() ?: return null
        if (uri.scheme?.lowercase() !in setOf("http", "https")) return null
        val host = uri.host?.lowercase().orEmpty()
        val segments = uri.path.orEmpty().split('/').filter { it.isNotEmpty() }

        if (isSpotifyHost(host)) {
            val albIdx = segments.indexOf("album")
            if (albIdx != -1 && albIdx + 1 < segments.size && PLAYLIST_ID.matches(segments[albIdx + 1])) {
                return ExternalPlaylistSource(ExternalPlaylistKind.SPOTIFY_ALBUM, segments[albIdx + 1], trimmed)
            }
            return null
        }

        if (host == "music.youtube.com" || host == "www.youtube.com" || host == "youtube.com" || host == "m.youtube.com") {
            val query = uri.rawQuery.orEmpty()
            val listId = query.split('&')
                .firstOrNull { it.startsWith("list=") }
                ?.substringAfter("list=")
                ?.substringBefore('#')
                ?.trim()
                ?.takeIf { it.length >= 8 }
            if (listId != null) {
                return ExternalPlaylistSource(ExternalPlaylistKind.YOUTUBE_MUSIC, listId, trimmed)
            }
            return null
        }

        if (host == "music.apple.com") {
            if ("playlist" in segments || "album" in segments) {
                return ExternalPlaylistSource(ExternalPlaylistKind.APPLE_MUSIC, segments.lastOrNull().orEmpty(), trimmed)
            }
            return null
        }

        if (host == "deezer.com" || host.endsWith(".deezer.com")) {
            val plIdx = segments.indexOf("playlist")
            if (plIdx != -1 && plIdx + 1 < segments.size && segments[plIdx + 1].all(Char::isDigit)) {
                return ExternalPlaylistSource(ExternalPlaylistKind.DEEZER_PLAYLIST, segments[plIdx + 1], trimmed)
            }
            val albIdx = segments.indexOf("album")
            if (albIdx != -1 && albIdx + 1 < segments.size && segments[albIdx + 1].all(Char::isDigit)) {
                return ExternalPlaylistSource(ExternalPlaylistKind.DEEZER_ALBUM, segments[albIdx + 1], trimmed)
            }
            return null
        }

        if (host == "soundcloud.com" || host == "www.soundcloud.com" || host == "m.soundcloud.com") {
            if ("sets" in segments && segments.size >= 3) {
                return ExternalPlaylistSource(ExternalPlaylistKind.SOUNDCLOUD, segments.joinToString("/"), trimmed)
            }
            return null
        }

        return null
    }

    /** Fetches tracks from any supported platform URL (Spotify, Apple Music, Deezer, SoundCloud, or YouTube Music). */
    suspend fun fetchAnyPlaylist(input: String): ExternalPlaylistFetch {
        val source = detectExternalSource(input)
            ?: error("Unsupported link. Paste a Spotify, Apple Music, Deezer, YouTube Music, or SoundCloud playlist URL.")
        return when (source.kind) {
            ExternalPlaylistKind.SPOTIFY_PLAYLIST -> {
                val (title, tracks) = fetchPlaylistTracks(source.id)
                ExternalPlaylistFetch(title = title, tracks = tracks)
            }
            ExternalPlaylistKind.SPOTIFY_ALBUM -> fetchSpotifyEmbed(source.id, "album")
            ExternalPlaylistKind.DEEZER_PLAYLIST -> fetchDeezer(source.id, "playlist")
            ExternalPlaylistKind.DEEZER_ALBUM -> fetchDeezer(source.id, "album")
            ExternalPlaylistKind.APPLE_MUSIC -> fetchAppleMusic(source.url)
            ExternalPlaylistKind.SOUNDCLOUD -> fetchSoundCloud(source.url)
            ExternalPlaylistKind.YOUTUBE_MUSIC -> {
                val browseId = if (source.id.startsWith("VL")) source.id else "VL${source.id}"
                val page = YtMusicRepository.browseSongs(browseId).getOrThrow()
                val title = page.header?.title?.takeIf { it.isNotBlank() } ?: "Imported YouTube Playlist"
                ExternalPlaylistFetch(title = title, directSongs = page.songs)
            }
        }
    }

    private suspend fun fetchSpotifyEmbed(id: String, kind: String): ExternalPlaylistFetch = withContext(Dispatchers.IO) {
        val request = Request.Builder()
            .url("https://open.spotify.com/embed/$kind/$id")
            .header("User-Agent", USER_AGENT)
            .build()
        val html = Http.client.newCall(request).execute().use { response ->
            val body = response.body?.string().orEmpty()
            if (!response.isSuccessful || body.isBlank()) error("Spotify returned HTTP ${response.code}")
            body
        }
        val match = Regex("""<script id="__NEXT_DATA__" type="application/json">(.*?)</script>""", RegexOption.DOT_MATCHES_ALL)
            .find(html) ?: error("Could not parse Spotify metadata")
        val root = json.parseToJsonElement(match.groupValues[1]).jsonObject
        val props = root["props"]?.jsonObject?.get("pageProps")?.jsonObject
        val entity = props?.get("state")?.jsonObject?.get("data")?.jsonObject?.get("entity")?.jsonObject
            ?: props?.get("entity")?.jsonObject
            ?: error("Spotify $kind is private or unavailable")
        val title = entity["name"]?.jsonPrimitive?.contentOrNull
            ?: entity["title"]?.jsonPrimitive?.contentOrNull
            ?: "Imported Spotify Album"
        val tracks = (entity["trackList"]?.jsonArray ?: entity["tracks"]?.jsonArray ?: JsonArray(emptyList()))
            .mapNotNull { el ->
                val obj = el as? JsonObject ?: return@mapNotNull null
                val name = obj["title"]?.jsonPrimitive?.contentOrNull ?: obj["name"]?.jsonPrimitive?.contentOrNull ?: return@mapNotNull null
                val artist = obj["subtitle"]?.jsonPrimitive?.contentOrNull.orEmpty()
                SpotifyImportTrack(title = name.trim(), artist = artist.trim())
            }
        if (tracks.isEmpty()) error("No tracks found in Spotify $kind")
        ExternalPlaylistFetch(title = title, tracks = tracks)
    }

    private suspend fun fetchDeezer(id: String, kind: String): ExternalPlaylistFetch = withContext(Dispatchers.IO) {
        val request = Request.Builder()
            .url("https://api.deezer.com/$kind/$id")
            .header("User-Agent", USER_AGENT)
            .build()
        val body = Http.client.newCall(request).execute().use { response ->
            val text = response.body?.string().orEmpty()
            if (!response.isSuccessful || text.isBlank()) error("Deezer returned HTTP ${response.code}")
            text
        }
        val root = json.parseToJsonElement(body).jsonObject
        root["error"]?.jsonObject?.get("message")?.jsonPrimitive?.contentOrNull?.let { error("Deezer: $it") }
        val title = root["title"]?.jsonPrimitive?.contentOrNull?.trim().orEmpty().ifBlank { "Imported Deezer Playlist" }
        val tracks = root["tracks"]?.jsonObject?.get("data")?.jsonArray.orEmpty().mapNotNull { el ->
            val obj = el as? JsonObject ?: return@mapNotNull null
            val name = obj["title"]?.jsonPrimitive?.contentOrNull?.trim() ?: return@mapNotNull null
            val artist = obj["artist"]?.jsonObject?.get("name")?.jsonPrimitive?.contentOrNull?.trim().orEmpty()
            SpotifyImportTrack(title = name, artist = artist)
        }
        if (tracks.isEmpty()) error("No tracks found in Deezer $kind")
        ExternalPlaylistFetch(title = title, tracks = tracks)
    }

    private suspend fun fetchAppleMusic(url: String): ExternalPlaylistFetch = withContext(Dispatchers.IO) {
        val request = Request.Builder().url(url).header("User-Agent", USER_AGENT).build()
        val html = Http.client.newCall(request).execute().use { response ->
            val text = response.body?.string().orEmpty()
            if (!response.isSuccessful || text.isBlank()) error("Apple Music returned HTTP ${response.code}")
            text
        }
        val pageTitle = Regex("""<title>([^<]+)</title>""", RegexOption.IGNORE_CASE).find(html)?.groupValues?.get(1)
            ?.replace("\u200e", "")
            ?.replace("\u200f", "")
            ?.replace(Regex("""\s*[-–—]\s*(Playlist|Album)\s*[-–—]\s*Apple Music\s*$""", RegexOption.IGNORE_CASE), "")
            ?.replace(Regex("""\s*on Apple Music\s*$""", RegexOption.IGNORE_CASE), "")
            ?.trim()
            ?.takeIf { it.isNotBlank() }
            ?: "Imported Apple Music Playlist"

        val serMatch = Regex(
            """<script type="application/json" id="serialized-server-data">(.*?)</script>""",
            RegexOption.DOT_MATCHES_ALL,
        ).find(html) ?: error("Could not read Apple Music playlist metadata")

        val tracks = mutableListOf<SpotifyImportTrack>()
        val seen = HashSet<String>()
        fun walk(el: JsonElement) {
            when (el) {
                is JsonArray -> el.forEach(::walk)
                is JsonObject -> {
                    val t = (el["title"] as? JsonPrimitive)?.contentOrNull?.trim()
                    val a = (el["artistName"] as? JsonPrimitive)?.contentOrNull?.trim()
                    val isTrack = el.containsKey("duration") || el.containsKey("trackNumber") ||
                        ((el["contentDescriptor"] as? JsonObject)?.get("kind") as? JsonPrimitive)?.contentOrNull == "song"
                    if (!t.isNullOrEmpty() && !a.isNullOrEmpty() && isTrack) {
                        val key = "${t.lowercase()}|${a.lowercase()}"
                        if (seen.add(key)) tracks += SpotifyImportTrack(title = t, artist = a)
                    }
                    el.values.forEach(::walk)
                }
                else -> Unit
            }
        }
        walk(json.parseToJsonElement(serMatch.groupValues[1]))
        if (tracks.isEmpty()) error("No tracks found in Apple Music playlist")
        ExternalPlaylistFetch(title = pageTitle, tracks = tracks)
    }

    private suspend fun fetchSoundCloud(url: String): ExternalPlaylistFetch = withContext(Dispatchers.IO) {
        val request = Request.Builder().url(url).header("User-Agent", USER_AGENT).build()
        val html = Http.client.newCall(request).execute().use { response ->
            val text = response.body?.string().orEmpty()
            if (!response.isSuccessful || text.isBlank()) error("SoundCloud returned HTTP ${response.code}")
            text
        }
        val hydMatch = Regex("""window\.__sc_hydration\s*=\s*(\[.*?]);\s*</script>""", RegexOption.DOT_MATCHES_ALL)
            .find(html) ?: error("Could not read SoundCloud playlist metadata")
        val arr = json.parseToJsonElement(hydMatch.groupValues[1]).jsonArray
        val pl = arr.mapNotNull { it as? JsonObject }
            .firstOrNull {
                val h = (it["hydratable"] as? JsonPrimitive)?.contentOrNull
                h == "playlist" || h == "systemPlaylist"
            }
            ?.get("data") as? JsonObject
            ?: error("SoundCloud playlist is private or unavailable")
        val title = (pl["title"] as? JsonPrimitive)?.contentOrNull?.trim().orEmpty().ifBlank { "Imported SoundCloud Playlist" }
        val tracks = (pl["tracks"] as? JsonArray).orEmpty().mapNotNull { el ->
            val obj = el as? JsonObject ?: return@mapNotNull null
            val name = (obj["title"] as? JsonPrimitive)?.contentOrNull?.trim() ?: return@mapNotNull null
            val artist = ((obj["user"] as? JsonObject)?.get("username") as? JsonPrimitive)?.contentOrNull?.trim().orEmpty()
            SpotifyImportTrack(title = name, artist = artist)
        }
        if (tracks.isEmpty()) error("No public tracks found in SoundCloud playlist")
        ExternalPlaylistFetch(title = title, tracks = tracks)
    }
}
