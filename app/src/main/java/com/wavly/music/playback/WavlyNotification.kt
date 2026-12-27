package com.wavly.music.playback

import android.app.Notification
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.os.SystemClock
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.OptIn
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.graphics.ColorUtils
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaNotification
import androidx.media3.session.MediaSession
import com.google.common.collect.ImmutableList
import com.wavly.music.R
import com.wavly.music.data.model.durationMillis
import com.wavly.music.data.settings.AppSettings
import com.wavly.music.widget.MediaWidgetActions
import com.wavly.music.widget.MediaWidgetArt
import com.wavly.music.widget.MediaWidgetSnapshot
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.util.Locale

/**
 * The playback notification: the system's media card, or with [AppSettings.styledNotification]
 * one that Wavly draws itself.
 *
 * How the media card looks is up to the maker of the phone, and some draw it plain black. A
 * notification that is not a media card can look like Wavly, but the system then shows no player
 * in its media panel and none that can be scrubbed, so it is a choice.
 */
@OptIn(UnstableApi::class)
internal class WavlyNotificationProvider(
    private val context: Context,
    private val system: DefaultMediaNotificationProvider,
    private val channelId: String,
    private val scope: CoroutineScope,
) : MediaNotification.Provider by system {

    /** The cover that is on its way. */
    private var loading: Pair<String, Job>? = null

    /** Stays up while the next cover loads. */
    private var lastCover: Bitmap? = null

    override fun createNotification(
        mediaSession: MediaSession,
        mediaButtonPreferences: ImmutableList<CommandButton>,
        actionFactory: MediaNotification.ActionFactory,
        onNotificationChangedCallback: MediaNotification.Provider.Callback,
    ): MediaNotification {
        if (!AppSettings.styledNotification.value || mediaSession.player.currentMediaItem == null) {
            return system.createNotification(
                mediaSession, mediaButtonPreferences, actionFactory, onNotificationChangedCallback,
            )
        }
        val url = mediaSession.player.mediaMetadata.artworkUri?.toString()
        val spec = MediaWidgetArt.Cover.square(COVER_DP, context.resources.displayMetrics.density)
        val ready = url?.let { MediaWidgetArt.peek(it, spec) }
        if (ready != null || url == null) {
            lastCover = ready
        } else if (loading?.takeIf { it.second.isActive }?.first != url) {
            // Not started again with every event of the player, nor cancelled: a load that is cut
            // short counts as a cover that cannot be had, and is not tried again for a while.
            loading = url to scope.launch {
                val cover = withContext(Dispatchers.Default) {
                    withTimeoutOrNull(COVER_TIMEOUT_MS) { MediaWidgetArt.cover(context, url, spec) }
                }
                // Without one the song gets the placeholder, not the cover of the song before.
                if (mediaSession.player.mediaMetadata.artworkUri?.toString() == url) {
                    lastCover = cover
                    onNotificationChangedCallback.onNotificationChanged(draw(mediaSession, actionFactory))
                }
            }
        }
        return draw(mediaSession, actionFactory)
    }

    private fun draw(session: MediaSession, actionFactory: MediaNotification.ActionFactory): MediaNotification {
        // The system's provider makes the channel only when it draws.
        NotificationManagerCompat.from(context).createNotificationChannel(
            NotificationChannelCompat.Builder(channelId, NotificationManagerCompat.IMPORTANCE_LOW)
                .setName(context.getString(R.string.playback_channel_name))
                .setShowBadge(false)
                .build(),
        )
        val cover = lastCover
        val surface = ContextCompat.getColor(context, R.color.widget_surface)
        val glow = cover?.let(MediaWidgetArt::glow) ?: ContextCompat.getColor(context, R.color.widget_accent)
        val tone = ColorUtils.blendARGB(surface, glow, 0.42f)
        val notification = NotificationCompat.Builder(context, channelId)
            .setSmallIcon(R.drawable.ic_notification_logo)
            .setCustomContentView(card(R.layout.notification_player_small, session.player, cover, tone))
            .setCustomBigContentView(card(R.layout.notification_player, session.player, cover, tone))
            // Without a style the card is all there is, up to Android 11. Since then the system puts
            // its icon and the name of the app above it whatever it asks for. In the same colour
            // the two are one card.
            .setColorized(true)
            .setColor(tone)
            .setContentIntent(session.sessionActivity)
            .setDeleteIntent(actionFactory.createNotificationDismissalIntent(session))
            .setCategory(NotificationCompat.CATEGORY_TRANSPORT)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setSilent(true)
            .build()
        // Pausing lets the service leave the foreground, and then a swipe may take it away.
        if (session.player.playWhenReady) notification.flags = notification.flags or Notification.FLAG_ONGOING_EVENT
        return MediaNotification(DefaultMediaNotificationProvider.DEFAULT_NOTIFICATION_ID, notification)
    }

    private fun card(layout: Int, player: Player, cover: Bitmap?, tone: Int): RemoteViews {
        // A layout may lack a view. RemoteViews skips an id it cannot find.
        val views = RemoteViews(context.packageName, layout)
        val small = layout == R.layout.notification_player_small
        views.setImageViewBitmap(
            R.id.notification_backdrop,
            MediaWidgetArt.backdrop(cover, tone, if (small) 6f else 2f),
        )
        if (cover != null) {
            views.setImageViewBitmap(R.id.notification_art, cover)
        } else {
            views.setImageViewResource(R.id.notification_art, R.drawable.widget_art_placeholder)
        }
        views.setTextViewText(R.id.notification_title, player.mediaMetadata.title)
        views.setTextViewText(R.id.notification_artist, player.mediaMetadata.artist)

        // Counts by itself, so nothing has to be sent every second.
        views.setChronometer(
            R.id.notification_position,
            SystemClock.elapsedRealtime() - player.currentPosition,
            null,
            player.isPlaying,
        )
        // A stream tells how long it is only once it plays. The queue mostly knows before.
        val length = player.duration.takeIf { it != C.TIME_UNSET && it > 0L }
            ?: player.currentMediaItem?.toSong()?.durationMillis()?.takeIf { it > 0L }
        views.setTextViewText(R.id.notification_duration, length?.let { " / ${clock(it)}" }.orEmpty())

        val playing = player.playWhenReady && player.playbackState != Player.STATE_ENDED
        views.setDisplayedChild(R.id.notification_toggle, if (playing) 1 else 0)
        views.setContentDescription(
            R.id.notification_toggle,
            context.getString(if (playing) R.string.widget_pause else R.string.widget_play),
        )

        val state = MediaWidgetSnapshot.load(context)
        val liked = state.isLiked && state.mediaId == player.currentMediaItem?.mediaId
        val accent = ColorUtils.blendARGB(ContextCompat.getColor(context, R.color.widget_accent), Color.WHITE, 0.2f)
        views.setImageViewResource(
            R.id.notification_like,
            if (liked) R.drawable.ic_widget_heart_filled else R.drawable.ic_widget_heart,
        )
        views.glyph(R.id.notification_like, true, if (liked) accent else Color.WHITE)
        views.setViewVisibility(R.id.notification_like, if (state.canLike) View.VISIBLE else View.INVISIBLE)
        views.setContentDescription(
            R.id.notification_like,
            context.getString(if (liked) R.string.remove_from_liked else R.string.like),
        )
        views.glyph(R.id.notification_shuffle, state.shuffleEnabled, if (state.shuffleEnabled) accent else Color.WHITE)
        views.setContentDescription(
            R.id.notification_shuffle,
            context.getString(if (state.shuffleEnabled) R.string.shuffle_on else R.string.shuffle_off),
        )
        views.glyph(R.id.notification_previous, player.hasPreviousMediaItem())
        views.glyph(R.id.notification_next, player.hasNextMediaItem())

        for ((button, action) in BUTTONS) {
            views.setOnClickPendingIntent(button, MediaWidgetActions.pendingIntent(context, action))
        }
        return views
    }

    private fun RemoteViews.glyph(id: Int, on: Boolean, color: Int = Color.WHITE) {
        setInt(id, "setColorFilter", color)
        setInt(id, "setImageAlpha", if (on) 255 else 130)
    }

    private fun clock(ms: Long): String {
        val seconds = ms / 1_000L
        return String.format(Locale.US, "%02d:%02d", seconds / 60L, seconds % 60L)
    }

    private companion object {
        const val COVER_DP = 64f
        const val COVER_TIMEOUT_MS = 6_000L

        val BUTTONS = listOf(
            R.id.notification_shuffle to MediaWidgetActions.ACTION_SHUFFLE,
            R.id.notification_previous to MediaWidgetActions.ACTION_PREVIOUS,
            R.id.notification_toggle to MediaWidgetActions.ACTION_TOGGLE,
            R.id.notification_next to MediaWidgetActions.ACTION_NEXT,
            R.id.notification_like to MediaWidgetActions.ACTION_LIKE,
        )
    }
}
