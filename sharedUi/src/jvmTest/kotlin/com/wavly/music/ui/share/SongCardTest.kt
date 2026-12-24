package com.wavly.music.ui.share

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asSkiaBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.createFontFamilyResolver
import androidx.compose.ui.text.platform.Font
import com.wavly.music.ui.graphics.argbPixels
import com.wavly.music.ui.graphics.imageBitmapOf
import org.jetbrains.skia.Image
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class SongCardTest {
    /** A folder with `cover.jpg`, for somebody who wants to look at the cards. They go there too. */
    private val looks = System.getenv("WAVLY_CARDS")?.let(::File)

    private val fonts = File("src/commonMain/composeResources/font").let { dir ->
        SongCardFonts(
            createFontFamilyResolver(),
            FontFamily(Font(File(dir, "plus_jakarta_sans_extrabold.ttf"), FontWeight.ExtraBold)),
            FontFamily(Font(File(dir, "dm_sans_medium.ttf"), FontWeight.Medium), Font(File(dir, "dm_sans_semibold.ttf"), FontWeight.SemiBold)),
        )
    }

    @Test
    fun `the card takes the colour that strikes, not the largest`() {
        // Two thirds red, one third nearly black, on a picture as wide as that of a video.
        val cover = imageBitmapOf(IntArray(480 * 300) { if (it % 480 > 290) 0xff1e1e22.toInt() else 0xffc8283c.toInt() }, 480, 300)
        val picture = SongCardPicture(cover)
        assertEquals(300 to 300, picture.cover.width to picture.cover.height)
        assertTrue(picture.accent.red > picture.accent.green * 1.8f && picture.accent.red > picture.accent.blue * 1.5f)
    }

    @Test
    fun `every card is drawn, with and without a cover and words`() {
        val picture = SongCardPicture(looks?.let { Image.makeFromEncoded(File(it, "cover.jpg").readBytes()).toComposeImageBitmap() })
        for (style in SongCardStyle.entries) for (format in SongCardFormat.entries) for (quote in listOf(false, true)) {
            val lines = if (quote) listOf("Lampu kota menyala pelan", "Kita berjalan tanpa tujuan") else emptyList()
            val card = SongCard("Senja di Kota", "Wavly Studio", "Warna Malam", 71_000, 214_000, style, format, lines)
            val image = drawSongCard(card, picture, fonts, if (looks == null) 0.25f else 1f)
            assertTrue(image.argbPixels().toSet().size > 100, "$style $format has something on it")
            if (looks != null) image.save(File(looks, "android-${style.ordinal}-${format.ordinal}-${if (quote) 1 else 0}.png"))
        }
    }

    private fun ImageBitmap.save(file: File) = file.writeBytes(Image.makeFromBitmap(asSkiaBitmap()).encodeToData()!!.bytes)
}
