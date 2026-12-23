package com.n3ri.blossom.neu

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ZielTest {
    private val feld = Ziel.Feld("garten")
    private val eintrag = Ziel.Eintrag(EntryKind.Knowledge, "019b4c00-0000-7000-8000-000000000001")
    private val zweiter = Ziel.Eintrag(EntryKind.Note, "019b4c00-0000-7000-8000-000000000002")

    private fun walk(vararg targets: Ziel) = targets.fold(listOf<Ziel>(Ziel.Start), ::open)

    @Test
    fun entriesLeadBackToWhereTheyWereOpened() {
        assertEquals(listOf(Ziel.Start, feld, eintrag), back(walk(feld, eintrag, zweiter)))
        assertEquals(listOf(Ziel.Start, Ziel.Leiste), back(walk(Ziel.Leiste, eintrag)))
        assertEquals(listOf(Ziel.Start, feld), back(walk(feld, Ziel.Leiste)))
    }

    @Test
    fun everythingElseLeadsBackToTheStart() {
        for (target in listOf(feld, Ziel.NichtZugeordnet, Ziel.Einstellungen)) {
            assertEquals(listOf(Ziel.Start), back(walk(Ziel.Feld("reisen"), eintrag, target)))
        }
        assertEquals(listOf(Ziel.Start), walk(feld, eintrag, Ziel.Start))
        assertNull(back(walk()))
        assertEquals("opening twice changes nothing", walk(feld), walk(feld, feld))
    }

    @Test
    fun theStackSurvivesSaving() {
        val stack = walk(Ziel.Einstellungen, feld, Ziel.Leiste, eintrag, zweiter)
        assertEquals(stack, Ziel.restore(stack.map { it.key }))
        assertEquals(listOf(Ziel.Start, feld), Ziel.restore(listOf("feld:garten", "unbekannt:1", "eintrag:Bild:1", "eintrag:Note")))
        assertEquals(listOf(Ziel.Start), Ziel.restore(emptyList()))
    }

    @Test
    fun theChoiceScreenIsNotRestored() {
        assertEquals(listOf(Ziel.Start, Ziel.Leiste), Ziel.restore(listOf("leiste", "wohin")))
        assertEquals(listOf(Ziel.Start, Ziel.Leiste, Ziel.Wohin), walk(Ziel.Leiste, Ziel.Wohin))
        assertEquals(listOf(Ziel.Start, Ziel.Leiste), back(walk(Ziel.Leiste, Ziel.Wohin)))
    }

    @Test
    fun codeKeepsAColonInTheQuery() {
        val code = Ziel.Code("Store::open")
        assertEquals(listOf(Ziel.Start, code), Ziel.restore(listOf(code.key)))
        assertEquals(listOf(Ziel.Start), Ziel.restore(listOf("code:")))
    }

    @Test
    fun teamIsARoute() {
        assertEquals(listOf(Ziel.Start, Ziel.Team), Ziel.restore(listOf("team")))
    }

    @Test
    fun agentsIsARoute() {
        assertEquals(listOf(Ziel.Start, Ziel.Agenten), Ziel.restore(listOf("agenten")))
    }

    @Test
    fun backupIsARoute() {
        assertEquals(listOf(Ziel.Start, Ziel.Sichern), Ziel.restore(listOf("sichern")))
    }

    @Test
    fun fieldsIsARoute() {
        assertEquals(listOf(Ziel.Start, Ziel.Felder), Ziel.restore(listOf("felder")))
    }

    @Test
    fun aFlowLeadsBackToTheList() {
        val list = Ziel.Wege()
        val one = Ziel.Wege("speichern")
        assertEquals(listOf(Ziel.Start, list), back(walk(list, one)))
        assertEquals(listOf(Ziel.Start), back(walk(list)))
        assertEquals(listOf(Ziel.Start, list, one), Ziel.restore(listOf(list.key, one.key)))
    }
}
