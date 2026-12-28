package com.wavly.music

import com.wavly.music.data.innertube.InnertubeParser
import com.wavly.music.data.model.ArtistNames
import com.wavly.music.data.model.ArtistRef
import com.wavly.music.data.model.BrowseType
import com.wavly.music.data.model.SearchResult
import com.wavly.music.data.model.Song
import com.wavly.music.data.model.withOwnArtistNames
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Before
import org.junit.Test
import java.io.File

/** The names are what YouTube Music answered on 2026-12-28. */
class ArtistNamesTest {
    private val tulus = "UC_DHlXllTSMB8pTC38_leFg"

    @Before @After
    fun forget() = ArtistNames.forget()

    private fun song(artist: String, id: String? = tulus, artists: List<ArtistRef> = emptyList()) =
        Song(videoId = "FUjEcpRpHA0", title = "Gajah", artist = artist, thumbnailUrl = null, artistId = id, artists = artists)

    @Test
    fun onlyAnotherSpellingOfTheNameGivesWay() {
        fun shown(credited: String, own: String): String {
            ArtistNames.learn(tulus, own)
            return ArtistNames.shown(credited, tulus)
        }
        for ((credited, own) in listOf(
            "Muhammad Tulus" to "Tulus",
            "Vidi Aldiano" to "VIDI",
            "Anneth Delliecia" to "Anneth",
            "Mytha" to "Mytha Lestari",
            "Prinsamandagie" to "Prinsa Mandagie",
        )) assertEquals(own, shown(credited, own))
        for ((credited, own) in listOf(
            "Rizky Febian Feat. Chandra Liow" to "Rizky Febian",
            "Hivi!, Gerald Situmorang, Ify Alyssa & Sri Hanuraga" to "Hivi!",
            "Chilla Irawan" to "Ashira Zamita",
            "Raim Laode" to "Raim laode",
            "Peterpan" to "NOAH",
            "" to "Tulus",
        )) assertEquals(credited, shown(credited, own))
    }

    @Test
    fun aSongTakesTheNameOfItsArtist() {
        val credited = song("Muhammad Tulus")
        assertSame("nothing is known yet", credited, credited.withOwnArtistNames())
        ArtistNames.learn(tulus, "Tulus")
        assertEquals("Tulus", credited.withOwnArtistNames().artist)
        assertEquals("Muhammad Tulus", song("Muhammad Tulus", id = null).withOwnArtistNames().artist)
        assertEquals("Muhammad Tulus", song("Muhammad Tulus", id = "UC_other").withOwnArtistNames().artist)
    }

    @Test
    fun guestsStayInTheLine() {
        ArtistNames.learn(tulus, "Tulus")
        val both = listOf(ArtistRef("Glenn Fredly", "UC_glenn"), ArtistRef("Muhammad Tulus", tulus))
        val shown = song("Glenn Fredly, Muhammad Tulus", "UC_glenn", both).withOwnArtistNames()
        assertEquals("Glenn Fredly, Tulus", shown.artist)
        assertEquals(listOf("Glenn Fredly", "Tulus"), shown.artists.map { it.name })
        assertSame(shown, shown.withOwnArtistNames())
    }

    @Test
    fun namesOutliveTheApp() {
        val file = File.createTempFile("artist_names", ".tsv")
        try {
            ArtistNames.init(file)
            ArtistNames.learn(tulus, "Muhammad Tulus")
            ArtistNames.learn(tulus, "Tulus")
            ArtistNames.learn(tulus, "Tulus")
            assertEquals(2, file.readLines().size)
            ArtistNames.forget()
            assertFalse(ArtistNames.knows(tulus))
            ArtistNames.init(file)
            assertEquals("Tulus", ArtistNames.shown("Muhammad Tulus", tulus))
        } finally {
            file.delete()
        }
    }

    /** The artist stands below the songs and the album in the answer, and still names them. */
    @Test
    fun aSearchNamesItsOwnResults() {
        fun browse(id: String, type: String) =
            """"navigationEndpoint":{"browseEndpoint":{"browseId":"$id","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_$type"}}}}"""
        fun column(runs: String) =
            """{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[$runs]}}}"""
        fun row(title: String, subtitle: String, more: String) =
            """{"musicResponsiveListItemRenderer":{"flexColumns":[${column("""{"text":"$title"}""")},${column(subtitle)}],$more}}"""
        val credit = """{"text":"Muhammad Tulus",${browse(tulus, "ARTIST")}}"""
        val response = Json.parseToJsonElement(
            """{"contents":[
              {"musicCardShelfRenderer":{"title":{"runs":[{"text":"Jangan Cintai Aku Apa Adanya"}]},
                "subtitle":{"runs":[{"text":"Song"},{"text":" • "},$credit,{"text":" • "},{"text":"3:42"}]},
                "onTap":{"watchEndpoint":{"videoId":"FUjEcpRpHA0"}}}},
              ${row("Gajah", """{"text":"Song"},{"text":" • "},$credit""", """"playlistItemData":{"videoId":"3j1V8HSuYio"}""")},
              ${row("Gajah", """{"text":"Album"},{"text":" • "},$credit,{"text":" • "},{"text":"2014"}""", browse("MPREb_gajah", "ALBUM"))},
              ${row("Tulus", """{"text":"Artist"},{"text":" • "},{"text":"47M monthly audience"}""", browse(tulus, "ARTIST"))}
            ]}""",
        ).jsonObject
        val rows = InnertubeParser.parseSearchPage(response).rows
        val songs = rows.mapNotNull { (it as? SearchResult.TopTrack)?.song ?: (it as? SearchResult.Track)?.song }
        assertEquals(listOf("Tulus", "Tulus"), songs.map { it.artist })
        assertEquals(listOf("Tulus", "Tulus"), songs.map { it.artists.single().name })
        val album = rows.filterIsInstance<SearchResult.Browse>().single { it.item.type == BrowseType.ALBUM }
        assertEquals("Album • Tulus • 2014", album.item.subtitle)
    }
}
