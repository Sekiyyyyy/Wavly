package com.wavly.music.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.widget.RemoteViews
import com.wavly.music.MainActivity
import com.wavly.music.playback.PlayerDeepLink
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The room a launcher gives one widget. */
internal class WidgetCell(val widthDp: Float, val heightDp: Float)

/** What every Wavly home-screen widget shares: drawing off the main thread, and knowing its own size. */
abstract class WavlyWidget : AppWidgetProvider() {

    /** Draws every widget in [ids]. */
    internal abstract suspend fun draw(context: Context, manager: AppWidgetManager, ids: IntArray)

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val pending = goAsync()
        val app = context.applicationContext
        scope.launch {
            try {
                withTimeoutOrNull(BROADCAST_BUDGET_MS) { draw(app, manager, ids) }
            } finally {
                runCatching { pending.finish() }
            }
        }
    }

    override fun onAppWidgetOptionsChanged(
        context: Context,
        manager: AppWidgetManager,
        id: Int,
        newOptions: Bundle?,
    ) = onUpdate(context, manager, intArrayOf(id))

    /** Redraws every placed widget of this kind. Costs one lookup when there are none. */
    internal fun redraw(context: Context) {
        val app = context.applicationContext
        scope.launch {
            val manager = runCatching { AppWidgetManager.getInstance(app) }.getOrNull() ?: return@launch
            val ids = placed(app, manager)
            if (ids.isNotEmpty()) draw(app, manager, ids)
        }
    }

    internal fun placed(context: Context, manager: AppWidgetManager): IntArray =
        runCatching { manager.getAppWidgetIds(ComponentName(context, javaClass)) }.getOrNull() ?: IntArray(0)

    /**
     * The size the launcher gives widget [id]. It reports one range for both orientations:
     * portrait is the narrow, tall end and landscape the wide, short one.
     */
    internal fun cell(
        context: Context,
        manager: AppWidgetManager,
        id: Int,
        fallback: WidgetCell,
        landscape: Boolean = context.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE,
    ): WidgetCell {
        val options = runCatching { manager.getAppWidgetOptions(id) }.getOrNull()
        fun dp(key: String) = options?.getInt(key)?.takeIf { it > 0 }?.toFloat()
        return WidgetCell(
            widthDp = dp(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH,
            ) ?: fallback.widthDp,
            heightDp = dp(
                if (landscape) AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT else AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT,
            ) ?: fallback.heightDp,
        )
    }

    internal fun AppWidgetManager.push(id: Int, views: RemoteViews) {
        runCatching { updateAppWidget(id, views) }
    }

    internal fun openApp(context: Context, requestCode: Int, player: Boolean = false): PendingIntent =
        PendingIntent.getActivity(
            context,
            requestCode,
            Intent(context, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .apply { if (player) putExtra(PlayerDeepLink.EXTRA_OPEN_PLAYER, true) },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

    internal companion object {
        /** How long one cover may take before the widget settles for the placeholder. */
        const val COVER_TIMEOUT_MS = 6_000L

        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        private const val BROADCAST_BUDGET_MS = 8_000L
    }
}
