package com.wavly.music.ui.share

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import com.wavly.music.ui.graphics.argbPixels
import com.wavly.music.ui.graphics.imageBitmapOf
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/**
 * Everything a song card is made of that comes from its cover. Slow enough to belong off the main
 * thread. The numbers are those of the Windows app (`share.rs`), so a song looks the same wherever
 * it is shared from.
 */
class SongCardPicture(source: ImageBitmap?) {
    /** There was a cover. Without one the card is dressed in the colours of Wavly. */
    val hasArt = source != null
    val cover: ImageBitmap

    /** The colours of the cover run into each other: vivid, and dark enough for white words. */
    val mesh: ImageBitmap

    /** The cover behind frosted glass. */
    val frost: ImageBitmap

    /** Paper and ink in the hue of the cover. */
    val paper: Color
    val ink: Color
    val accent: Color

    /** The strongest colours, from light to dark. */
    val five: List<Color>

    init {
        val square = if (source == null) placeholder() else Plane.middleOf(source)
        cover = square.toBitmap()
        mesh = mesh(square)
        frost = square.averaged(160).blurred(5.5f).enlarged(SOFT_SIZE).toBitmap()

        val centers = centers(square.averaged(40))
        // The hue that strikes: vivid, and not only a speck.
        val (hue, saturation) = centers.maxBy { (color, share) ->
            val (_, s, l) = hsl(color)
            s * max(0.05f, 1f - abs(l - 0.5f) * 1.4f) * (0.25f + share)
        }.let { hsl(it.first) }
        fun tone(s: Float, l: Float) = Color.hsl(hue * 360f, if (saturation < 0.12f) 0.03f else s, l)
        paper = tone(0.42f, 0.86f)
        ink = tone(0.5f, 0.13f)
        accent = tone(0.62f, 0.42f)
        five = centers.map { it.first }.sortedByDescending(::luma).map { Color(it[0], it[1], it[2]) }
    }

    companion object {
        private const val SOFT_SIZE = 540

        /** Black and white specks. Without them a soft gradient looks like plastic. */
        val grain: ImageBitmap by lazy {
            var seed = 0x9e3779b9.toInt()
            val specks = IntArray(256 * 256) {
                seed = seed xor (seed shl 13)
                seed = seed xor (seed ushr 17)
                seed = seed xor (seed shl 5)
                (((seed ushr 8) and 0xff) shl 24) or (if (seed and 1 == 0) 0 else 0xffffff)
            }
            imageBitmapOf(specks, 256, 256)
        }

        /** A record from above, in the light of a window. Its label is drawn over the middle. */
        val record: ImageBitmap by lazy {
            val n = 900
            val pixels = IntArray(n * n)
            for (y in 0 until n) for (x in 0 until n) {
                val dx = (x + 0.5f) / n * 2f - 1f
                val dy = (y + 0.5f) / n * 2f - 1f
                val r = hypot(dx, dy)
                val edge = ((1f - r) * n * 0.5f).coerceIn(0f, 1f)
                if (edge == 0f) continue
                val wave = sin(r * 640f)
                val gap = floatArrayOf(0.52f, 0.66f, 0.81f).any { abs(r - it) < 0.0035f }
                val grooves = if (r in 0.38f..0.965f) wave * 0.012f - (if (gap) 0.035f else 0f) else 0f
                // Grooves mirror a lamp as two fans of light.
                val turn = atan2(dy, dx) + 0.72f
                val fans = abs(cos(turn)).pow(26) * 0.26f + abs(cos(turn + 0.5f)).pow(60) * 0.1f
                val shine = if (r > 0.36f) fans * (0.75f + wave * 0.25f) else 0f
                val rim = if (r > 0.975f) 0.07f else 0f
                val c = ((0.062f + grooves + shine + rim).coerceIn(0f, 1f) * 255f).toInt()
                pixels[y * n + x] = ((edge * 255f).toInt() shl 24) or (c shl 16) or (c shl 8) or min(255, (c * 1.04f).toInt())
            }
            imageBitmapOf(pixels, n, n)
        }

        private fun placeholder(): Plane {
            val from = floatArrayOf(0xfa / 255f, 0x2d / 255f, 0x55 / 255f)
            val to = floatArrayOf(0x8b / 255f, 0x5c / 255f, 0xf6 / 255f)
            return Plane(64) { x, y, channel -> from[channel] + (to[channel] - from[channel]) * (x + y) / 126f }
        }

        private fun mesh(square: Plane): ImageBitmap {
            val soft = square.averaged(48).blurred(7.5f)
            val mean = (0 until 48 * 48).map { luma(soft[it]) }.average().toFloat()
            val k = min(2.2f, mean.coerceIn(0.2f, 0.34f) / max(mean, 0.02f))
            val vivid = Plane(48) { x, y, channel ->
                val c = soft[y * 48 + x]
                val l = luma(c)
                ((l + (c[channel] - l) * 1.7f) * k).coerceIn(0f, 0.62f)
            }
            return vivid.enlarged(SOFT_SIZE).toBitmap()
        }

        /** Five colours, each in the middle of those closest to it, with its share of the cover. */
        private fun centers(small: Plane): List<Pair<FloatArray, Float>> {
            val dots = List(small.size * small.size) { small[it] }
            fun far(a: FloatArray, b: FloatArray) = (0..2).fold(0f) { sum, i -> sum + (a[i] - b[i]) * (a[i] - b[i]) }
            // They start far apart. An average of everything would be mud.
            val middles = mutableListOf(dots[dots.size / 2])
            while (middles.size < 5) middles += dots.maxBy { dot -> middles.minOf { far(it, dot) } }
            var share = List(5) { 0f }
            repeat(8) {
                val groups = dots.groupBy { dot -> (0..4).minBy { far(middles[it], dot) } }
                groups.forEach { (n, group) -> middles[n] = FloatArray(3) { c -> group.sumOf { it[c].toDouble() }.toFloat() / group.size } }
                share = List(5) { (groups[it]?.size ?: 0) / dots.size.toFloat() }
            }
            return middles.zip(share)
        }

        private fun luma(c: FloatArray) = c[0] * 0.299f + c[1] * 0.587f + c[2] * 0.114f

        private fun hsl(c: FloatArray): Triple<Float, Float, Float> {
            val (r, g, b) = c
            val high = max(r, max(g, b))
            val low = min(r, min(g, b))
            val l = (high + low) / 2f
            val d = high - low
            if (d < 1e-6f) return Triple(0f, 0f, l)
            val s = if (l > 0.5f) d / (2f - high - low) else d / (high + low)
            val h = when (high) {
                r -> (g - b) / d + if (g < b) 6f else 0f
                g -> (b - r) / d + 2f
                else -> (r - g) / d + 4f
            }
            return Triple(h / 6f, s, l)
        }
    }
}

/** A square picture in floats, `red, green, blue` after each other. */
private class Plane(val size: Int, private val values: FloatArray) {
    constructor(size: Int, value: (x: Int, y: Int, channel: Int) -> Float) :
        this(size, FloatArray(size * size * 3) { value(it / 3 % size, it / 3 / size, it % 3) })

    operator fun get(at: Int) = FloatArray(3) { values[at * 3 + it] }

    fun toBitmap(): ImageBitmap = imageBitmapOf(
        IntArray(size * size) { at ->
            (0..2).fold(0xff) { packed, c -> (packed shl 8) or (values[at * 3 + c].coerceIn(0f, 1f) * 255f + 0.5f).toInt() }
        },
        size, size,
    )

    /** Every pixel is the average of those it stands for. */
    fun averaged(to: Int): Plane {
        if (size <= to) return resampled(to) { at -> val i = min(size - 1, (at * size / to)); i to floatArrayOf(1f) }
        return resampled(to) { at ->
            val from = at * size / to
            val until = max(from + 1, (at + 1) * size / to)
            from to FloatArray(until - from) { 1f / (until - from) }
        }
    }

    fun blurred(sigma: Float): Plane {
        val reach = ceil(sigma * 2.5f).toInt()
        val weights = FloatArray(reach * 2 + 1) { exp(-(it - reach) * (it - reach) / (2f * sigma * sigma)) }
        val sum = weights.sum()
        for (i in weights.indices) weights[i] /= sum
        return resampled(size) { at -> (at - reach) to weights }
    }

    /** Larger through a smooth curve, so that no squares show. */
    fun enlarged(to: Int): Plane = resampled(to) { at ->
        val center = (at + 0.5f) * size / to - 0.5f
        val first = floor(center).toInt()
        val t = center - first
        first - 1 to floatArrayOf(
            ((-0.5f * t + 1f) * t - 0.5f) * t,
            (1.5f * t - 2.5f) * t * t + 1f,
            ((-1.5f * t + 2f) * t + 0.5f) * t,
            (0.5f * t - 0.5f) * t * t,
        )
    }

    /** First across, then down. [kernel] names the first source pixel of a target, and the weights from there on. */
    private inline fun resampled(to: Int, kernel: (Int) -> Pair<Int, FloatArray>): Plane {
        val kernels = Array(to) { kernel(it) }
        val across = FloatArray(to * size * 3)
        for (y in 0 until size) for (x in 0 until to) {
            val (first, weights) = kernels[x]
            for (c in 0..2) {
                var sum = 0f
                for (i in weights.indices) sum += weights[i] * values[(y * size + (first + i).coerceIn(0, size - 1)) * 3 + c]
                across[(y * to + x) * 3 + c] = sum
            }
        }
        val out = FloatArray(to * to * 3)
        for (y in 0 until to) {
            val (first, weights) = kernels[y]
            for (at in 0 until to * 3) {
                var sum = 0f
                for (i in weights.indices) sum += weights[i] * across[(first + i).coerceIn(0, size - 1) * to * 3 + at]
                out[y * to * 3 + at] = sum
            }
        }
        return Plane(to, out)
    }

    companion object {
        /** A video has a wide picture. The cards want the middle of it. */
        fun middleOf(image: ImageBitmap): Plane {
            val size = min(image.width, image.height)
            val (left, top) = (image.width - size) / 2 to (image.height - size) / 2
            val pixels = image.argbPixels()
            return Plane(size) { x, y, channel -> ((pixels[(top + y) * image.width + left + x] shr (16 - channel * 8)) and 0xff) / 255f }
        }
    }
}
