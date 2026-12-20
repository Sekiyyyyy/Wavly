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
import android.os.SystemClock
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
 * Home-screen widgets for Wavly (2×2 full-bleed cover card & 4×2 album-matched player).
 */
abstract class MediaWidget : AppWidgetProvider() {

    protected abstract val fallbackWidthDp: Int

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val snapshot = MediaWidgetSnapshot.load(context)
        for (id in ids) {
            val size = measure(context, manager, id, fallbackWidthDp)
            manager.push(id, views(context, snapshot, size, lastArt[id].alive(), lastCardBg[id].alive()))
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
        for (id in ids) {
            lastArt.remove(id)
            lastCardBg.remove(id)
        }
    }

    override fun onDisabled(context: Context) {
        MediaWidgetArt.clear()
        lastArt.clear()
        lastCardBg.clear()
    }

    private fun renderAsync(context: Context, ids: IntArray) {
        val pending = goAsync()
        val app = context.applicationContext
        val fallback = fallbackWidthDp
        scope.launch {
            try {
                render(app, ids, fallback, SystemClock.elapsedRealtime() + BROADCAST_BUDGET_MS)
            } finally {
                runCatching { pending.finish() }
            }
        }
    }

    companion object {

        const val WIDE_LAYOUT_MIN_DP = 215

        fun refresh(context: Context) {
            val app = context.applicationContext
            MediaWidgetPill.refresh(app)
            MediaWidgetPoster.refresh(app)
            MediaWidgetRecent.refresh(app)
            MediaWidgetStats.refresh(app)
            scope.launch {
                val manager = runCatching { AppWidgetManager.getInstance(app) }.getOrNull() ?: return@launch
                for ((provider, fallbackWidthDp) in PROVIDERS) {
                    val ids = runCatching {
                        manager.getAppWidgetIds(ComponentName(app, provider))
                    }.getOrNull()
                    if (ids == null || ids.isEmpty()) continue
                    render(app, ids, fallbackWidthDp, deadline = null)
                }
            }
        }

        fun refreshNow(context: Context) {
            val app = context.applicationContext
            val manager = runCatching { AppWidgetManager.getInstance(app) }.getOrNull() ?: return
            val snapshot = MediaWidgetSnapshot.load(app)
            val key = snapshot.artworkUrl
            for ((provider, fallbackWidthDp) in PROVIDERS) {
                val ids = runCatching {
                    manager.getAppWidgetIds(ComponentName(app, provider))
                }.getOrNull() ?: continue
                for (id in ids) {
                    val size = measure(app, manager, id, fallbackWidthDp)
                    val art = if (size.wide) {
                        key?.let { MediaWidgetArt.peekRoundedSquare(it, size.wideArtPx, size.wideArtRadiusPx) }
                            ?: lastArt[id].alive()
                    } else {
                        MediaWidgetArt.peek(key ?: KEY_NO_ARTWORK, size.widthPx, size.heightPx, size.bandPx)
                            ?: lastArt[id].alive()
                    }
                    val bg = if (size.wide) {
                        key?.let { MediaWidgetArt.peekBlurredCard(it, size.widthPx, size.heightPx, size.cornerRadiusPx) }
                            ?: lastCardBg[id].alive()
                    } else null
                    manager.push(id, views(app, snapshot, size, art, bg))
                }
            }
            MediaWidgetPill.refreshNow(app)
            MediaWidgetPoster.refreshNow(app)
        }

        private suspend fun render(
            context: Context,
            ids: IntArray,
            fallbackWidthDp: Int,
            deadline: Long?,
        ) {
            val manager = runCatching { AppWidgetManager.getInstance(context) }.getOrNull() ?: return
            val snapshot = MediaWidgetSnapshot.load(context)
            val key = snapshot.artworkUrl ?: KEY_NO_ARTWORK
            for (id in ids) {
                val budget = when (deadline) {
                    null -> RENDER_TIMEOUT_MS
                    else -> minOf(RENDER_TIMEOUT_MS, deadline - SystemClock.elapsedRealtime())
                }
                if (budget <= 0L) return
                withTimeoutOrNull(budget) { render(context, manager, id, snapshot, key, fallbackWidthDp) }
            }
        }

        private suspend fun render(
            context: Context,
            manager: AppWidgetManager,
            id: Int,
            snapshot: MediaWidgetSnapshot,
            key: String,
            fallbackWidthDp: Int,
        ) {
            val size = measure(context, manager, id, fallbackWidthDp)
            if (size.wide) {
                val urlKey = snapshot.artworkUrl
                val cachedThumb = urlKey?.let {
                    MediaWidgetArt.peekRoundedSquare(it, size.wideArtPx, size.wideArtRadiusPx)
                }
                val cachedBg = urlKey?.let {
                    MediaWidgetArt.peekBlurredCard(it, size.widthPx, size.heightPx, size.cornerRadiusPx)
                }
                if (cachedThumb == null || cachedBg == null) {
                    manager.push(
                        id,
                        views(
                            context,
                            snapshot,
                            size,
                            cachedThumb ?: lastArt[id].alive(),
                            cachedBg ?: lastCardBg[id].alive(),
                        ),
                    )
                }
                val thumb = cachedThumb ?: urlKey?.let {
                    MediaWidgetArt.roundedSquare(context, snapshot.artworkUrl, size.wideArtPx, size.wideArtRadiusPx, it)
                }
                val bg = cachedBg ?: MediaWidgetArt.blurredCard(
                    context = context,
                    artworkUrl = snapshot.artworkUrl,
                    widthPx = size.widthPx,
                    heightPx = size.heightPx,
                    radiusPx = size.cornerRadiusPx,
                    key = urlKey,
                )
                if (thumb != null) lastArt[id] = thumb else lastArt.remove(id)
                lastCardBg[id] = bg
                manager.push(id, views(context, snapshot, size, thumb, bg))
            } else {
                val cached = MediaWidgetArt.peek(key, size.widthPx, size.heightPx, size.bandPx)
                if (cached == null) {
                    manager.push(id, views(context, snapshot, size, lastArt[id].alive(), null))
                }
                val art = cached ?: MediaWidgetArt.render(
                    context = context,
                    artworkUrl = snapshot.artworkUrl,
                    widthPx = size.widthPx,
                    heightPx = size.heightPx,
                    bandPx = size.bandPx,
                    key = key,
                    cornerRadiusPx = size.cornerRadiusPx,
                )
                lastArt[id] = art
                lastCardBg.remove(id)
                manager.push(id, views(context, snapshot, size, art, null))
            }
        }

        private fun views(
            context: Context,
            snapshot: MediaWidgetSnapshot,
            size: WidgetSize,
            art: Bitmap?,
            cardBg: Bitmap?,
        ): RemoteViews {
            val layout =
                if (size.wide) R.layout.widget_media_wide else R.layout.widget_media_compact
            val views = RemoteViews(context.packageName, layout)

            if (size.wide) {
                cardBg?.let {
                    views.setImageViewBitmap(R.id.widget_card_bg, it)
                    views.setInt(R.id.widget_root, "setBackgroundResource", 0)
                }
                if (art != null) {
                    views.setImageViewBitmap(R.id.widget_art, art)
                    views.setInt(R.id.widget_art, "setBackgroundResource", 0)
                } else {
                    views.setImageViewResource(R.id.widget_art, R.drawable.widget_wide_art_placeholder)
                }
            } else {
                art?.let { views.setImageViewBitmap(R.id.widget_art, it) }
            }

            views.setTextViewText(
                R.id.widget_title,
                if (snapshot.hasTrack) snapshot.title else context.getString(R.string.widget_nothing_played),
            )
            if (size.wide) {
                views.setTextViewText(R.id.widget_artist, snapshot.artist)
                views.setViewVisibility(
                    R.id.widget_artist,
                    if (!snapshot.hasTrack || snapshot.artist.isBlank()) View.GONE else View.VISIBLE,
                )
            }

            views.setImageViewResource(
                R.id.widget_toggle,
                if (snapshot.isPlaying) R.drawable.ic_widget_pause else R.drawable.ic_widget_play,
            )
            views.setContentDescription(
                R.id.widget_toggle,
                context.getString(if (snapshot.isPlaying) R.string.widget_pause else R.string.widget_play),
            )

            if (size.wide) {
                views.setViewVisibility(R.id.widget_like, if (snapshot.canLike) View.VISIBLE else View.GONE)
                views.setImageViewResource(
                    R.id.widget_like,
                    if (snapshot.isLiked) R.drawable.ic_widget_heart_filled else R.drawable.ic_widget_heart,
                )
                views.setContentDescription(
                    R.id.widget_like,
                    context.getString(if (snapshot.isLiked) R.string.remove_from_liked else R.string.like),
                )
                views.setImageAlpha(R.id.widget_shuffle, if (snapshot.shuffleEnabled) ALPHA_ENABLED else ALPHA_MUTED)
                views.setContentDescription(
                    R.id.widget_shuffle,
                    context.getString(if (snapshot.shuffleEnabled) R.string.shuffle_on else R.string.shuffle_off),
                )
            }

            val open = openPlayer(context)
            views.setOnClickPendingIntent(R.id.widget_root, open)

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
                views.setOnClickPendingIntent(
                    R.id.widget_toggle,
                    MediaWidgetActions.pendingIntent(context, MediaWidgetActions.ACTION_TOGGLE),
                )
                views.setOnClickPendingIntent(
                    R.id.widget_previous,
                    MediaWidgetActions.pendingIntent(context, MediaWidgetActions.ACTION_PREVIOUS),
                )
                views.setOnClickPendingIntent(
                    R.id.widget_next,
                    MediaWidgetActions.pendingIntent(context, MediaWidgetActions.ACTION_NEXT),
                )
                if (size.wide) {
                    views.setImageAlpha(R.id.widget_like, ALPHA_ENABLED)
                    views.setOnClickPendingIntent(
                        R.id.widget_like,
                        MediaWidgetActions.pendingIntent(context, MediaWidgetActions.ACTION_LIKE),
                    )
                    views.setOnClickPendingIntent(
                        R.id.widget_shuffle,
                        MediaWidgetActions.pendingIntent(context, MediaWidgetActions.ACTION_SHUFFLE),
                    )
                }
            } else {
                views.setImageAlpha(R.id.widget_toggle, ALPHA_DISABLED)
                views.setImageAlpha(R.id.widget_previous, ALPHA_DISABLED)
                views.setImageAlpha(R.id.widget_next, ALPHA_DISABLED)
                views.setOnClickPendingIntent(R.id.widget_toggle, open)
                views.setOnClickPendingIntent(R.id.widget_previous, open)
                views.setOnClickPendingIntent(R.id.widget_next, open)
                if (size.wide) {
                    views.setImageAlpha(R.id.widget_like, ALPHA_DISABLED)
                    views.setImageAlpha(R.id.widget_shuffle, ALPHA_DISABLED)
                    views.setOnClickPendingIntent(R.id.widget_like, open)
                    views.setOnClickPendingIntent(R.id.widget_shuffle, open)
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

        private class WidgetSize(
            val wide: Boolean,
            val widthPx: Int,
            val heightPx: Int,
            val bandPx: Int,
            val cornerRadiusPx: Float,
            val wideArtPx: Int,
            val wideArtRadiusPx: Float,
        )

        private fun measure(
            context: Context,
            manager: AppWidgetManager,
            id: Int,
            fallbackWidthDp: Int,
        ): WidgetSize {
            val options = runCatching { manager.getAppWidgetOptions(id) }.getOrNull()
            val landscape =
                context.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
            val outerWidthDp = options?.getInt(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH,
            )?.takeIf { it > 0 } ?: fallbackWidthDp
            val outerHeightDp = options?.getInt(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT else AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT,
            )?.takeIf { it > 0 } ?: FALLBACK_HEIGHT_DP

            val resources = context.resources
            val density = resources.displayMetrics.density
            val insetDp = resources.getDimension(R.dimen.widget_outer_inset) / density
            val widthDp = (outerWidthDp - insetDp * 2f).coerceAtLeast(80f)
            val heightDp = (outerHeightDp - insetDp * 2f).coerceAtLeast(80f)

            val wide = outerWidthDp >= WIDE_LAYOUT_MIN_DP
            val rawWidth = widthDp * density
            val rawHeight = heightDp * density
            val longest = maxOf(rawWidth, rawHeight)
            val scale = if (longest > MAX_BITMAP_PX) MAX_BITMAP_PX / longest else 1f
            val band = resources.getDimensionPixelSize(
                if (wide) R.dimen.widget_band_wide else R.dimen.widget_band_compact,
            )
            return WidgetSize(
                wide = wide,
                widthPx = (rawWidth * scale).roundToInt().coerceAtLeast(1),
                heightPx = (rawHeight * scale).roundToInt().coerceAtLeast(1),
                bandPx = (band * scale).roundToInt().coerceAtLeast(1),
                cornerRadiusPx = resources.getDimension(R.dimen.widget_corner_radius) * scale,
                wideArtPx = resources.getDimensionPixelSize(R.dimen.widget_wide_art),
                wideArtRadiusPx = resources.getDimension(R.dimen.widget_wide_art_radius),
            )
        }

        private val PROVIDERS = listOf(
            MediaWidgetSquare::class.java to SQUARE_WIDTH_DP,
            MediaWidgetWide::class.java to WIDE_WIDTH_DP,
        )

        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        private const val RENDER_TIMEOUT_MS = 8_000L
        private const val BROADCAST_BUDGET_MS = 8_000L
        private val lastArt = ConcurrentHashMap<Int, Bitmap>()
        private val lastCardBg = ConcurrentHashMap<Int, Bitmap>()
        private const val MAX_BITMAP_PX = 1_200f
        private const val ALPHA_ENABLED = 255
        private const val ALPHA_MUTED = 120
        private const val ALPHA_DISABLED = 95
        private const val KEY_NO_ARTWORK = "no-artwork"
        private const val REQUEST_OPEN_PLAYER = 0
    }
}

private const val SQUARE_WIDTH_DP = 110
private const val WIDE_WIDTH_DP = 250
private const val FALLBACK_HEIGHT_DP = 110

class MediaWidgetSquare : MediaWidget() {
    override val fallbackWidthDp = SQUARE_WIDTH_DP
}

class MediaWidgetWide : MediaWidget() {
    override val fallbackWidthDp = WIDE_WIDTH_DP
}
