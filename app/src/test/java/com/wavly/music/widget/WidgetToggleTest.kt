package com.wavly.music.widget

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetToggleTest {
    private val song = MediaWidgetSnapshot.EMPTY.copy(mediaId = "id")

    @Test
    fun `a tap asks for what the button shows`() {
        assertTrue(song.copy(isPlaying = false).tapPlays)
        assertFalse(song.copy(isPlaying = true).tapPlays)
        assertTrue(MediaWidgetSnapshot.EMPTY.tapPlays)
    }
}
