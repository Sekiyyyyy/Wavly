package com.wavly.music.widget

import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Color
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.LayoutRes
import androidx.core.content.ContextCompat
import com.wavly.music.R
import kotlinx.coroutines.withTimeoutOrNull
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt

/**
 * The now-playing widgets. All of them draw the same state onto the same Obsidian surface; only
 * the layout differs, and it follows the size the launcher gives the widget ([WidgetLayout])
 * rather than the entry it was picked from.
 */
abstract class MediaWidget internal constructor(
    /** Used until the launcher reports a real size. */
    private val fallback: WidgetCell,
    private val poster: Boolean = false,
) : WavlyWidget() {

    override fun onDeleted(context: Context, ids: IntArray) {
        for (id in ids) lastArt.remove(id)
    }

    override fun onDisabled(context: Context) = MediaWidgetArt.clear()

    override suspend fun draw(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val url = MediaWidgetSnapshot.load(context).artworkUrl
        for (id in ids) {
            val sizes = sizes(context, manager, id)
            show(context, manager, id, sizes)
            if (url == null || sizes.all { MediaWidgetArt.peek(url, it.cover) != null }) continue
            withTimeoutOrNull(COVER_TIMEOUT_MS) {
                for (size in sizes) MediaWidgetArt.cover(context, url, size.cover)
            }
            show(context, manager, id, sizes, settledUrl = url)
        }
    }

    /**
     * Pushes the current state with whatever cover is already drawn. Always reads the snapshot
     * itself, so a tap that lands while a cover is loading is not undone when the load ends.
     *
     * Until the cover at [settledUrl] has been tried, the previous one stays up instead of
     * blinking to the placeholder.
     *
     * One at a time: play and pause each start several redraws at once, and one that read the
     * older state must not reach the launcher last.
     */
    private fun show(
        context: Context,
        manager: AppWidgetManager,
        id: Int,
        sizes: List<Size>,
        settledUrl: String? = null,
    ) = synchronized(drawLock) {
        val snapshot = MediaWidgetSnapshot.load(context)
        val url = snapshot.artworkUrl
        val views = sizes.map { size ->
            val art = url?.let {
                MediaWidgetArt.peek(it, size.cover)
                    ?: lastArt[id]?.takeIf { last -> url != settledUrl && last.layout == size.layout }?.bitmap
            }
            if (size === sizes.last()) {
                if (art != null) lastArt[id] = Drawn(size.layout, art) else lastArt.remove(id)
            }
            views(context, snapshot, size, art)
        }
        manager.push(id, if (views.size == 2) RemoteViews(views[0], views[1]) else views[0])
    }

    private fun views(context: Context, snapshot: MediaWidgetSnapshot, size: Size, art: Bitmap?): RemoteViews {
        // Not every layout has every view. RemoteViews skips an id it cannot find.
        val views = RemoteViews(context.packageName, size.layout.res)
        val fullBleed = size.cover.fadePx > 0
        when {
            art != null -> views.setImageViewBitmap(R.id.widget_art, art)
            fullBleed -> views.setImageViewResource(R.id.widget_art, 0)
            else -> views.setImageViewResource(R.id.widget_art, R.drawable.widget_art_placeholder)
        }
        // A cover to the edge brings its own rounded corners; the surface under it would show as a rim.
        views.setInt(
            R.id.widget_root,
            "setBackgroundResource",
            if (fullBleed && art != null) 0 else R.drawable.widget_surface,
        )

        views.setTextViewText(
            R.id.widget_title,
            if (snapshot.hasTrack) snapshot.title else context.getString(R.string.widget_nothing_played),
        )
        views.setTextViewText(R.id.widget_artist, snapshot.artist)
        views.visible(R.id.widget_artist, snapshot.hasTrack && snapshot.artist.isNotBlank())

        val seconds = (snapshot.durationMs / 1_000L).toInt()
        views.visible(R.id.widget_progress_row, snapshot.hasTrack && seconds > 0)
        views.setProgressBar(R.id.widget_progress, seconds, (snapshot.positionMs / 1_000L).toInt(), false)
        views.setTextViewText(R.id.widget_pos_text, clock(snapshot.positionMs))
        views.setTextViewText(R.id.widget_dur_text, clock(snapshot.durationMs))

        // Play is the first of the two and pause the second. The flipper fades from one to the other.
        views.setDisplayedChild(R.id.widget_toggle, if (snapshot.isPlaying) 1 else 0)
        views.setContentDescription(
            R.id.widget_toggle,
            context.getString(if (snapshot.isPlaying) R.string.widget_pause else R.string.widget_play),
        )
        views.setImageViewResource(
            R.id.widget_like,
            if (snapshot.isLiked) R.drawable.ic_widget_heart_filled else R.drawable.ic_widget_heart,
        )
        views.setContentDescription(
            R.id.widget_like,
            context.getString(if (snapshot.isLiked) R.string.remove_from_liked else R.string.like),
        )
        views.setContentDescription(
            R.id.widget_shuffle,
            context.getString(if (snapshot.shuffleEnabled) R.string.shuffle_on else R.string.shuffle_off),
        )

        val accent = ContextCompat.getColor(context, R.color.widget_accent)
        views.glyph(R.id.widget_previous, if (snapshot.hasPrevious) ALPHA_ON else ALPHA_DISABLED)
        views.glyph(R.id.widget_next, if (snapshot.hasNext) ALPHA_ON else ALPHA_DISABLED)
        if (snapshot.shuffleEnabled) {
            views.glyph(R.id.widget_shuffle, ALPHA_ON, accent)
        } else {
            views.glyph(R.id.widget_shuffle, if (snapshot.hasTrack) ALPHA_OFF else ALPHA_DISABLED)
        }
        views.glyph(R.id.widget_like, if (snapshot.isLiked) ALPHA_ON else ALPHA_OFF, if (snapshot.isLiked) accent else Color.WHITE)
        // Invisible rather than gone: the play button stays in the middle.
        views.setViewVisibility(R.id.widget_like, if (snapshot.canLike) View.VISIBLE else View.INVISIBLE)

        // Covers that fill the widget bring their colour in the bitmap.
        val glow = if (fullBleed) null else art?.let(MediaWidgetArt::glow)
        views.visible(R.id.widget_glow, glow != null)
        if (glow != null) views.setInt(R.id.widget_glow, "setColorFilter", glow)

        // Narrow single rows keep play and next, then previous, then shuffle.
        if (size.layout == WidgetLayout.PILL || size.layout == WidgetLayout.ROW) {
            views.visible(R.id.widget_previous, size.widthDp >= if (size.layout == WidgetLayout.PILL) 256f else 300f)
            views.visible(R.id.widget_shuffle, size.widthDp >= 300f)
        }

        val open = openApp(context, REQUEST_OPEN_PLAYER, player = true)
        views.setOnClickPendingIntent(R.id.widget_root, open)
        for ((button, action) in BUTTONS) {
            views.setOnClickPendingIntent(
                button,
                if (snapshot.hasTrack) MediaWidgetActions.pendingIntent(context, action) else open,
            )
        }
        return views
    }

    private fun RemoteViews.visible(id: Int, visible: Boolean) =
        setViewVisibility(id, if (visible) View.VISIBLE else View.GONE)

    private fun RemoteViews.glyph(id: Int, alpha: Int, color: Int = Color.WHITE) {
        setInt(id, "setColorFilter", color)
        setInt(id, "setImageAlpha", alpha)
    }

    private fun clock(ms: Long): String {
        val seconds = ms / 1_000L
        return String.format(Locale.US, "%d:%02d", seconds / 60L, seconds % 60L)
    }

    private class Size(val layout: WidgetLayout, val widthDp: Float, val cover: MediaWidgetArt.Cover)

    /**
     * One size, or landscape then portrait on tablets and unfolded phones: their home screens
     * rotate, and a launcher swaps to the matching views by itself without asking for new ones.
     */
    private fun sizes(context: Context, manager: AppWidgetManager, id: Int): List<Size> {
        val rotates = context.resources.configuration.smallestScreenWidthDp >= TABLET_MIN_DP
        if (!rotates) return listOf(size(context, cell(context, manager, id, fallback)))
        return listOf(true, false).map { size(context, cell(context, manager, id, fallback, landscape = it)) }
    }

    private fun size(context: Context, cell: WidgetCell): Size {
        val (w, h) = cell.widthDp to cell.heightDp
        val config: Configuration = context.resources.configuration
        val density = context.resources.displayMetrics.density
        val layout = WidgetLayout.of(w, h, config.fontScale, poster)
        // How far up from the bottom the text and controls reach, so the fade always covers them.
        val contentDp = when (layout) {
            WidgetLayout.COMPACT -> 68f + 36f * config.fontScale
            WidgetLayout.POSTER -> 100f + 66f * config.fontScale
            else -> 0f
        }
        val cover = if (contentDp > 0f) {
            val scale = minOf(density, MAX_BITMAP_PX / maxOf(w, h))
            MediaWidgetArt.Cover(
                widthPx = (w * scale).roundToInt(),
                heightPx = (h * scale).roundToInt(),
                radiusPx = context.resources.getDimension(R.dimen.widget_corner_radius) / density * scale,
                fadePx = (contentDp * scale).roundToInt(),
            )
        } else {
            MediaWidgetArt.Cover.square(layout.coverDp(w, h), density)
        }
        return Size(layout, w, cover)
    }

    private class Drawn(val layout: WidgetLayout, val bitmap: Bitmap)

    companion object {

        /** Redraws every widget for the current playback state, loading the cover if needed. */
        fun refresh(context: Context) {
            for (widget in NOW_PLAYING) widget.redraw(context)
            MediaWidgetRecent.refresh(context)
            MediaWidgetStats().redraw(context)
        }

        /** Redraws the now-playing widgets before returning, with covers that are already drawn. */
        fun refreshNow(context: Context) {
            val app = context.applicationContext
            val manager = runCatching { AppWidgetManager.getInstance(app) }.getOrNull() ?: return
            for (widget in NOW_PLAYING) {
                for (id in widget.placed(app, manager)) widget.show(app, manager, id, widget.sizes(app, manager, id))
            }
        }

        /** Lazy, because the subclasses cannot be initialised while this class still is. */
        private val NOW_PLAYING by lazy {
            listOf(MediaWidgetSquare(), MediaWidgetWide(), MediaWidgetPill(), MediaWidgetPoster())
        }

        private val BUTTONS = listOf(
            R.id.widget_shuffle to MediaWidgetActions.ACTION_SHUFFLE,
            R.id.widget_previous to MediaWidgetActions.ACTION_PREVIOUS,
            R.id.widget_toggle to MediaWidgetActions.ACTION_TOGGLE,
            R.id.widget_next to MediaWidgetActions.ACTION_NEXT,
            R.id.widget_like to MediaWidgetActions.ACTION_LIKE,
        )

        /** The cover each widget is showing, kept up while the next one loads. */
        private val lastArt = ConcurrentHashMap<Int, Drawn>()

        private val drawLock = Any()

        private const val TABLET_MIN_DP = 600
        private const val MAX_BITMAP_PX = 1_200f
        private const val ALPHA_ON = 255
        private const val ALPHA_OFF = 150
        private const val ALPHA_DISABLED = 80
        private const val REQUEST_OPEN_PLAYER = 0
    }
}

/** The layout a now-playing widget gets for the size it has. */
internal enum class WidgetLayout(@LayoutRes val res: Int) {
    ROW(R.layout.widget_media_row),
    PILL(R.layout.widget_media_pill),
    WIDE(R.layout.widget_media_wide),
    COMPACT(R.layout.widget_media_compact),
    POSTER(R.layout.widget_media_poster);

    /** Side of the square cover: the height left beside or above the controls, capped so the text keeps its room. */
    fun coverDp(widthDp: Float, heightDp: Float): Float = when (this) {
        ROW -> minOf(heightDp - 16f, widthDp * 0.2f)
        PILL -> minOf(heightDp - 20f, widthDp * 0.3f)
        WIDE -> minOf(heightDp - 94f, widthDp * 0.42f)
        COMPACT, POSTER -> 0f
    }.coerceAtLeast(0f)

    companion object {
        /** The cut-offs are the heights each layout's own controls, text and padding add up to. */
        fun of(widthDp: Float, heightDp: Float, fontScale: Float, poster: Boolean): WidgetLayout = when {
            widthDp < 215f && widthDp < heightDp * 1.5f -> COMPACT
            heightDp < 60f + 36f * fontScale -> ROW
            poster && heightDp >= 100f + 90f * fontScale -> POSTER
            heightDp < 172f -> PILL
            else -> WIDE
        }
    }
}

/** 2×2. */
class MediaWidgetSquare : MediaWidget(WidgetCell(164f, 220f))

/** 4×2. */
class MediaWidgetWide : MediaWidget(WidgetCell(344f, 220f))

/** 4×1. */
class MediaWidgetPill : MediaWidget(WidgetCell(344f, 102f))

/** 4×3. */
class MediaWidgetPoster : MediaWidget(WidgetCell(344f, 338f), poster = true)
