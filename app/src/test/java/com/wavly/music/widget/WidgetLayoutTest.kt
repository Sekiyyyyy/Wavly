package com.wavly.music.widget

import com.wavly.music.widget.WidgetLayout.COMPACT
import com.wavly.music.widget.WidgetLayout.PILL
import com.wavly.music.widget.WidgetLayout.POSTER
import com.wavly.music.widget.WidgetLayout.ROW
import com.wavly.music.widget.WidgetLayout.WIDE
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetLayoutTest {

    private fun layout(widthDp: Int, heightDp: Int, fontScale: Float = 1f, poster: Boolean = false) =
        WidgetLayout.of(widthDp.toFloat(), heightDp.toFloat(), fontScale, poster)

    @Test
    fun `each picker entry gets its own layout on a phone`() {
        // 360dp and 411dp wide phones with a four-column home screen.
        for (fourColumns in listOf(276, 344)) {
            assertEquals(PILL, layout(fourColumns, 102))
            assertEquals(WIDE, layout(fourColumns, 220))
            assertEquals(POSTER, layout(fourColumns, 338, poster = true))
        }
        assertEquals(COMPACT, layout(130, 220))
        assertEquals(COMPACT, layout(164, 220))
    }

    @Test
    fun `cells too short for a layout fall back to one that fits`() {
        assertEquals(ROW, layout(553, 51))
        assertEquals(PILL, layout(553, 117))
        assertEquals(WIDE, layout(553, 183, poster = true))
        assertEquals(ROW, layout(344, 102, fontScale = 1.3f))
    }

    @Test
    fun `a three column row is not mistaken for a square`() {
        assertEquals(PILL, layout(203, 102))
        assertEquals(COMPACT, layout(203, 220))
    }

    @Test
    fun `the cover leaves room for the controls`() {
        for (width in 215..700) for (height in 40..400) {
            val layout = layout(width, height)
            if (layout == COMPACT) continue
            val cover = layout.coverDp(width.toFloat(), height.toFloat())
            assertTrue("$layout ${width}x$height cover $cover", cover > 0f && cover <= height && cover <= width * 0.42f)
        }
    }

    @Test
    fun `listening time breaks before the minutes`() {
        assertEquals("12h\n40m", MediaWidgetStats.onTwoLines("12h 40m"))
        assertEquals("12時間\n40分", MediaWidgetStats.onTwoLines("12時間40分"))
        assertEquals("1 giờ\n5 phút", MediaWidgetStats.onTwoLines("1 giờ 5 phút"))
    }
}
