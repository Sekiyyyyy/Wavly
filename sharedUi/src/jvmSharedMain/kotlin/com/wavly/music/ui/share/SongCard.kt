package com.wavly.music.ui.share

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageShader
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.wavly.music.sharedui.resources.Res
import com.wavly.music.sharedui.resources.dm_sans_medium
import com.wavly.music.sharedui.resources.dm_sans_semibold
import com.wavly.music.sharedui.resources.plus_jakarta_sans_extrabold
import com.wavly.music.ui.graphics.imageBitmapOf
import org.jetbrains.compose.resources.Font
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

enum class SongCardStyle { Aura, Glass, Vinyl, Poster }

enum class SongCardFormat(val width: Int, val height: Int) { Card(1080, 1350), Story(1080, 1920), Square(1080, 1080) }

/** What is on a song card. */
data class SongCard(
    val title: String,
    val artist: String,
    val album: String,
    /** Where the song is, for the style that shows a player. */
    val positionMs: Long,
    val durationMs: Long,
    val style: SongCardStyle,
    val format: SongCardFormat,
    /** Lines of the lyrics, in the order they are sung. They take the place of the large cover. */
    val lines: List<String> = emptyList(),
) {
    companion object {
        const val MOST_LINES = 4
    }
}

/** The two typefaces of the Windows app: one to read, one for titles. */
class SongCardFonts(val resolver: FontFamily.Resolver, val titles: FontFamily, val text: FontFamily)

@Composable
fun rememberSongCardFonts(): SongCardFonts {
    val resolver = LocalFontFamilyResolver.current
    val title = Font(Res.font.plus_jakarta_sans_extrabold, FontWeight.ExtraBold)
    val medium = Font(Res.font.dm_sans_medium, FontWeight.Medium)
    val semibold = Font(Res.font.dm_sans_semibold, FontWeight.SemiBold)
    return remember(resolver, title, medium, semibold) { SongCardFonts(resolver, FontFamily(title), FontFamily(medium, semibold)) }
}

/** Draws [card], a [scale] of 1 being the size it is shared in. Not for the main thread. */
fun drawSongCard(card: SongCard, picture: SongCardPicture, fonts: SongCardFonts, scale: Float = 1f): ImageBitmap {
    val image = ImageBitmap((card.format.width * scale).roundToInt(), (card.format.height * scale).roundToInt())
    val size = Size(image.width.toFloat(), image.height.toFloat())
    CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(image), size) {
        scale(scale, scale, Offset.Zero) { Pen(this, card, picture, fonts).draw() }
    }
    return image
}

/** Poster paper, and the ink on it. */
private val PAPER = Color(0xFFF4F1EA)
private val INK = Color(0xFF16151A)

private fun icon(vararg paths: String) = paths.map { PathParser().parsePathString(it).toPath() }
private val MARK = icon(
    "M 1.34 12.45 A 2.1 2.1 0 1 1 4.89 10.29 L 8.87 16.33 C 9.29 16.89 9.8 17.05 10.29 16.93 C 9.85 17.64 9.15 18.39 8.25 18.71 C 7.8 18.85 7.29 18.86 6.79 18.77 C 5.9 18.6 5.15 18.11 4.57 17.27 Z",
    "M 7.08 14.82 L 10.05 10.69 C 10.65 9.84 11.44 9.64 12.11 9.64 C 12.99 9.64 13.75 10.11 14.38 11.09 L 14.63 11.47 C 14.05 11.41 13.64 11.77 13.29 12.33 L 10.29 17.05 L 7.13 17.55 Z",
    "M 11.67 14 L 14.08 10.91 L 15.85 13.09 L 13.04 16 Z",
    "M 16.62 13.02 L 16.62 6.36 C 16.62 5.56 17.16 5.15 17.89 5.15 C 18.25 5.15 18.64 5.29 19.18 5.58 L 21.42 6.78 C 22.51 7.38 23.02 8.18 23.02 9.41 L 23.02 10.82 C 23.02 11.6 22.85 12.24 22.56 12.75 C 22.56 11.67 22.33 10.76 21.45 10.18 C 20.9 9.84 19.87 9.42 18.23 8.77 L 18.17 14.32 C 18.17 16.38 17.04 17.86 15.35 17.86 C 13.84 17.86 12.72 16.73 12.72 15.25 C 12.72 13.78 13.85 12.64 15.35 12.64 C 15.85 12.64 16.26 12.77 16.62 13.02 Z",
)
private val PLAY = icon("M7 4.9 C7 3.8 8.1 3.1 9.1 3.7 L20 10.6 C21 11.2 21 12.8 20 13.4 L9.1 20.3 C8.1 20.9 7 20.2 7 19.1 Z")
private val FORWARD = icon(
    "M2.5 6.2 C2.5 5.2 3.6 4.7 4.4 5.2 L11.6 10.9 C12.3 11.5 12.3 12.5 11.6 13.1 L4.4 18.8 C3.6 19.3 2.5 18.8 2.5 17.8 Z",
    "M12.5 6.2 C12.5 5.2 13.6 4.7 14.4 5.2 L21.6 10.9 C22.3 11.5 22.3 12.5 21.6 13.1 L14.4 18.8 C13.6 19.3 12.5 18.8 12.5 17.8 Z",
)
private val BACKWARD = icon(
    "M21.5 6.2 C21.5 5.2 20.4 4.7 19.6 5.2 L12.4 10.9 C11.7 11.5 11.7 12.5 12.4 13.1 L19.6 18.8 C20.4 19.3 21.5 18.8 21.5 17.8 Z",
    "M11.5 6.2 C11.5 5.2 10.4 4.7 9.6 5.2 L2.4 10.9 C1.7 11.5 1.7 12.5 2.4 13.1 L9.6 18.8 C10.4 19.3 11.5 18.8 11.5 17.8 Z",
)

private fun clock(ms: Long): String {
    val (h, m, s) = Triple(ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60)
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}

/** A card while it is drawn. Everything is measured in pixels of the full size, as in `share.rs`. */
private class Pen(private val on: DrawScope, private val card: SongCard, private val art: SongCardPicture, private val fonts: SongCardFonts) {
    private val w = card.format.width.toFloat()
    private val h = card.format.height.toFloat()
    private val whole = Rect(0f, 0f, w, h)
    private val quote = card.lines.isNotEmpty()
    private val square = card.format == SongCardFormat.Square
    private val length = if (card.durationMs > 0) clock(card.durationMs) else ""
    private val measurer = TextMeasurer(fonts.resolver, Density(1f), LayoutDirection.Ltr, cacheSize = 0)

    fun draw() = when (card.style) {
        SongCardStyle.Aura -> aura()
        SongCardStyle.Glass -> glass()
        SongCardStyle.Vinyl -> vinyl()
        SongCardStyle.Poster -> poster()
    }

    private fun by(card: Float, story: Float, square: Float) = when (this.card.format) {
        SongCardFormat.Card -> card
        SongCardFormat.Story -> story
        SongCardFormat.Square -> square
    }
    private fun at(x: Float, y: Float, width: Float, height: Float) = Rect(x, y, x + width, y + height)

    // ---- Words ------------------------------------------------------------------------

    private fun set(text: String, size: Float, weight: FontWeight, width: Float, lines: Int): TextLayoutResult {
        val title = weight == FontWeight.ExtraBold
        val style = TextStyle(
            fontFamily = if (title) fonts.titles else fonts.text,
            fontWeight = weight,
            fontSize = size.sp,
            // Large titles are set tight.
            letterSpacing = if (title) (-0.03).em else 0.em,
            lineHeight = 1.28.em,
            lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
        )
        return measurer.measure(text, style, TextOverflow.Ellipsis, softWrap = lines > 1, maxLines = lines, constraints = Constraints(maxWidth = width.toInt()))
    }
    private val TextLayoutResult.w get() = size.width.toFloat()
    private val TextLayoutResult.h get() = size.height.toFloat()
    private fun put(text: TextLayoutResult, x: Float, y: Float, color: Color) = on.drawText(text, color, Offset(x, y))

    /** The chosen lines as large as they fit in [room], with the gap between them. */
    private fun lyrics(largest: Float, width: Float, room: Float): Pair<List<TextLayoutResult>, Float> {
        var size = largest
        while (true) {
            val set = card.lines.map { set(it, size, FontWeight.ExtraBold, width, 3) }
            val gap = size * 0.34f
            if (tall(set, gap) <= room || size < 34f) return set to gap
            size *= 0.93f
        }
    }
    private fun tall(set: List<TextLayoutResult>, gap: Float) = set.fold(-gap) { sum, line -> sum + line.h + gap }
    private fun putAll(set: List<TextLayoutResult>, gap: Float, x: Float, y: Float, color: Color) {
        set.fold(y) { top, line -> put(line, x, top, color); top + line.h + gap }
    }

    /** The lines a title breaks into. Two of about the same width look better than a long one and a word. */
    private fun split(text: String, size: Float, width: Float): List<TextLayoutResult> {
        fun one(s: String, most: Float = 1e5f) = set(s, size, FontWeight.ExtraBold, most, 1)
        val words = text.split(' ').filter(String::isNotEmpty)
        if (one(text).w <= width || words.size < 2) return listOf(one(text, width))
        fun halves(n: Int) = listOf(words.take(n).joinToString(" "), words.drop(n).joinToString(" "))
        return halves((1 until words.size).minBy { n -> halves(n).maxOf { one(it).w } }).map { one(it, width) }
    }

    // ---- Shapes -----------------------------------------------------------------------

    private fun fill(b: Rect, color: Color, corner: Float = 0f) = on.drawRoundRect(color, b.topLeft, b.size, CornerRadius(corner))
    private fun gradient(b: Rect, from: Color, to: Color, corner: Float = 0f, toward: Offset = Offset(0f, 1f)) {
        // From the corner it leaves to the one it reaches, however it leans.
        val long = hypot(toward.x, toward.y)
        val unit = toward / long
        val reach = (abs(unit.x) * b.width + abs(unit.y) * b.height) / 2f
        on.drawRoundRect(Brush.linearGradient(listOf(from, to), b.center - unit * reach, b.center + unit * reach), b.topLeft, b.size, CornerRadius(corner))
    }
    /** Along the inside of the edge. */
    private fun stroke(b: Rect, corner: Float, width: Float, color: Color) {
        val inner = b.deflate(width / 2f)
        on.drawRoundRect(color, inner.topLeft, inner.size, CornerRadius(max(0f, corner - width / 2f)), Stroke(width))
    }
    /** The middle of [image] that has the shape of [b]. */
    private fun crop(image: ImageBitmap, b: Rect): Rect {
        val k = min(image.width / b.width, image.height / b.height)
        val size = Size(b.width * k, b.height * k)
        return Rect(Offset((image.width - size.width) / 2f, (image.height - size.height) / 2f), size)
    }
    private fun image(image: ImageBitmap, b: Rect, corner: Float = 0f, part: Rect = crop(image, b)) {
        val k = b.width / part.width
        // In the pixels of the picture, so that a round corner is as smooth as any other edge.
        on.withTransform({
            translate(b.left, b.top)
            scale(k, b.height / part.height, Offset.Zero)
            translate(-part.left, -part.top)
        }) { drawRoundRect(ShaderBrush(ImageShader(image)), part.topLeft, part.size, CornerRadius(corner / k)) }
    }
    private fun shadow(b: Rect, corner: Float, soft: Float, color: Color, down: Float, right: Float = 0f) {
        // Small, as it is blurred anyway.
        val step = max(2f, soft / 10f)
        val margin = soft * 2.5f
        val (cols, rows) = ceil((b.width + margin * 2) / step).toInt() to ceil((b.height + margin * 2) / step).toInt()
        val half = Offset(b.width / 2f, b.height / 2f)
        val round = min(corner, min(half.x, half.y))
        val shade = IntArray(cols * rows) { n ->
            val x = abs((n % cols + 0.5f) * step - margin - half.x) - half.x + round
            val y = abs((n / cols + 0.5f) * step - margin - half.y) - half.y + round
            val outside = hypot(max(x, 0f), max(y, 0f)) + min(max(x, y), 0f) - round
            ((color.alpha / (1f + exp(outside / (soft * 0.42f))) * 255f).roundToInt() shl 24) or
                ((color.red * 255f).roundToInt() shl 16) or ((color.green * 255f).roundToInt() shl 8) or (color.blue * 255f).roundToInt()
        }
        on.translate(b.left - margin + right, b.top - margin + down) {
            drawImage(imageBitmapOf(shade, cols, rows), dstSize = IntSize((cols * step).roundToInt(), (rows * step).roundToInt()), filterQuality = FilterQuality.Medium)
        }
    }
    private fun grain(strength: Float) {
        for (x in 0 until card.format.width step 256) for (y in 0 until card.format.height step 256) {
            on.drawImage(SongCardPicture.grain, dstOffset = IntOffset(x, y), alpha = strength)
        }
    }
    private fun icon(paths: List<androidx.compose.ui.graphics.Path>, center: Offset, size: Float, color: Color) {
        on.withTransform({
            translate(center.x - size / 2f, center.y - size / 2f)
            scale(size / 24f, size / 24f, Offset.Zero)
        }) { paths.forEach { drawPath(it, color) } }
    }
    private fun cover(b: Rect, corner: Float = 0f) {
        image(art.cover, b, corner)
        if (!art.hasArt) icon(MARK, b.center, b.width * 0.3f, Color.White)
    }
    private fun name(size: Float) = set("Wavly", size * 0.62f, FontWeight.ExtraBold, 300f, 1)
    private fun markWidth(size: Float) = size * 1.14f + name(size).w
    /** The logo and the name, [middle] being the height of their middle. */
    private fun mark(x: Float, middle: Float, size: Float, color: Color) {
        icon(MARK, Offset(x + size / 2f, middle), size * 1.05f, color)
        val name = name(size)
        put(name, x + size * 1.14f, middle - name.h / 2f, color)
    }

    // ---- The four cards ---------------------------------------------------------------

    private val white = Color.White
    private fun Color.fade(alpha: Float) = copy(alpha = this.alpha * alpha)

    /** The cover in a room lit by its own colours. */
    private fun aura() {
        image(art.mesh, whole)
        gradient(whole, Color.Transparent, Color.Black.fade(0.42f))
        grain(0.075f)
        val bottom = by(70f, 210f, 62f)
        val markWidth = markWidth(44f)
        if (!quote) {
            val z = by(780f, 850f, 590f)
            val title = split(card.title, by(66f, 74f, 54f), w - 150f)
            val artist = set(card.artist, by(34f, 38f, 30f), FontWeight.Medium, w - 200f, 1)
            val gap = by(58f, 70f, 44f)
            val tall = z + gap + title.fold(0f) { sum, line -> sum + line.h } + 14f + artist.h
            val y = max(56f, (h - bottom - 40f - tall) / 2f)
            val b = at((w - z) / 2f, y, z, z)
            shadow(b, 44f, 90f, Color.Black.fade(0.5f), down = 44f)
            cover(b, 44f)
            stroke(b, 44f, 2f, white.fade(0.16f))
            val under = title.fold(y + z + gap) { top, line -> put(line, (w - line.w) / 2f, top, white); top + line.h }
            put(artist, (w - artist.w) / 2f, under + 14f, white.fade(0.72f))
            mark((w - markWidth) / 2f, h - bottom, 44f, white.fade(0.85f))
        } else {
            val pad = 84f
            val z = 132f
            val foot = h - bottom - z - 64f
            val top = by(110f, 260f, 80f)
            val room = foot - top - 60f
            val (set, gap) = lyrics(by(88f, 96f, 72f), w - pad * 2, room)
            putAll(set, gap, pad, top + (room - tall(set, gap)) / 2f, white)
            cover(at(pad, foot, z, z), 26f)
            val names = w - pad * 2 - z - 30f
            val title = set(card.title, 38f, FontWeight.ExtraBold, names, 1)
            put(title, pad + z + 30f, foot + z / 2f - title.h - 1f, white)
            put(set(card.artist, 30f, FontWeight.Medium, names, 1), pad + z + 30f, foot + z / 2f + 5f, white.fade(0.7f))
            mark(w - pad - markWidth, h - bottom, 44f, white.fade(0.85f))
        }
    }

    /** The cover as far as it goes, and a player of frosted glass over it. */
    private fun glass() {
        image(if (quote) art.frost else art.cover, whole)
        gradient(whole, Color.Black.fade(if (quote) 0.2f else 0.1f), Color.Black.fade(0.36f))
        grain(0.05f)
        val side = by(56f, 60f, 48f)
        val low = by(56f, 240f, 48f)
        val width = w - side * 2
        val inner = 50f
        val markWidth = markWidth(40f)
        if (quote) {
            val (set, gap) = lyrics(by(74f, 80f, 62f), width - inner * 2, h - low * 2 - 330f)
            val high = tall(set, gap) + 270f
            val y = (h - high) / 2f
            pane(at(side, y, width, high), 60f)
            putAll(set, gap, side + inner, y + 58f, white)
            val z = 104f
            val foot = y + high - inner - z
            cover(at(side + inner, foot, z, z), 22f)
            val names = width - inner * 2 - z - 26f - markWidth - 30f
            val title = set(card.title, 34f, FontWeight.ExtraBold, names, 1)
            put(title, side + inner + z + 26f, foot + z / 2f - title.h, white)
            put(set(card.artist, 27f, FontWeight.Medium, names, 1), side + inner + z + 26f, foot + z / 2f + 5f, white.fade(0.72f))
            mark(side + width - inner - markWidth, foot + z / 2f, 40f, white.fade(0.9f))
            return
        }
        val line = width - inner * 2
        val title = set(card.title, by(56f, 60f, 50f), FontWeight.ExtraBold, line, 2)
        val artist = set(card.artist, 33f, FontWeight.Medium, line, 1)
        val high = 46f + title.h + 8f + artist.h + 40f + 8f + 14f + 32f + 20f + 66f + 40f
        pane(at(side, h - low - high, width, high), 60f)
        var y = h - low - high + 46f
        put(title, side + inner, y, white)
        y += title.h + 8f
        put(artist, side + inner, y, white.fade(0.74f))
        y += artist.h + 40f
        val part = if (card.durationMs > 0) (card.positionMs.toFloat() / card.durationMs).coerceIn(0f, 1f) else 0f
        fill(at(side + inner, y, line, 8f), white.fade(0.28f), 4f)
        fill(at(side + inner, y, max(8f, line * part), 8f), white, 4f)
        y += 22f
        put(set(clock(card.positionMs), 25f, FontWeight.SemiBold, 200f, 1), side + inner, y, white.fade(0.72f))
        val length = set(length, 25f, FontWeight.SemiBold, 200f, 1)
        put(length, side + inner + line - length.w, y, white.fade(0.72f))
        y += 85f
        icon(BACKWARD, Offset(w / 2f - 132f, y), 52f, white)
        icon(PLAY, Offset(w / 2f, y), 66f, white)
        icon(FORWARD, Offset(w / 2f + 132f, y), 52f, white)
        pane(at(side, low, markWidth + 56f, 72f), 36f)
        mark(side + 27f, low + 36f, 40f, white)
    }
    /** Glass, with the part of the cover behind it out of focus. */
    private fun pane(b: Rect, corner: Float) {
        shadow(b, corner, 56f, Color.Black.fade(0.36f), down = 26f)
        val behind = crop(art.frost, whole)
        val k = behind.width / w
        image(art.frost, b, corner, Rect(behind.topLeft + b.topLeft * k, b.size * k))
        gradient(b, white.fade(0.2f), Color.Black.fade(0.3f), corner)
        fill(b, Color.Black.fade(0.2f), corner)
        // Light catches the rim.
        stroke(b, corner, 2.5f, white.fade(0.3f))
    }

    /** A record on its way out of the sleeve, on paper in the hue of the cover. */
    private fun vinyl() {
        gradient(whole, lerp(art.paper, Color(0xFFFFFDF6), 0.35f), art.paper, toward = Offset(0.35f, 1f))
        grain(0.085f)
        val pad = 84f
        val z = if (quote) by(400f, 520f, 330f) else by(650f, 660f, 480f)
        val title = set(card.title, by(82f, 96f, 62f), FontWeight.ExtraBold, w - pad * 2, 2)
        val foot = h - by(78f, 210f, 66f)
        val y = if (quote || square) by(84f, 230f, 66f) else max(70f, (foot - 60f - (z + 64f + title.h + 16f + 46f)) / 2f)

        // The record lies under the sleeve, and both throw a shadow to the lower right.
        val r = z * 0.94f
        val disc = at(pad + z - r * 0.53f, y + (z - r) / 2f, r, r)
        shadow(disc, r, 34f, art.ink.fade(0.4f), down = 26f, right = 14f)
        image(SongCardPicture.record, disc)
        val label = Rect(disc.center, r * 0.175f)
        cover(label, r)
        stroke(label, r * 0.175f, 3f, Color.Black.fade(0.35f))
        on.drawCircle(art.paper, r * 0.016f, disc.center)
        val sleeve = at(pad, y, z, z)
        shadow(sleeve, 6f, 46f, art.ink.fade(0.5f), down = 26f, right = 10f)
        cover(sleeve, 6f)
        // A sleeve is open on the side of the record: its edge is a thin shade.
        gradient(at(pad + z - 16f, y, 16f, z), Color.Transparent, Color.Black.fade(0.28f), toward = Offset(1f, 0f))
        stroke(sleeve, 6f, 1.5f, white.fade(0.22f))

        if (quote) {
            val from = y + z + by(56f, 80f, 44f)
            val (set, gap) = lyrics(by(92f, 100f, 64f), w - pad * 2, foot - 92f - from)
            putAll(set, gap, pad, from, art.ink)
        } else {
            val from = y + z + by(64f, 72f, 40f)
            put(title, pad - 3f, from, art.ink)
            put(set(card.artist, by(38f, 42f, 32f), FontWeight.SemiBold, w - pad * 2, 1), pad, from + title.h + 12f, art.accent)
        }
        fill(at(pad, foot - 40f, w - pad * 2, 2.5f), art.ink.fade(0.22f))
        val markWidth = markWidth(42f)
        mark(w - pad - markWidth, foot + 8f, 42f, art.ink)
        val about = if (quote) "${card.title} — ${card.artist}" else listOf(card.album, length).filter(String::isNotEmpty).joinToString("  ·  ")
        val info = set(about, 28f, FontWeight.SemiBold, w - pad * 2 - markWidth - 40f, 1)
        put(info, pad, foot + 8f - info.h / 2f, art.ink.fade(0.72f))
    }

    /** A print for the wall, with the colours of the cover as a strip. */
    private fun poster() {
        fill(whole, PAPER)
        grain(0.07f)
        val pad = 78f
        val wide = w - pad * 2
        val top = by(78f, 220f, 72f)
        val foot = h - by(74f, 220f, 66f)
        fun strip(place: (Int) -> Rect) = art.five.forEachIndexed { n, color -> fill(place(n), color) }
        if (quote) {
            val z = by(250f, 300f, 210f)
            cover(at(pad, top, z, z))
            strip { at(pad + z + 16f, top + z / 5f * it, 46f, z / 5f + 1f) }
            put(set(card.title, 40f, FontWeight.ExtraBold, wide - z - 100f, 2), pad + z + 96f, top - 4f, INK)
            val artist = set(card.artist, 29f, FontWeight.Medium, wide - z - 100f, 1)
            put(artist, pad + z + 96f, top + z - artist.h, INK.fade(0.6f))
            val from = top + z + 70f
            val room = foot - 96f - from
            val (set, gap) = lyrics(by(94f, 108f, 74f), wide, room)
            putAll(set, gap, pad - 3f, from + (room - tall(set, gap)) / 2f, INK)
        } else {
            val z = if (square) 610f else wide
            cover(at(pad, top, z, z))
            val y = if (square) {
                strip { at(pad + z + 18f, top + z / 5f * it, wide - z - 18f, z / 5f + 1f) }
                top + z + 34f
            } else {
                strip { at(pad + wide / 5f * it, top + z + 16f, wide / 5f + 1f, by(30f, 46f, 0f)) }
                top + z + 16f + by(56f, 102f, 0f)
            }
            val title = set(card.title, by(62f, 104f, 58f), FontWeight.ExtraBold, wide, if (card.format == SongCardFormat.Story) 3 else 1)
            put(title, pad - 3f, y, INK)
            put(set(card.artist, by(37f, 46f, 34f), FontWeight.Medium, wide, 1), pad, y + title.h + by(0f, 14f, 0f) + 2f, INK.fade(0.66f))
        }
        fill(at(pad, foot - 42f, wide, 3f), INK)
        val markWidth = markWidth(42f)
        mark(w - pad - markWidth, foot + 6f, 42f, INK)
        val album = set(card.album, 26f, FontWeight.SemiBold, wide - markWidth - 200f, 1)
        put(album, pad, foot + 6f - album.h / 2f, INK)
        val time = set(length, 26f, FontWeight.SemiBold, 160f, 1)
        put(time, pad + if (card.album.isEmpty()) 0f else album.w + 28f, foot + 6f - time.h / 2f, INK.fade(0.5f))
    }
}
