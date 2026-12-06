package com.wavly.music

import com.wavly.music.auth.GoogleAccountSession
import com.wavly.music.auth.WAVLY_NATIVE_ACCOUNT_MARKER
import com.wavly.music.auth.YouTubeProfile
import com.wavly.music.auth.adjacentProfile
import com.wavly.music.auth.displayNameFromEmail
import com.wavly.music.auth.flattenedProfiles
import com.wavly.music.auth.nativeAccountId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AccountSessionsTest {
    private val a = GoogleAccountSession("a", "cookie-a", profiles = listOf(
        YouTubeProfile("a-personal", "Personal"), YouTubeProfile("a-brand", "Brand"),
    ))
    private val b = GoogleAccountSession("b", "cookie-b", profiles = listOf(
        YouTubeProfile("b-personal", "Personal"), YouTubeProfile("b-brand", "Brand"),
    ))

    @Test fun `profiles retain account then profile ordering`() {
        assertEquals(listOf("a" to "a-personal", "a" to "a-brand", "b" to "b-personal", "b" to "b-brand"),
            flattenedProfiles(listOf(a, b)))
    }

    @Test fun `next previous and boundaries do not wrap`() {
        assertEquals("a" to "a-brand", adjacentProfile(listOf(a, b), "a", "a-personal", true))
        assertEquals("b" to "b-personal", adjacentProfile(listOf(a, b), "b", "b-brand", false))
        assertNull(adjacentProfile(listOf(a, b), "a", "a-personal", false))
        assertNull(adjacentProfile(listOf(a, b), "b", "b-brand", true))
    }

    @Test fun `one profile has no adjacent profile`() {
        val only = GoogleAccountSession("a", "cookie", profiles = listOf(YouTubeProfile("p", "Personal")))
        assertNull(adjacentProfile(listOf(only), "a", "p", true))
        assertNull(adjacentProfile(listOf(only), "a", "p", false))
    }

    @Test fun `native Google Wavly accounts are identified cleanly`() {
        val native = GoogleAccountSession(
            accountId = nativeAccountId("Alex.Crichton@gmail.com"),
            cookie = WAVLY_NATIVE_ACCOUNT_MARKER,
            name = displayNameFromEmail("alex.crichton@gmail.com"),
            email = "Alex.Crichton@gmail.com",
        )
        assertTrue(native.isNativeGoogle)
        assertFalse(a.isNativeGoogle)
        assertEquals("google:alex.crichton@gmail.com", native.accountId)
        assertEquals("Alex Crichton", native.name)
    }
}
