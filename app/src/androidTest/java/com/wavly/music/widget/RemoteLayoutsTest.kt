package com.wavly.music.widget

import android.widget.FrameLayout
import android.widget.RemoteViews
import android.widget.ViewFlipper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.wavly.music.R
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A launcher or the notification shade draws these, and only allows some kinds of views in them.
 * One it refuses leaves "Can't load widget" on the home screen, which no build would tell.
 */
@RunWith(AndroidJUnit4::class)
class RemoteLayoutsTest {

    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    /** What [layout] shows on its play button after "playing", "paused" and "playing" were sent to it. */
    private fun shown(layout: Int, toggle: Int): List<Int> {
        val states = mutableListOf<Int>()
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            fun views(playing: Boolean) = RemoteViews(context.packageName, layout).apply {
                setDisplayedChild(toggle, if (playing) 1 else 0)
            }
            val parent = FrameLayout(context)
            val view = views(true).apply(context, parent)
            for (playing in listOf(true, false, true)) {
                views(playing).reapply(context, view)
                states += view.findViewById<ViewFlipper>(toggle).displayedChild
            }
        }
        return states
    }

    @Test
    fun everyWidgetShowsWhetherItPlays() {
        for (layout in WidgetLayout.entries) {
            assertEquals(layout.name, listOf(1, 0, 1), shown(layout.res, R.id.widget_toggle))
        }
    }

    @Test
    fun soDoTheNotifications() {
        for (layout in listOf(R.layout.notification_player, R.layout.notification_player_small)) {
            assertEquals(listOf(1, 0, 1), shown(layout, R.id.notification_toggle))
        }
    }
}
