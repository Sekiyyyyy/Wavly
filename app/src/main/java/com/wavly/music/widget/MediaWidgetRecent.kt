package com.wavly.music.widget

import android.appwidget.AppWidgetManager
import android.content.Context
import android.view.View
import android.widget.RemoteViews
import com.wavly.music.R
import com.wavly.music.data.WavlyAccountLibrary
import com.wavly.music.data.model.Song
import com.wavly.music.playback.LastPlayed
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.roundToInt

/** 4×2: the last four songs, the newest one large. Tapping one plays it. */
class MediaWidgetRecent : WavlyWidget() {

    override suspend fun draw(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val recent = recentSongs()
        for (id in ids) {
            val cell = cell(context, manager, id, fallback = WidgetCell(344f, 220f))
            // A short cell shows fewer songs rather than rows too thin to tap.
            val rows = ((cell.heightDp - 24f) / ROW_MIN_HEIGHT_DP).toInt().coerceIn(1, SLOTS.size - 1)
            val songs = recent.take(1 + rows)
            val covers = covers(context, cell, songs.size)
            // Covers first, then one push: every song moves a slot on each track change, and
            // showing the new order without its covers would blink.
            withTimeoutOrNull(COVER_TIMEOUT_MS) {
                coroutineScope {
                    songs.mapIndexed { i, song ->
                        async { MediaWidgetArt.cover(context, song.thumbnailUrl, covers[i]) }
                    }.awaitAll()
                }
            }
            manager.push(id, views(context, songs, covers))
        }
    }

    private fun recentSongs(): List<Song> {
        val fromAccount = runCatching { WavlyAccountLibrary.history.value }.getOrDefault(emptyList())
        val fromQueue = runCatching { LastPlayed.load()?.songs.orEmpty() }.getOrDefault(emptyList())
        return (fromAccount + fromQueue)
            .filter { it.videoId.isNotBlank() }
            .distinctBy { it.videoId }
            .take(SLOTS.size)
    }

    /** What each slot's cover measures, from the paddings and weights in `widget_media_recent`. */
    private fun covers(context: Context, cell: WidgetCell, count: Int): List<MediaWidgetArt.Cover> {
        val density = context.resources.displayMetrics.density
        val innerWidth = cell.widthDp - 24f
        val innerHeight = (cell.heightDp - 24f).coerceAtLeast(1f)
        val large = MediaWidgetArt.Cover(
            widthPx = ((if (count == 1) innerWidth else (innerWidth - 14f) * 0.44f) * density).roundToInt().coerceAtLeast(1),
            heightPx = (innerHeight * density).roundToInt(),
            radiusPx = MediaWidgetArt.Cover.MAX_RADIUS_DP * density,
            fadePx = ((13f + 35f * context.resources.configuration.fontScale) * density).roundToInt(),
        )
        val rows = (count - 1).coerceAtLeast(1)
        val small = MediaWidgetArt.Cover.square(minOf(50f, innerHeight / rows - 6f), density)
        return List(SLOTS.size) { if (it == 0) large else small }
    }

    private fun views(context: Context, songs: List<Song>, covers: List<MediaWidgetArt.Cover>): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_media_recent)
        views.setOnClickPendingIntent(R.id.widget_root, openApp(context, REQUEST_OPEN_HOME))
        views.setViewVisibility(R.id.widget_recent_empty, if (songs.isEmpty()) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.widget_recent_rows, if (songs.size > 1) View.VISIBLE else View.GONE)
        SLOTS.forEachIndexed { i, slot ->
            val song = songs.getOrNull(i)
            views.setViewVisibility(slot.root, if (song == null) View.GONE else View.VISIBLE)
            if (song == null) return@forEachIndexed
            views.setTextViewText(slot.title, song.title)
            views.setTextViewText(slot.artist, song.artist)
            val art = song.thumbnailUrl?.let { MediaWidgetArt.peek(it, covers[i]) }
            when {
                art != null -> views.setImageViewBitmap(slot.image, art)
                // The large slot has the placeholder as its background, where it is not stretched.
                i == 0 -> views.setImageViewResource(slot.image, 0)
                else -> views.setImageViewResource(slot.image, R.drawable.widget_art_placeholder)
            }
            views.setOnClickPendingIntent(slot.root, MediaWidgetActions.recentPendingIntent(context, i, song.videoId))
        }
        return views
    }

    private class Slot(val root: Int, val image: Int, val title: Int, val artist: Int)

    companion object {

        internal fun refresh(context: Context) = MediaWidgetRecent().redraw(context)

        private val SLOTS = listOf(
            Slot(R.id.recent_slot_0, R.id.recent_art_0, R.id.recent_title_0, R.id.recent_artist_0),
            Slot(R.id.recent_slot_1, R.id.recent_art_1, R.id.recent_title_1, R.id.recent_artist_1),
            Slot(R.id.recent_slot_2, R.id.recent_art_2, R.id.recent_title_2, R.id.recent_artist_2),
            Slot(R.id.recent_slot_3, R.id.recent_art_3, R.id.recent_title_3, R.id.recent_artist_3),
        )

        private const val ROW_MIN_HEIGHT_DP = 44f
        private const val REQUEST_OPEN_HOME = 10
    }
}
