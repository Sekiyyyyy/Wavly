package com.wavly.music.widget

import android.appwidget.AppWidgetManager
import android.content.Context
import android.graphics.Bitmap
import android.text.SpannableString
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.text.style.RelativeSizeSpan
import android.view.View
import android.widget.RemoteViews
import com.wavly.music.R
import com.wavly.music.data.stats.ListeningStats
import com.wavly.music.data.stats.RankedEntry
import com.wavly.music.data.stats.ReplayPeriod
import com.wavly.music.ui.replay.grouped
import kotlinx.coroutines.withTimeoutOrNull

/** 2×2: listening time this month, with the top artist and how often they were played. */
class MediaWidgetStats : WavlyWidget() {

    override suspend fun draw(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val summary = runCatching { ListeningStats.summary(ReplayPeriod.THIS_MONTH) }.getOrNull()
        val artist = summary?.artists?.firstOrNull()
        val artUrl = artist?.artworkUrl ?: summary?.songs?.firstOrNull()?.song?.thumbnailUrl
        val cover = MediaWidgetArt.Cover.square(ART_DP, context.resources.displayMetrics.density)
        val art = withTimeoutOrNull(COVER_TIMEOUT_MS) { MediaWidgetArt.cover(context, artUrl, cover) }
        for (id in ids) {
            val cell = cell(context, manager, id, fallback = WidgetCell(164f, 220f))
            manager.push(id, views(context, cell, summary?.totalMs ?: 0L, artist, art))
        }
    }

    private fun views(context: Context, cell: WidgetCell, totalMs: Long, artist: RankedEntry?, art: Bitmap?): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.widget_media_stats)
        val time = listeningTime(context, totalMs, twoLines = cell.widthDp < cell.heightDp * 1.5f)
        views.setTextViewText(R.id.widget_stats_time, time)
        // The text grows to fill the cell. Without this, "40m" alone would grow until it wrapped.
        views.setInt(R.id.widget_stats_time, "setMaxLines", time.count { it == '\n' } + 1)

        views.setViewVisibility(R.id.widget_stats_row, if (cell.heightDp >= ROW_MIN_HEIGHT_DP) View.VISIBLE else View.GONE)
        views.setTextViewText(R.id.widget_stats_artist, artist?.title ?: context.getString(R.string.widget_stats_empty))
        views.setViewVisibility(R.id.widget_stats_plays, if (artist == null) View.GONE else View.VISIBLE)
        if (artist != null) {
            views.setTextViewText(
                R.id.widget_stats_plays,
                context.resources.getQuantityString(R.plurals.replay_play_count, artist.plays, grouped(artist.plays.toLong())),
            )
        }
        views.setViewVisibility(R.id.widget_stats_art, if (art == null || cell.widthDp < ART_MIN_WIDTH_DP) View.GONE else View.VISIBLE)
        if (art != null) views.setImageViewBitmap(R.id.widget_stats_art, art)
        views.setOnClickPendingIntent(R.id.widget_root, openApp(context, REQUEST_OPEN_STATS))
        return views
    }

    /** "12h 40m", on two lines where the cell is not wide, with the units small next to the numbers. */
    private fun listeningTime(context: Context, ms: Long, twoLines: Boolean): CharSequence {
        val minutes = (ms / 60_000L).coerceAtLeast(0L)
        val text = if (minutes < 60L) {
            context.getString(R.string.minutes_short, minutes)
        } else {
            context.getString(R.string.hours_minutes_short, minutes / 60L, minutes % 60L)
                .let { if (twoLines) onTwoLines(it) else it }
        }
        return SpannableString(text).apply {
            for (unit in UNITS.findAll(text)) {
                val (start, end) = unit.range.first to unit.range.last + 1
                setSpan(RelativeSizeSpan(0.52f), start, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                setSpan(ForegroundColorSpan(UNIT_COLOR), start, end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
    }

    internal companion object {

        /** Breaks before the last number. Not every language puts a space there. */
        fun onTwoLines(time: String): String = time.replaceFirst(LAST_NUMBER, "\n")

        private val LAST_NUMBER = Regex("""\s*(?<!\d)(?=\d+\D*$)""")
        private val UNITS = Regex("""[^\d\n]+""")
        private const val UNIT_COLOR = 0xB8FFFFFF.toInt()
        private const val ART_DP = 42f

        /** Below this the picture would leave the artist no room for a name. */
        private const val ART_MIN_WIDTH_DP = 150f

        /** Below this the artist would squeeze the time to less than a readable size. */
        private const val ROW_MIN_HEIGHT_DP = 176f
        private const val REQUEST_OPEN_STATS = 20
    }
}
