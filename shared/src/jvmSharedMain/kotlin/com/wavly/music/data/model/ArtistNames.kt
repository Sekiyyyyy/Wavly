package com.wavly.music.data.model

import java.io.File
import java.util.concurrent.ConcurrentHashMap

/**
 * What each artist calls themselves on their own page, by the id of their channel.
 *
 * YouTube Music credits a song with the name its release was delivered under, so one artist can
 * have two: the older songs of Tulus are by "Muhammad Tulus", the newer ones by "Tulus". Both
 * link to one channel, and the name on its page is the one every song is shown with here.
 */
object ArtistNames {
    private val own = ConcurrentHashMap<String, String>()

    @Volatile private var file: File? = null

    /** Reads what was learned before from [file], one artist to a line, and adds to it from now on. */
    fun init(file: File) {
        runCatching {
            if (file.exists()) file.forEachLine { line ->
                val tab = line.indexOf('\t')
                if (tab > 0) own[line.substring(0, tab)] = line.substring(tab + 1)
            }
        }
        this.file = file
    }

    fun knows(id: String): Boolean = own.containsKey(id)

    /** [name] stands on the page of the artist with this [id]. */
    fun learn(id: String, name: String) {
        val clean = name.replace(SPACE, " ").trim()
        if (id.isBlank() || clean.isEmpty() || own.put(id, clean) == clean) return
        synchronized(this) { runCatching { file?.appendText("$id\t$clean\n") } }
    }

    /** What to show for an artist a song credits as [credited] and links to [id]. */
    fun shown(credited: String, id: String?): String {
        val name = own[id ?: return credited] ?: return credited
        return if (name != credited && isAnotherSpelling(credited, name)) name else credited
    }

    /** A test seam, so that one test cannot lean on names another one learned. */
    fun forget() {
        own.clear()
        file = null
    }

    private val SPACE = Regex("\\s+")
}

/**
 * Whether [credited] and [own] are one name written in two ways: "Muhammad Tulus" and "Tulus".
 *
 * That both belong to one channel is not enough. A credit may name guests in the same breath
 * ("Rizky Febian Feat. Chandra Liow"), and an artist who took a new name did release the older
 * songs under the old one. Case and accents alone are left as the song has them.
 */
private fun isAnotherSpelling(credited: String, own: String): Boolean {
    if (SEVERAL_ARTISTS.containsMatchIn(credited)) return false
    val a = normalizedArtistName(credited)
    val b = normalizedArtistName(own)
    if (a.isEmpty() || b.isEmpty() || a == b) return false
    if (a.replace(" ", "") == b.replace(" ", "")) return true
    val inCredit = a.split(' ').toSet()
    val inOwn = b.split(' ').toSet()
    return inCredit.containsAll(inOwn) || inOwn.containsAll(inCredit)
}

private val SEVERAL_ARTISTS =
    Regex("""[,;&/+，、・＆]|\s(feat|ft|featuring|with|and|dan|vs|x)\b""", RegexOption.IGNORE_CASE)

/** This song with its artists under their own names, see [ArtistNames]. */
fun Song.withOwnArtistNames(): Song {
    if (artists.isEmpty()) {
        val name = ArtistNames.shown(artist, artistId)
        return if (name == artist) this else copy(artist = name)
    }
    val named = artists.map { it.copy(name = ArtistNames.shown(it.name, it.browseId)) }
    if (named == artists) return this
    val line = creditSegments(artist, artists.map { ArtistCredit(it.name, it.browseId) })
        .joinToString("") { ArtistNames.shown(it.text, it.credit?.browseId) }
    return copy(artist = line, artists = named)
}
