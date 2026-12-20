package com.wavly.music.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.os.Bundle
import android.view.View
import android.widget.RemoteViews
import com.wavly.music.MainActivity
import com.wavly.music.R
import com.wavly.music.data.WavlyAccountLibrary
import com.wavly.music.data.model.Song
import com.wavly.music.playback.LastPlayed
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.util.concurrent.ConcurrentHashMap

/**
 * 4×2 Recently Played quick-launch grid: shows your last 4 distinct tracks with crisp
 * rounded album covers; tapping any cover starts playing that song right away.
 */
class MediaWidgetRecent : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val songs = loadRecentSongs()
        for (id in ids) {
            manager.push(id, views(context, songs, lastThumbs))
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
                    manager.getAppWidgetIds(ComponentName(app, MediaWidgetRecent::class.java))
                }.getOrNull()
                if (ids == null || ids.isEmpty()) return@launch
                render(app, ids)
            }
        }

        private fun loadRecentSongs(): List<Song> {
            val fromAccount = runCatching { WavlyAccountLibrary.history.value }.getOrDefault(emptyList())
            val fromQueue = runCatching { LastPlayed.load()?.songs.orEmpty() }.getOrDefault(emptyList())
            return (fromAccount + fromQueue)
                .filter { it.videoId.isNotBlank() }
                .distinctBy { it.videoId }
                .take(4)
        }

        private suspend fun render(context: Context, ids: IntArray) {
            val manager = runCatching { AppWidgetManager.getInstance(context) }.getOrNull() ?: return
            val songs = loadRecentSongs()
            val artPx = context.resources.getDimensionPixelSize(R.dimen.widget_recent_art)
            val artRadius = context.resources.getDimension(R.dimen.widget_recent_art_radius)
            val drawn = HashMap<String, Bitmap?>()
            for (song in songs) {
                val url = song.thumbnailUrl ?: continue
                val cached = MediaWidgetArt.peekRoundedSquare(url, artPx, artRadius)
                if (cached != null) {
                    drawn[url] = cached
                    lastThumbs[url] = cached
                } else {
                    val bmp = withTimeoutOrNull(COVER_TIMEOUT_MS) {
                        MediaWidgetArt.roundedSquare(context, url, artPx, artRadius, url)
                    }
                    if (bmp != null) {
                        drawn[url] = bmp
                        lastThumbs[url] = bmp
                    }
                }
            }
            for (id in ids) {
                manager.push(id, views(context, songs, drawn))
            }
        }

        private fun views(
            context: Context,
            songs: List<Song>,
            thumbs: Map<String, Bitmap?>,
        ): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_media_recent)
            val openApp = openHome(context)
            views.setOnClickPendingIntent(R.id.widget_recent_root, openApp)
            views.setViewVisibility(R.id.widget_recent_empty, if (songs.isEmpty()) View.VISIBLE else View.GONE)
            views.setViewVisibility(R.id.widget_recent_grid, if (songs.isEmpty()) View.GONE else View.VISIBLE)

            for (i in SLOTS.indices) {
                val (slotId, imgId, titleId) = SLOTS[i]
                val song = songs.getOrNull(i)
                if (song == null) {
                    views.setViewVisibility(slotId, View.INVISIBLE)
                    continue
                }
                views.setViewVisibility(slotId, View.VISIBLE)
                views.setTextViewText(titleId, song.title)
                val bmp = song.thumbnailUrl?.let { thumbs[it]?.takeIf { b -> !b.isRecycled } ?: lastThumbs[it]?.takeIf { b -> !b.isRecycled } }
                if (bmp != null) {
                    views.setImageViewBitmap(imgId, bmp)
                    views.setInt(imgId, "setBackgroundResource", 0)
                } else {
                    views.setImageViewResource(imgId, R.drawable.widget_pill_art_placeholder)
                }
                views.setOnClickPendingIntent(
                    slotId,
                    MediaWidgetActions.recentPendingIntent(context, i, song.videoId),
                )
            }
            return views
        }

        private fun openHome(context: Context): PendingIntent {
            val intent = Intent(context, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            return PendingIntent.getActivity(
                context,
                REQUEST_OPEN_HOME,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }

        private fun AppWidgetManager.push(id: Int, views: RemoteViews) {
            runCatching { updateAppWidget(id, views) }
        }

        private data class Slot(val root: Int, val image: Int, val title: Int)

        private val SLOTS = listOf(
            Slot(R.id.recent_slot_0, R.id.recent_art_0, R.id.recent_title_0),
            Slot(R.id.recent_slot_1, R.id.recent_art_1, R.id.recent_title_1),
            Slot(R.id.recent_slot_2, R.id.recent_art_2, R.id.recent_title_2),
            Slot(R.id.recent_slot_3, R.id.recent_art_3, R.id.recent_title_3),
        )

        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        private val lastThumbs = ConcurrentHashMap<String, Bitmap>()
        private const val COVER_TIMEOUT_MS = 4_000L
        private const val REQUEST_OPEN_HOME = 10
    }
}
