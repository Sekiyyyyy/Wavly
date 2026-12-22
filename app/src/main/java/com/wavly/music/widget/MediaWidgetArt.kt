package com.wavly.music.widget

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.Shader
import android.os.SystemClock
import android.util.LruCache
import androidx.core.content.ContextCompat
import androidx.core.graphics.ColorUtils
import androidx.palette.graphics.Palette
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import com.wavly.music.R
import com.wavly.music.data.model.CARD_ART_PX
import com.wavly.music.data.model.HEADER_ART_PX
import com.wavly.music.data.model.NOTIFICATION_ART_PX
import com.wavly.music.data.model.PLAYER_ART_MEMORY_CACHE_KEY_EXTRA
import com.wavly.music.data.model.PLAYER_ART_PX
import com.wavly.music.data.model.ROW_ART_PX
import com.wavly.music.data.model.artworkAt
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt

/**
 * Draws album covers for the widgets. The rounded corners and the fade are part of the bitmap
 * because RemoteViews can do neither on every supported Android version.
 */
internal object MediaWidgetArt {

    /**
     * How a widget wants its cover. With [fadePx], the height of the text and controls over the
     * cover, the picture dissolves into its own colour behind them.
     */
    data class Cover(val widthPx: Int, val heightPx: Int, val radiusPx: Float, val fadePx: Int = 0) {
        companion object {
            const val MAX_RADIUS_DP = 16f

            fun square(sideDp: Float, density: Float): Cover {
                val side = (sideDp * density).roundToInt().coerceAtLeast(1)
                return Cover(side, side, minOf(MAX_RADIUS_DP * density, side * 0.22f))
            }
        }
    }

    /** The cover at [url] drawn as [spec], or null when there is none or it did not load. */
    suspend fun cover(context: Context, url: String?, spec: Cover): Bitmap? {
        if (url.isNullOrBlank()) return null
        peek(url, spec)?.let { return it }
        if (isCoolingOff(url)) return null
        val source = loadArtwork(context, url, maxOf(spec.widthPx, spec.heightPx))
        if (source == null) {
            failures[url] = SystemClock.elapsedRealtime()
            return null
        }
        val surface = ContextCompat.getColor(context, R.color.widget_surface)
        val fade = if (spec.fadePx > 0) glow(source)?.let { ColorUtils.blendARGB(surface, it, 0.5f) } else null
        return draw(source, spec, fade ?: surface)
            .also { composites.put(key(url, spec), it) }
    }

    /** The same cover if it has already been drawn, so an update that only swaps a glyph can go out at once. */
    fun peek(url: String, spec: Cover): Bitmap? = composites[key(url, spec)]

    private fun key(url: String, spec: Cover) = "$url|$spec"

    private fun draw(source: Bitmap, spec: Cover, surface: Int): Bitmap {
        val (width, height) = spec.widthPx.toFloat() to spec.heightPx.toFloat()
        val out = Bitmap.createBitmap(spec.widthPx, spec.heightPx, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)

        val scale = maxOf(width / source.width, height / source.height)
        // Under a fade the top of the picture is the part that stays visible.
        val fromTop = if (spec.fadePx > 0) 0.2f else 0.5f
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        paint.shader = BitmapShader(source, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
            setLocalMatrix(
                Matrix().apply {
                    setScale(scale, scale)
                    postTranslate((width - source.width * scale) / 2f, (height - source.height * scale) * fromTop)
                },
            )
        }
        canvas.drawRoundRect(0f, 0f, width, height, spec.radiusPx, spec.radiusPx, paint)

        if (spec.fadePx > 0) {
            val top = height - spec.fadePx * 1.5f
            val bottom = height - spec.fadePx * 0.25f
            paint.shader = LinearGradient(
                0f, top, 0f, bottom,
                intArrayOf(
                    ColorUtils.setAlphaComponent(surface, 0),
                    ColorUtils.setAlphaComponent(surface, 184),
                    surface,
                ),
                floatArrayOf(0f, 0.48f, 1f),
                Shader.TileMode.CLAMP,
            )
            // Only where the cover already is, so the corners stay clear.
            paint.xfermode = PorterDuffXfermode(PorterDuff.Mode.SRC_ATOP)
            canvas.drawRect(0f, 0f, width, height, paint)
        }
        return out
    }

    /**
     * The colour [cover] throws on the surface beside it, dark enough for white text. Null for
     * a cover that is all black or white.
     */
    fun glow(cover: Bitmap): Int? {
        val palette = Palette.from(cover).generate()
        val swatch = palette.vibrantSwatch ?: palette.darkVibrantSwatch ?: palette.dominantSwatch ?: return null
        val lab = DoubleArray(3)
        ColorUtils.colorToLAB(swatch.rgb, lab)
        return ColorUtils.LABToColor(minOf(lab[0], GLOW_MAX_LIGHTNESS), lab[1], lab[2])
    }

    /** Drops every remembered cover: the last widget has just been removed. */
    fun clear() {
        composites.evictAll()
        failures.clear()
    }

    /**
     * Whether this cover failed recently enough that it isn't worth asking for
     * again yet.
     *
     * The counterweight to not caching failures. A widget redraws on every play
     * and every pause as well as on every track change, so a cover that is not
     * merely slow but genuinely gone — a dead URL, a source that has moved its
     * images — would otherwise be re-fetched, twice over with the fallback, on
     * every tap of the play button. Long enough that a jammed play/pause finger
     * costs one attempt; short enough that walking back into Wi-Fi fixes the
     * widget on the next thing that happens rather than on the next restart.
     */
    private fun isCoolingOff(key: String?): Boolean {
        val failedAt = key?.let { failures[it] } ?: return false
        val since = SystemClock.elapsedRealtime() - failedAt
        // Also the way back out: a clock that has gone backwards (elapsedRealtime
        // does not, but a stale entry from before a process restart would read
        // that way) must not read as "failed in the future" and cool off forever.
        if (since in 0 until FAILURE_COOLDOWN_MS) return true
        failures.remove(key)
        return false
    }

    private suspend fun loadArtwork(context: Context, url: String?, longestSidePx: Int): Bitmap? {
        if (url.isNullOrBlank()) return null
        val px = artPxFor(longestSidePx)
        // Second choice, and only when the first misses: the size the media
        // session itself asked for. A widget wider than [NOTIFICATION_ART_PX]
        // lands on a rung above it, which is the right size to *draw* but not
        // one this track is guaranteed to already have on disk — so with no
        // network the correct size fails and the widget falls back to the
        // gradient while the notification, the player and the lock screen are
        // all showing the cover from cache. Asked for second rather than
        // first because on a phone it is an upscale, and one worth avoiding
        // whenever the better copy can actually be had.
        val fallbackPx = NOTIFICATION_ART_PX.takeIf { it != px }
        return load(context, url, px) ?: fallbackPx?.let { load(context, url, it) }
    }

    private suspend fun load(context: Context, url: String, px: Int): Bitmap? {
        val request = ImageRequest.Builder(context)
            // Through the app's own size ladder, so this shares a disk-cache
            // entry with the rows, cards, headers and player already drawing the
            // same cover instead of pulling a widget-sized copy of its own over
            // the wire. Local artwork (content://…/albumart/…) carries no size
            // hint and passes through untouched.
            .data(url.artworkAt(px) ?: url)
            .size(px)
            .apply {
                if (px == PLAYER_ART_PX) {
                    memoryCacheKeyExtra(PLAYER_ART_MEMORY_CACHE_KEY_EXTRA, px.toString())
                }
            }
            .allowHardware(false) // drawn into a software canvas
            .build()
        val result = runCatching { SingletonImageLoader.get(context).execute(request) }.getOrNull()
        return (result as? SuccessResult)?.image?.toBitmap()
    }

    /**
     * The smallest size in the app's existing artwork ladder that still covers a
     * widget this big.
     *
     * Deliberately not the widget's own pixel width. A size nothing else in the
     * app asks for is a cache entry nothing else in the app fills, so the widget
     * would fetch its own copy of every cover over the network; landing on one of
     * these means the artwork is usually already on disk — and for the playing
     * track, [NOTIFICATION_ART_PX] is the size the media session itself
     * requested, so it is certainly there. A 720px cover in an 860px-wide widget
     * is a 1.2× upscale that no one can see.
     *
     * [PLAYER_ART_PX] is on the ladder for exactly the same reason as the rest of
     * it, and it matters most at the top: a tablet-sized instance is wider than
     * every other rung, so without it the largest widgets were the ones certain
     * to fetch a size of their own. It is what the full player asks for, so a
     * widget that big now shares the player's copy instead.
     */
    private fun artPxFor(longestSidePx: Int): Int = when {
        longestSidePx <= ROW_ART_PX -> ROW_ART_PX
        longestSidePx <= CARD_ART_PX -> CARD_ART_PX
        longestSidePx <= NOTIFICATION_ART_PX -> NOTIFICATION_ART_PX
        longestSidePx <= HEADER_ART_PX -> HEADER_ART_PX
        else -> PLAYER_ART_PX
    }

    /**
     * Drawn covers. Most updates only swap a glyph, and drawing the identical picture again for
     * that would be wasted work. Holds the largest widget in both orientations.
     */
    private val composites = object : LruCache<String, Bitmap>(12 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = value.allocationByteCount
    }

    /** When each cover last failed to load. @see isCoolingOff */
    private val failures = ConcurrentHashMap<String, Long>()

    private const val GLOW_MAX_LIGHTNESS = 45.0

    /** @see isCoolingOff */
    private const val FAILURE_COOLDOWN_MS = 30_000L
}
