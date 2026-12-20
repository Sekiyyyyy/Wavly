package com.wavly.music.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Bitmap
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import com.wavly.music.MainActivity
import com.wavly.music.R
import com.wavly.music.data.stats.ListeningStats
import com.wavly.music.data.stats.ReplayPeriod
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt

/**
 * 2×2 Replay Stats widget: real cross-device listening time, total plays, and your
 * top artist this month on a dominant-color card dyed from your top artist's artwork.
 */
class MediaWidgetStats : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        renderAsync(context, ids)
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        manager: AppWidgetManager,
        id: Int,
        newOptions: Bundle?,
    ) {
        renderAsync(context, intArrayOf(id))
    }

    override fun onDeleted(context: Context, ids: IntArray) {
        for (id in ids) lastBg.remove(id)
    }

    private fun renderAsync(context: Context, ids: IntArray) {
        val pending = goAsync()
        val app = context.applicationContext
        scope.launch {
            try {
                render(app, ids)
            } finally {
                runCatching { pending.finish() }
            }
        }
    }

    companion object {

        internal fun refresh(context: Context) {
            val app = context.applicationContext
            scope.launch {
                val manager = runCatching { AppWidgetManager.getInstance(app) }.getOrNull() ?: return@launch
                val ids = runCatching {
                    manager.getAppWidgetIds(ComponentName(app, MediaWidgetStats::class.java))
                }.getOrNull()
                if (ids == null || ids.isEmpty()) return@launch
                render(app, ids)
            }
        }

        private suspend fun render(context: Context, ids: IntArray) {
            val manager = runCatching { AppWidgetManager.getInstance(context) }.getOrNull() ?: return
            val summary = runCatching { ListeningStats.summary(ReplayPeriod.THIS_MONTH) }.getOrNull()
            val totalMs = summary?.totalMs ?: 0L
            val totalPlays = summary?.totalPlays ?: 0
            val topArtist = summary?.artists?.firstOrNull()
            val artUrl = topArtist?.artworkUrl ?: summary?.songs?.firstOrNull()?.song?.thumbnailUrl
            val artPx = context.resources.getDimensionPixelSize(R.dimen.widget_stats_art)
            val artRadius = context.resources.getDimension(R.dimen.widget_pill_art_radius)
            val cornerRadius = context.resources.getDimension(R.dimen.widget_corner_radius)
            val thumb = artUrl?.let { url ->
                withTimeoutOrNull(COVER_TIMEOUT_MS) {
                    MediaWidgetArt.roundedSquare(context, url, artPx, artRadius, url)
                }
            }
            for (id in ids) {
                val (w, h) = measure(context, manager, id)
                val bg = withTimeoutOrNull(COVER_TIMEOUT_MS) {
                    MediaWidgetArt.blurredCard(context, artUrl, w, h, cornerRadius, artUrl)
                } ?: lastBg[id]?.takeIf { !it.isRecycled }
                if (bg != null) lastBg[id] = bg
                manager.push(
                    id,
                    views(context, totalMs, totalPlays, topArtist?.title, thumb, bg),
                )
            }
        }

        private fun measure(context: Context, manager: AppWidgetManager, id: Int): Pair<Int, Int> {
            val options = runCatching { manager.getAppWidgetOptions(id) }.getOrNull()
            val landscape = context.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
            val outerW = options?.getInt(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH,
            )?.takeIf { it > 0 } ?: 110
            val outerH = options?.getInt(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT else AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT,
            )?.takeIf { it > 0 } ?: 110
            val density = context.resources.displayMetrics.density
            val insetDp = context.resources.getDimension(R.dimen.widget_outer_inset) / density
            return ((outerW - insetDp * 2f).coerceAtLeast(80f) * density).roundToInt() to
                ((outerH - insetDp * 2f).coerceAtLeast(80f) * density).roundToInt()
        }

        private fun views(
            context: Context,
            totalMs: Long,
            totalPlays: Int,
            topArtist: String?,
            thumb: Bitmap?,
            bg: Bitmap?,
        ): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_media_stats)
            bg?.let {
                views.setImageViewBitmap(R.id.widget_stats_bg, it)
                views.setInt(R.id.widget_stats_root, "setBackgroundResource", 0)
            }
            if (thumb != null) {
                views.setImageViewBitmap(R.id.widget_stats_art, thumb)
                views.setInt(R.id.widget_stats_art, "setBackgroundResource", 0)
            } else {
                views.setViewVisibility(R.id.widget_stats_art, View.GONE)
            }
            views.setTextViewText(R.id.widget_stats_time, formatTime(totalMs))
            views.setTextViewText(
                R.id.widget_stats_plays,
                if (totalPlays > 0) "$totalPlays plays" else context.getString(R.string.widget_stats_empty),
            )
            views.setTextViewText(R.id.widget_stats_artist, topArtist.orEmpty())
            views.setViewVisibility(R.id.widget_stats_artist, if (topArtist.isNullOrBlank()) View.GONE else View.VISIBLE)

            val open = PendingIntent.getActivity(
                context,
                REQUEST_OPEN_STATS,
                Intent(context, MainActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            views.setOnClickPendingIntent(R.id.widget_stats_root, open)
            return views
        }

        private fun formatTime(ms: Long): String {
            val totalMin = (ms / 60_000L).coerceAtLeast(0L)
            if (totalMin < 60L) return "${totalMin}m"
            val h = totalMin / 60L
            val m = totalMin % 60L
            return if (m > 0L) "${h}h ${m}m" else "${h}h"
        }

        private fun AppWidgetManager.push(id: Int, views: RemoteViews) {
            runCatching { updateAppWidget(id, views) }
        }

        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        private val lastBg = ConcurrentHashMap<Int, Bitmap>()
        private const val COVER_TIMEOUT_MS = 4_000L
        private const val REQUEST_OPEN_STATS = 20
    }
}
