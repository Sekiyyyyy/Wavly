package com.wavly.music.widget

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.core.content.ContextCompat
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionToken
import com.wavly.music.MainActivity
import com.wavly.music.playback.ACTION_PLAY_SONG_ID
import com.wavly.music.playback.ACTION_TOGGLE_FAVORITE
import com.wavly.music.playback.ACTION_TOGGLE_SHUFFLE
import com.wavly.music.playback.EXTRA_SONG_VIDEO_ID
import com.wavly.music.playback.PlaybackService
import com.wavly.music.playback.PlayerDeepLink
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Handles widget transport/like/shuffle taps reliably even from a cold process.
 *
 * Updates [MediaWidgetSnapshot] and pushes cached artwork immediately on tap
 * so the launcher reflects intent in one frame, then binds [PlaybackService]
 * via [MediaController] (allowed from the background on API 26–36).
 */
class MediaWidgetActions : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        val action = intent.action?.takeIf { it in ACTIONS } ?: return
        val videoId = intent.getStringExtra(EXTRA_VIDEO_ID)
        val app = context.applicationContext

        // Optimistic instant visual feedback before the service finishes binding / resolving.
        val wantsPlay = MediaWidgetSnapshot.load(app).tapPlays
        applyOptimisticSnapshot(app, action)

        val pending = goAsync()
        val handler = Handler(Looper.getMainLooper())
        val token = SessionToken(app, ComponentName(app, PlaybackService::class.java))
        val future = MediaController.Builder(app, token).buildAsync()

        // Android delivers the next tap only once this one is finished, so that must not wait for
        // the sound: a pause tapped right after play would run seconds later, on the wrong state.
        // The controller stays connected for longer, which keeps the service up and blocks nobody.
        val finished = AtomicBoolean(false)
        fun letNextTapIn() {
            if (finished.compareAndSet(false, true)) runCatching { pending.finish() }
        }

        val released = AtomicBoolean(false)
        fun release() {
            if (released.compareAndSet(false, true)) MediaController.releaseFuture(future)
            letNextTapIn()
        }

        future.addListener(
            {
                val controller = runCatching { future.get() }.getOrNull()
                if (controller == null) {
                    if (action in OPEN_FALLBACK_ACTIONS) openPlayerFallback(app)
                    release()
                    return@addListener
                }
                // A picked song has to be found first; until it starts, only this broadcast keeps a
                // cold process alive. Added before the command, or a fast start goes unheard.
                controller.addListener(object : Player.Listener {
                    override fun onEvents(player: Player, events: Player.Events) {
                        if (player.isStarted()) letNextTapIn()
                    }
                })
                val executed = runCatching { controller.execute(app, action, videoId, wantsPlay) }.getOrDefault(false)
                if (!executed) {
                    release()
                    return@addListener
                }
                if (action != ACTION_PLAY_RECENT || controller.isStarted()) letNextTapIn()
                val startsSound = action == ACTION_PLAY_RECENT || (action == ACTION_TOGGLE && wantsPlay)
                handler.postDelayed(::release, if (startsSound) PLAY_SETTLE_MS else SETTLE_MS)
            },
            ContextCompat.getMainExecutor(app),
        )
        handler.postDelayed(::release, GIVE_UP_MS)
    }

    private fun applyOptimisticSnapshot(context: Context, action: String) {
        val current = MediaWidgetSnapshot.load(context)
        if (!current.hasTrack) return
        val next = when (action) {
            ACTION_TOGGLE -> current.copy(isPlaying = !current.isPlaying)
            ACTION_LIKE -> if (current.canLike) current.copy(isLiked = !current.isLiked) else current
            ACTION_SHUFFLE -> current.copy(shuffleEnabled = !current.shuffleEnabled)
            else -> return
        }
        if (next != current) {
            MediaWidgetSnapshot.save(context, next)
            MediaWidget.refreshNow(context)
        }
    }

    private fun MediaController.execute(
        context: Context,
        action: String,
        videoId: String?,
        wantsPlay: Boolean,
    ): Boolean {
        if (action == ACTION_PLAY_RECENT) {
            if (videoId.isNullOrBlank()) {
                openPlayerFallback(context)
                return false
            }
            sendCustomCommand(
                SessionCommand(ACTION_PLAY_SONG_ID, Bundle.EMPTY),
                Bundle().apply { putString(EXTRA_SONG_VIDEO_ID, videoId) },
            )
            return true
        }
        if (mediaItemCount == 0) {
            // Queue is empty even though the widget showed a stale track — sync to empty
            // and open the app on transport taps instead of silently ignoring the user.
            MediaWidgetSnapshot.save(context, MediaWidgetSnapshot.EMPTY)
            MediaWidget.refreshNow(context)
            if (action in OPEN_FALLBACK_ACTIONS) openPlayerFallback(context)
            return false
        }
        when (action) {
            ACTION_TOGGLE -> if (!wantsPlay) {
                pause()
            } else {
                if (playbackState == Player.STATE_ENDED) seekTo(0L)
                prepareIfIdle()
                play()
            }
            ACTION_NEXT -> {
                seekToNextMediaItem()
                prepareIfIdle()
            }
            ACTION_PREVIOUS -> {
                seekToPreviousMediaItem()
                prepareIfIdle()
            }
            ACTION_LIKE -> sendCustomCommand(
                SessionCommand(ACTION_TOGGLE_FAVORITE, Bundle.EMPTY),
                Bundle.EMPTY,
            )
            ACTION_SHUFFLE -> sendCustomCommand(
                SessionCommand(ACTION_TOGGLE_SHUFFLE, Bundle.EMPTY),
                Bundle.EMPTY,
            )
        }
        return true
    }

    /** Playing or loading to play, which is when the service holds itself in the foreground. */
    private fun Player.isStarted() =
        playWhenReady && (playbackState == Player.STATE_BUFFERING || playbackState == Player.STATE_READY)

    private fun MediaController.prepareIfIdle() {
        if (playbackState == Player.STATE_IDLE) prepare()
    }

    private fun openPlayerFallback(context: Context) {
        val intent = Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            .putExtra(PlayerDeepLink.EXTRA_OPEN_PLAYER, true)
        runCatching { context.startActivity(intent) }
    }

    companion object {

        const val ACTION_TOGGLE = "com.wavly.music.widget.TOGGLE"
        const val ACTION_NEXT = "com.wavly.music.widget.NEXT"
        const val ACTION_PREVIOUS = "com.wavly.music.widget.PREVIOUS"
        const val ACTION_LIKE = "com.wavly.music.widget.LIKE"
        const val ACTION_SHUFFLE = "com.wavly.music.widget.SHUFFLE"
        const val ACTION_PLAY_RECENT = "com.wavly.music.widget.PLAY_RECENT"
        const val EXTRA_VIDEO_ID = "video_id"

        fun pendingIntent(context: Context, action: String): PendingIntent =
            PendingIntent.getBroadcast(
                context,
                REQUEST_BASE + ACTIONS.indexOf(action),
                Intent(context, MediaWidgetActions::class.java)
                    .setAction(action)
                    .setPackage(context.packageName)
                    .addFlags(Intent.FLAG_RECEIVER_FOREGROUND),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )

        fun recentPendingIntent(context: Context, slot: Int, videoId: String): PendingIntent =
            PendingIntent.getBroadcast(
                context,
                REQUEST_RECENT_BASE + slot,
                Intent(context, MediaWidgetActions::class.java)
                    .setAction(ACTION_PLAY_RECENT)
                    .setPackage(context.packageName)
                    .addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
                    .putExtra(EXTRA_VIDEO_ID, videoId),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )

        private val ACTIONS = listOf(
            ACTION_TOGGLE,
            ACTION_NEXT,
            ACTION_PREVIOUS,
            ACTION_LIKE,
            ACTION_SHUFFLE,
            ACTION_PLAY_RECENT,
        )

        private val OPEN_FALLBACK_ACTIONS = setOf(ACTION_TOGGLE, ACTION_NEXT, ACTION_PREVIOUS, ACTION_PLAY_RECENT)

        // Not 100 and 200: Android keeps the old intents under those, without the foreground flag.
        private const val REQUEST_BASE = 300
        private const val REQUEST_RECENT_BASE = 400

        private const val SETTLE_MS = 1_500L
        private const val PLAY_SETTLE_MS = 5_000L
        private const val GIVE_UP_MS = 8_000L
    }
}
