package com.n3ri.blossom.neu

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class EinstellungenTest {
    @Test
    fun everyDefaultCurveIsOneOfTheChoices() {
        val motion = DEFAULT_UI.motion
        for (block in listOf(motion.open, motion.close, motion.searchMorph, motion.release, motion.dragFollow, motion.grow, motion.text)) {
            assertNotNull("default ${block.curve} has no choice", presetOf(block.curve))
        }
        assertEquals(7, curvesOf(DEFAULT_UI).size)
    }

    @Test
    fun aCurveSetInTheWebIsNotMistakenForAChoice() {
        assertNull(presetOf(listOf(0.1f, 0.2f, 0.3f, 0.4f)))
        assertNull(presetOf(listOf(0.25f, 1f, 0.5f)))
    }

    @Test
    fun textColoursTakeAColourOrAuto() {
        assertEquals("auto", validColorOrAuto(" Auto "))
        assertEquals("#0a0a0a", validColorOrAuto("#0A0A0A"))
        assertNull(validColorOrAuto("oklch(0.5 0.1 100)"))
        assertNull(validColorOrAuto(""))
    }

    @Test
    fun calmIsOfferedAndStartsAtOneHundred() {
        val calm = settingsOf(DEFAULT_UI).single { it.key == "ui.colors.calm" }
        assertEquals(kotlinx.serialization.json.JsonPrimitive(100), calm.current)
        assertEquals(true, calm.options.any { it.first == calm.current })
    }
}
