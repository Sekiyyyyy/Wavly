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
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.roundToInt

/**
 * The 4×1 Now Playing bar widget: dominant album-color surface matching Wavly's MiniPlayer
 * (48dp cover, roomy Title + Artist, Play/Pause + Next).
 */
class MediaWidgetPill : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val snapshot = MediaWidgetSnapshot.load(context)
        for (id in ids) {
            manager.push(id, views(context, snapshot, lastThumb.alive(), lastBody[id].alive()))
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
        for (id in ids) lastBody.remove(id)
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
                    manager.getAppWidgetIds(ComponentName(app, MediaWidgetPill::class.java))
                }.getOrNull()
                if (ids == null || ids.isEmpty()) return@launch
                render(app, ids)
            }
        }

        internal fun refreshNow(context: Context) {
            val app = context.applicationContext
            val manager = runCatching { AppWidgetManager.getInstance(app) }.getOrNull() ?: return
            val ids = runCatching {
                manager.getAppWidgetIds(ComponentName(app, MediaWidgetPill::class.java))
            }.getOrNull() ?: return
            if (ids.isEmpty()) return
            val snapshot = MediaWidgetSnapshot.load(app)
            val key = snapshot.artworkUrl
            val resources = app.resources
            val artPx = resources.getDimensionPixelSize(R.dimen.widget_pill_art)
            val artRadius = resources.getDimension(R.dimen.widget_pill_art_radius)
            val heightPx = resources.getDimensionPixelSize(R.dimen.widget_pill_height)
            val cornerRadius = resources.getDimension(R.dimen.widget_corner_radius)
            for (id in ids) {
                val widthPx = widthPx(app, manager, id)
                val thumb = key?.let { MediaWidgetArt.peekRoundedSquare(it, artPx, artRadius) }
                    ?: lastThumb.alive()
                val body = key?.let { MediaWidgetArt.peekBlurredCard(it, widthPx, heightPx, cornerRadius) }
                    ?: lastBody[id].alive()
                manager.push(id, views(app, snapshot, thumb, body))
            }
        }

        private suspend fun render(context: Context, ids: IntArray) {
            val manager = runCatching { AppWidgetManager.getInstance(context) }.getOrNull() ?: return
            val snapshot = MediaWidgetSnapshot.load(context)
            val key = snapshot.artworkUrl
            val resources = context.resources
            val artPx = resources.getDimensionPixelSize(R.dimen.widget_pill_art)
            val artRadius = resources.getDimension(R.dimen.widget_pill_art_radius)
            val heightPx = resources.getDimensionPixelSize(R.dimen.widget_pill_height)
            val cornerRadius = resources.getDimension(R.dimen.widget_corner_radius)
            for (id in ids) {
                val widthPx = widthPx(context, manager, id)
                val cachedThumb = key?.let { MediaWidgetArt.peekRoundedSquare(it, artPx, artRadius) }
                val cachedBody = key?.let { MediaWidgetArt.peekBlurredCard(it, widthPx, heightPx, cornerRadius) }
                if (cachedThumb == null || cachedBody == null) {
                    manager.push(
                        id,
                        views(
                            context,
                            snapshot,
                            cachedThumb ?: lastThumb.alive(),
                            cachedBody ?: lastBody[id].alive(),
                        ),
                    )
                }
                val drawn = withTimeoutOrNull(RENDER_TIMEOUT_MS) {
                    val thumb = cachedThumb ?: key?.let {
                        MediaWidgetArt.roundedSquare(context, snapshot.artworkUrl, artPx, artRadius, it)
                    }
                    val body = cachedBody ?: MediaWidgetArt.blurredCard(
                        context = context,
                        artworkUrl = snapshot.artworkUrl,
                        widthPx = widthPx,
                        heightPx = heightPx,
                        radiusPx = cornerRadius,
                        key = key,
                    )
                    thumb to body
                } ?: continue
                val (thumb, body) = drawn
                lastThumb = thumb
                lastBody[id] = body
                manager.push(id, views(context, snapshot, thumb, body))
            }
        }

        private fun widthPx(context: Context, manager: AppWidgetManager, id: Int): Int {
            val options = runCatching { manager.getAppWidgetOptions(id) }.getOrNull()
            val landscape =
                context.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
            val outerWidthDp = options?.getInt(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH,
            )?.takeIf { it > 0 } ?: FALLBACK_WIDTH_DP
            val density = context.resources.displayMetrics.density
            val insetDp = context.resources.getDimension(R.dimen.widget_outer_inset) / density
            val widthDp = (outerWidthDp - insetDp * 2f).coerceAtLeast(120f)
            return (widthDp * density).roundToInt().coerceIn(1, MAX_WIDTH_PX)
        }

        private fun views(
            context: Context,
            snapshot: MediaWidgetSnapshot,
            thumb: Bitmap?,
            body: Bitmap?,
        ): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_media_pill)
            if (thumb != null) {
                views.setImageViewBitmap(R.id.widget_art, thumb)
                views.setInt(R.id.widget_art, "setBackgroundResource", 0)
            } else {
                views.setImageViewResource(R.id.widget_art, R.drawable.widget_pill_art_placeholder)
            }
            body?.let {
                views.setImageViewBitmap(R.id.widget_pill_bg, it)
                views.setInt(R.id.widget_pill, "setBackgroundResource", 0)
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

            views.setImageViewResource(
                R.id.widget_toggle,
                if (snapshot.isPlaying) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
            )
            views.setContentDescription(
                R.id.widget_toggle,
                context.getString(if (snapshot.isPlaying) R.string.widget_pause else R.string.widget_play),
            )

            val open = openPlayer(context)
            views.setOnClickPendingIntent(R.id.widget_pill, open)

            if (snapshot.hasTrack) {
                views.setImageAlpha(R.id.widget_toggle, ALPHA_ENABLED)
                views.setImageAlpha(
                    R.id.widget_previous,
                    if (snapshot.hasPrevious) ALPHA_ENABLED else ALPHA_DISABLED,
                )
                views.setImageAlpha(
                    R.id.widget_next,
                    if (snapshot.hasNext) ALPHA_ENABLED else ALPHA_DISABLED,
                )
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
            R.id.widget_previous to MediaWidgetActions.ACTION_PREVIOUS,
            R.id.widget_toggle to MediaWidgetActions.ACTION_TOGGLE,
            R.id.widget_next to MediaWidgetActions.ACTION_NEXT,
        )

        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

        @Volatile
        private var lastThumb: Bitmap? = null
        private val lastBody = ConcurrentHashMap<Int, Bitmap>()
        private const val FALLBACK_WIDTH_DP = 250
        private const val MAX_WIDTH_PX = 1_600
        private const val RENDER_TIMEOUT_MS = 8_000L
        private const val ALPHA_ENABLED = 255
        private const val ALPHA_DISABLED = 95
        private const val REQUEST_OPEN_PLAYER = 0
    }
}
