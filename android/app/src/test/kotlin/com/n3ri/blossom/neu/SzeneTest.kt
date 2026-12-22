package com.n3ri.blossom.neu

import com.n3ri.blossom.data.BlossomJson
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SzeneTest {
    private val ruler = object : Measure {
        override fun name(text: String) = text.length * 55.0
        override fun body(text: String, bold: Boolean) = text.length * 50.0
        override fun bearings(text: String) = Bearings(4.0, 4.0)
    }
    private val size = Size(400.0, 850.0)

    private fun input(count: Int, safe: Safe = Safe(top = 40.0, bottom = 48.0), hint: String = "3 nicht zugeordnet") = SceneInput(
        List(count) { FieldText("Feld $it", "", emptyList(), listOf("Thema")) },
        List(count) { Weighted(1.0, 1.0, 1.0) },
        size, safe, evening = false, right = true, textSize = 1.0, hint = hint, measure = ruler,
    )

    @Test
    fun openFieldKeepsDotAndNamesAboveTheNavigationBar() {
        for (count in listOf(2, 5, 8, 12)) {
            val scene = openScene(0, input(count))
            assertTrue(scene.frame.dot.y + scene.frame.radius <= size.height - 48)
            for (name in scene.names.filter { it.alpha > 0 }) {
                assertTrue("$count: $name", name.y + name.size * INK_BOTTOM <= size.height - 48)
            }
            assertTrue(scene.names[0].y >= 40)
        }
    }

    @Test
    fun hintStaysInsideTheWindowAndLargeEnoughToTap() {
        val given = input(5)
        val box = hintBox(given.home, given)!!
        assertTrue(box.x >= 0 && box.x + box.width <= size.width)
        assertTrue(box.y >= 40 && box.y + box.height <= size.height - 48)
        assertTrue(box.height >= TOUCH)
        assertEquals(null, hintBox(given.home, input(5, hint = "")))
    }

    @Test
    fun farNamesFadeInsteadOfCrossing() {
        val a = StageName(0.0, 0.0, 20.0, 1.0)
        val b = StageName(300.0, 600.0, 60.0, 1.0)
        assertEquals(0.0, travel(a, b, 0.5, 0.45, far = 100.0, stays = false).alpha, 1e-9)
        assertEquals(b, travel(a, b, 1.0, 1.0, far = 100.0, stays = false))
        val staying = travel(a, b, 0.5, 0.45, far = 100.0, stays = true)
        assertEquals(1.0, staying.alpha, 1e-9)
        assertEquals(150.0, staying.x, 1e-9)
    }

    @Test
    fun namesFollowTheFingerEquallyFastAtAnyRate() {
        val slow = 1 - chase(1000.0 / 60)
        val fast = 1 - chase(1000.0 / 120)
        assertEquals(0.66, slow, 1e-9)
        assertEquals(slow, fast * fast, 1e-9)
    }

    @Test
    fun pullingAnOpenFieldReachesTheStart() {
        val given = input(5)
        val open = openScene(1, given).frame
        val home = nearest(open, given.home)
        val away = pull(open, home, open.dot, size)
        assertEquals(0.0, away.near, 1e-9)
        val close = pull(open, home, Point(open.dot.x, home.dot.y), size)
        assertEquals(1.0, close.near, 1e-9)
        close.frame.bounds.forEachIndexed { i, bound -> assertEquals(home.bounds[i], bound, 1e-9) }
    }

    private val answer: FieldSearch =
        BlossomJson.decodeFromString(javaClass.getResource("/suche-antwort.json")!!.readText())

    private fun searching(results: FieldSearch?, visible: Double = 802.0): Scene {
        val given = input(3).copy(ids = listOf("reisen", "garten", "server"))
        return searchScene(given, Typing(barSize("plane", false, 0, size, ruler), results, visible))
    }

    @Test
    fun searchKeepsTextAboveTheBarAlsoWithAKeyboard() {
        for (visible in listOf(802.0, 520.0)) for (results in listOf(null, answer)) {
            val scene = searching(results, visible)
            val top = scene.box.y - scene.box.height / 2
            assertTrue(scene.box.y + scene.box.height / 2 <= visible)
            for (line in scene.lines.flatten()) {
                assertTrue("$visible", line.top + line.p.lineHeight <= top)
                assertTrue("$visible", line.x >= 0 && line.x + line.width <= size.width)
            }
        }
    }

    @Test
    fun fieldWithTheBestHitsIsLargestAndHitsOpenTheirEntry() {
        val scene = searching(answer)
        val areas = areaShares(scene.frame, size)
        assertEquals(1, areas.indexOf(areas.max()))
        val entries = entryBoxes(scene.lines[1])
        assertEquals("h1", entries.first().first.id)
        assertEquals(entries.size, entries.map { it.first.id }.distinct().size)
    }

    @Test
    fun hitsWithoutAFieldLeaveTheStartPagesShares() {
        val loose = FieldSearch("plane", listOf(FieldHits(null, 0.0, 1, false, answer.groups[0].hits)))
        assertEquals(areaShares(searching(null).frame, size), areaShares(searching(loose).frame, size))
    }

    @Test
    fun savingOffersEveryTopicAsATargetAboveTheBar() {
        val given = input(3).copy(ids = listOf("reisen", "garten", "server"))
        val aims = listOf(
            listOf(Aim(Target(topic = "t1"), "Zelt"), Aim(Target(topic = "t2"), "Flug")),
            listOf(Aim(Target(topic = "t3"), "Kompost")),
            listOf(Aim(Target(field = "server"), "hierher")),
        )
        val suggest = SuggestResponse(Suggestion("garten", null, 0.9, "embedding"))
        val typing = Typing(barSize("Kompost: im Herbst", false, 0, size, ruler), null, 802.0, drafting = true, suggest = suggest, aims = aims)
        val scene = searchScene(given, typing)
        val top = scene.box.y - scene.box.height / 2
        val found = scene.lines.flatten().mapNotNull { it.p.aim }.toSet()
        assertTrue("the suggested field shows its target", Aim(Target(topic = "t3"), "Kompost") in found)
        assertTrue("targets are tappable", found.isNotEmpty())
        for (line in scene.lines.flatten()) assertTrue(line.top + line.p.lineHeight <= top)
        val areas = areaShares(scene.frame, size)
        assertEquals("the suggested field is largest", 1, areas.indexOf(areas.max()))
        assertEquals("Kompost", aimBoxes(scene.lines[1]).single().first.label)
    }
}
