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
import com.wavly.music.playback.PlayerDeepLink
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt

/**
 * Editorial 4×3 Now Playing Poster widget: crisp full-bleed album photography fading
 * seamlessly into the cover's dominant color, slim progress bar with timestamps, and
 * full Shuffle / Prev / Play / Next / Heart bare controls.
 */
class MediaWidgetPoster : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val snapshot = MediaWidgetSnapshot.load(context)
        for (id in ids) {
            manager.push(id, views(context, snapshot, lastBg[id].alive()))
        }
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
                    manager.getAppWidgetIds(ComponentName(app, MediaWidgetPoster::class.java))
                }.getOrNull()
                if (ids == null || ids.isEmpty()) return@launch
                render(app, ids)
            }
        }

        internal fun refreshNow(context: Context) {
            val app = context.applicationContext
            val manager = runCatching { AppWidgetManager.getInstance(app) }.getOrNull() ?: return
            val ids = runCatching {
                manager.getAppWidgetIds(ComponentName(app, MediaWidgetPoster::class.java))
            }.getOrNull() ?: return
            if (ids.isEmpty()) return
            val snapshot = MediaWidgetSnapshot.load(app)
            val key = snapshot.artworkUrl
            val radiusPx = app.resources.getDimension(R.dimen.widget_corner_radius)
            for (id in ids) {
                val (w, h) = measure(app, manager, id)
                val bg = key?.let { MediaWidgetArt.peekPosterBackdrop(it, w, h, radiusPx) } ?: lastBg[id].alive()
                manager.push(id, views(app, snapshot, bg))
            }
        }

        private suspend fun render(context: Context, ids: IntArray) {
            val manager = runCatching { AppWidgetManager.getInstance(context) }.getOrNull() ?: return
            val snapshot = MediaWidgetSnapshot.load(context)
            val key = snapshot.artworkUrl
            val radiusPx = context.resources.getDimension(R.dimen.widget_corner_radius)
            for (id in ids) {
                val (w, h) = measure(context, manager, id)
                val cached = key?.let { MediaWidgetArt.peekPosterBackdrop(it, w, h, radiusPx) }
                if (cached == null) {
                    manager.push(id, views(context, snapshot, lastBg[id].alive()))
                }
                val bg = withTimeoutOrNull(RENDER_TIMEOUT_MS) {
                    cached ?: MediaWidgetArt.posterBackdrop(context, snapshot.artworkUrl, w, h, radiusPx, key)
                } ?: continue
                lastBg[id] = bg
                manager.push(id, views(context, snapshot, bg))
            }
        }

        private fun measure(context: Context, manager: AppWidgetManager, id: Int): Pair<Int, Int> {
            val options = runCatching { manager.getAppWidgetOptions(id) }.getOrNull()
            val landscape = context.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
            val outerW = options?.getInt(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH,
            )?.takeIf { it > 0 } ?: FALLBACK_WIDTH_DP
            val outerH = options?.getInt(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT else AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT,
            )?.takeIf { it > 0 } ?: FALLBACK_HEIGHT_DP
            val density = context.resources.displayMetrics.density
            val insetDp = context.resources.getDimension(R.dimen.widget_outer_inset) / density
            val rawW = (outerW - insetDp * 2f).coerceAtLeast(120f) * density
            val rawH = (outerH - insetDp * 2f).coerceAtLeast(140f) * density
            val longest = maxOf(rawW, rawH)
            val scale = if (longest > MAX_BITMAP_PX) MAX_BITMAP_PX / longest else 1f
            return (rawW * scale).roundToInt().coerceAtLeast(1) to (rawH * scale).roundToInt().coerceAtLeast(1)
        }

        private fun views(context: Context, snapshot: MediaWidgetSnapshot, bg: Bitmap?): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_media_poster)
            bg?.let {
                views.setImageViewBitmap(R.id.widget_poster_bg, it)
                views.setInt(R.id.widget_root, "setBackgroundResource", 0)
            }
            views.setTextViewText(
                R.id.widget_title,
                if (snapshot.hasTrack) snapshot.title else context.getString(R.string.widget_nothing_played),
            )
            views.setTextViewText(R.id.widget_artist, snapshot.artist)
            views.setViewVisibility(
                R.id.widget_artist,
                if (!snapshot.hasTrack || snapshot.artist.isBlank()) View.GONE else View.VISIBLE,
            )

            val hasDuration = snapshot.hasTrack && snapshot.durationMs > 0L
            val maxSec = if (hasDuration) (snapshot.durationMs / 1_000L).toInt().coerceAtLeast(1) else 100
            val posSec = if (hasDuration) (snapshot.positionMs / 1_000L).toInt().coerceIn(0, maxSec) else 0
            views.setProgressBar(R.id.widget_progress, maxSec, posSec, false)
            views.setViewVisibility(R.id.widget_progress_row, if (hasDuration) View.VISIBLE else View.GONE)
            if (hasDuration) {
                views.setTextViewText(R.id.widget_pos_text, formatClock(snapshot.positionMs))
                views.setTextViewText(R.id.widget_dur_text, formatClock(snapshot.durationMs))
            }

            views.setImageViewResource(
                R.id.widget_toggle,
                if (snapshot.isPlaying) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
            )
            views.setContentDescription(
                R.id.widget_toggle,
                context.getString(if (snapshot.isPlaying) R.string.widget_pause else R.string.widget_play),
            )
            views.setViewVisibility(R.id.widget_like, if (snapshot.canLike) View.VISIBLE else View.GONE)
            views.setImageViewResource(
                R.id.widget_like,
                if (snapshot.isLiked) R.drawable.ic_widget_heart_filled else R.drawable.ic_widget_heart,
            )
            views.setImageAlpha(R.id.widget_shuffle, if (snapshot.shuffleEnabled) ALPHA_ENABLED else ALPHA_MUTED)

            val open = openPlayer(context)
            views.setOnClickPendingIntent(R.id.widget_root, open)

            if (snapshot.hasTrack) {
                views.setImageAlpha(R.id.widget_toggle, ALPHA_ENABLED)
                views.setImageAlpha(R.id.widget_like, ALPHA_ENABLED)
                views.setImageAlpha(R.id.widget_previous, if (snapshot.hasPrevious) ALPHA_ENABLED else ALPHA_DISABLED)
                views.setImageAlpha(R.id.widget_next, if (snapshot.hasNext) ALPHA_ENABLED else ALPHA_DISABLED)
                for ((button, action) in ACTIONS) {
                    views.setOnClickPendingIntent(button, MediaWidgetActions.pendingIntent(context, action))
                }
            } else {
                for ((button, _) in ACTIONS) {
                    views.setImageAlpha(button, ALPHA_DISABLED)
                    views.setOnClickPendingIntent(button, open)
                }
            }
            return views
        }

        private fun formatClock(ms: Long): String {
            val totalSec = (ms / 1_000L).coerceAtLeast(0L)
            return String.format(Locale.US, "%d:%02d", totalSec / 60L, totalSec % 60L)
        }

        private fun Bitmap?.alive(): Bitmap? = this?.takeIf { !it.isRecycled }

        private fun RemoteViews.setImageAlpha(viewId: Int, alpha: Int) =
            setInt(viewId, "setImageAlpha", alpha)

        private fun openPlayer(context: Context): PendingIntent {
            val intent = Intent(context, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra(PlayerDeepLink.EXTRA_OPEN_PLAYER, true)
            return PendingIntent.getActivity(
                context,
                REQUEST_OPEN_PLAYER,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        private fun AppWidgetManager.push(id: Int, views: RemoteViews) {
            runCatching { updateAppWidget(id, views) }
        }

        private val ACTIONS = listOf(
            R.id.widget_shuffle to MediaWidgetActions.ACTION_SHUFFLE,
            R.id.widget_previous to MediaWidgetActions.ACTION_PREVIOUS,
            R.id.widget_toggle to MediaWidgetActions.ACTION_TOGGLE,
            R.id.widget_next to MediaWidgetActions.ACTION_NEXT,
            R.id.widget_like to MediaWidgetActions.ACTION_LIKE,
        )

        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        private val lastBg = ConcurrentHashMap<Int, Bitmap>()
        private const val FALLBACK_WIDTH_DP = 250
        private const val FALLBACK_HEIGHT_DP = 200
        private const val MAX_BITMAP_PX = 1_100f
        private const val RENDER_TIMEOUT_MS = 8_000L
        private const val ALPHA_ENABLED = 255
        private const val ALPHA_MUTED = 120
        private const val ALPHA_DISABLED = 95
        private const val REQUEST_OPEN_PLAYER = 0
    }
}
