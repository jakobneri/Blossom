package com.n3ri.blossom.neu

import org.junit.Assert.assertEquals
import org.junit.Test

class LichtTest {
    @Test
    fun eveningFollowsTheClock() {
        fun evenings(day: String, evening: String) =
            listOf(0, 6 * 60 + 59, 7 * 60, 19 * 60 + 59, 20 * 60).map { isEvening(TimeConfig(day, evening), it) }
        assertEquals(listOf(true, true, false, false, true), evenings("07:00", "20:00"))
        assertEquals("evening before day", listOf(false, false, false, true, true), evenings("22:00", "19:30"))
        assertEquals("unreadable falls back", evenings("07:00", "20:00"), evenings("früh", ""))
    }

    @Test
    fun darkFollowsTheSetting() {
        val noon = 12 * 60
        fun dark(mode: String, minute: Int, system: Boolean) = isDark(TimeConfig(dark = mode), minute, system)
        assertEquals(listOf(false, true), listOf(dark("evening", noon, true), dark("evening", 0, false)))
        assertEquals(listOf(true, false), listOf(dark("system", noon, true), dark("system", 0, false)))
        assertEquals(listOf(true, false), listOf(dark("always", noon, false), dark("never", 0, true)))
    }
}
