package com.n3ri.blossom.neu

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.min
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** Dieselben Fälle wie web/tests/neu/engine.test.ts, damit Web und App gleich rechnen. */
class EngineTest {
    private val tau = PI * 2
    private val counts = listOf(1, 3, 5, 7, 8, 9, 12)
    private val sizes = mapOf(
        "desktop" to Size(1440.0, 900.0),
        "ultrawide" to Size(3440.0, 1440.0),
        "desktop portrait" to Size(1080.0, 1920.0),
        "phone portrait" to Size(390.0, 844.0),
        "phone landscape" to Size(844.0, 390.0),
        "small phone" to Size(320.0, 568.0),
    )
    private val linear = listOf(0.0, 0.0, 1.0, 1.0)
    private val soft = listOf(0.25, 1.0, 0.5, 1.0)
    private val springy = listOf(0.34, 1.56, 0.64, 1.0)
    private val curves = mapOf(
        "soft" to soft,
        "linear" to linear,
        "swinging" to listOf(0.76, 0.0, 0.24, 1.0),
        "springy" to springy,
        "extreme overshoot" to listOf(0.2, 2.0, 0.2, 2.0),
        "extreme undershoot" to listOf(0.8, -1.0, 0.8, -1.0),
        "both ways" to listOf(0.5, -1.0, 0.5, 2.0),
    )

    /** Sehr ungleiche Gewichte: jedes dritte Feld groß, jedes vierte winzig. */
    private fun fields(n: Int) = List(n) {
        Weighted(
            weightDay = if (it % 3 == 0) 5.0 else if (it % 4 == 1) 0.1 else 1.0,
            weightEvening = 1.0 + it % 2,
            usage = 0.5 + it % 3 * 0.5,
        )
    }

    private fun near(message: String, expected: Double, actual: Double, tolerance: Double) =
        assertEquals(message, expected, actual, tolerance)

    private fun eachCase(run: (n: Int, size: Size, label: String) -> Unit) {
        for (n in counts) for ((name, size) in sizes) run(n, size, "$n fields, $name")
    }

    /** Gilt für jedes Bild, auch mitten in der Bewegung. */
    private fun checkFrame(frame: Frame, size: Size, label: String) {
        val (x, y) = frame.dot
        val r = frame.radius
        val b = frame.bounds
        assertTrue("$label: finite", (b.toList() + listOf(x, y, r)).all { it.isFinite() })
        for (i in 1 until b.size) assertTrue("$label: field ${i - 1} below zero", b[i] >= b[i - 1] - 1e-9)
        near("$label: full turn", tau, b.last() - b.first(), 1e-6)
        assertTrue("$label: dot leaves window", x in r - 1e-6..size.width - r + 1e-6)
        assertTrue("$label: dot leaves window", y in r - 1e-6..size.height - r + 1e-6)
        near("$label: fields cover the window", 1.0, areaShares(frame, size).sum(), 2e-3)
        for (p in wedges(frame, size).flatten().flatten()) {
            assertTrue("$label: corner outside", p.x in -1e-6..size.width + 1e-6 && p.y in -1e-6..size.height + 1e-6)
        }
    }

    @Test
    fun sharesAddUpAndRespectTheMinimum() {
        for (n in counts) for (compact in listOf(true, false)) for (evening in listOf(true, false)) {
            val s = shares(fields(n), evening, compact)
            near("$n sum", 1.0, s.sum(), 1e-9)
            val wanted = if (compact) 0.085 else 0.05
            assertTrue("$n fields, compact $compact", s.min() >= min(wanted, if (n * wanted > 1) 0.75 / n else wanted) - 1e-9)
        }
        shares(fields(3).map { it.copy(usage = 0.0) }, evening = false, compact = false)
            .forEach { near("equal without usage", 1.0 / 3, it, 1e-12) }
    }

    @Test
    fun startAreasMatchTheShares() = eachCase { n, size, label ->
        for (right in listOf(true, false)) {
            val parts = shares(fields(n), false, isCompact(size))
            val frame = startFrame(parts, size, right)
            checkFrame(frame, size, "$label, right $right")
            areaShares(frame, size).forEachIndexed { i, a -> near("$label, right $right, field $i", parts[i], a, 4e-3) }
        }
    }

    @Test
    fun openFieldIsTheLargestAndTheOthersStayReachable() = eachCase { n, size, label ->
        for (k in 0 until n) {
            val frame = openFrame(k, n, size)
            checkFrame(frame, size, "$label, open $k")
            val a = areaShares(frame, size)
            assertTrue("$label, open $k: ${a[k]}", a[k] > 0.5)
            assertTrue("$label, open $k: field vanished", a.all { it > 0.003 })
            assertEquals(k, fieldAt(frame, Point(size.width / 2, 5.0)))
        }
    }

    @Test
    fun fieldAtFindsTheWedgeThatContainsThePoint() = eachCase { n, size, label ->
        val frame = startFrame(shares(fields(n), true, isCompact(size)), size, right = true)
        wedges(frame, size).forEachIndexed { i, parts ->
            for (p in parts) {
                val center = Point(p.sumOf { it.x } / p.size, p.sumOf { it.y } / p.size)
                assertEquals("$label, field $i", i, fieldAt(frame, center))
            }
        }
    }

    @Test
    fun everyCurveKeepsFieldsAndDotValid() = eachCase { n, size, label ->
        val start = startFrame(shares(fields(n), false, isCompact(size)), size, right = false)
        for (open in setOf(0, n / 2, n - 1)) {
            val target = nearest(start, openFrame(open, n, size))
            for ((name, curve) in curves) for (i in 0..20) {
                checkFrame(interpolate(start, target, ease(curve, i / 20.0), size), size, "$label, $name at ${i * 5} %")
            }
        }
    }

    @Test
    fun movementStartsAndEndsExactly() {
        val size = sizes.getValue("desktop")
        val from = startFrame(listOf(0.5, 0.5), size, right = true)
        val to = openFrame(1, 2, size)
        assertSame(from, interpolate(from, to, 0.0, size))
        assertSame(to, interpolate(from, to, 1.0, size))
    }

    @Test
    fun nearestNeverTurnsFurtherThanHalfARound() {
        val size = sizes.getValue("desktop")
        val from = startFrame(listOf(0.4, 0.3, 0.3), size, right = true)
        fun turned(by: Double) = Frame(from.dot, from.radius, DoubleArray(4) { from.bounds[it] + by })
        nearest(from, turned(3 * tau)).bounds.forEachIndexed { i, b -> near("bound $i", from.bounds[i], b, 1e-9) }
        // Knapp über einer halben Umdrehung: andersherum ist es kürzer.
        near("just over half", from.bounds[0] - PI + 0.01, nearest(from, turned(PI + 0.01)).bounds[0], 1e-9)
    }

    @Test
    fun draggingKeepsTheDotInsideEvenInATinyWindow() {
        for (size in sizes.values + Size(60.0, 60.0)) {
            val frame = startFrame(listOf(0.6, 0.4), size, right = true)
            for (target in listOf(Point(-500.0, -500.0), Point(9999.0, 9999.0), Point(size.width / 2, -1.0))) {
                val dot = dragFrame(frame, target, size).dot
                assertTrue(dot.x > 0 && dot.x < size.width && dot.y > 0 && dot.y < size.height)
            }
        }
    }

    @Test
    fun grownFieldGainsAndAllOthersGive() {
        val g = grown(listOf(0.5, 0.3, 0.2), 1, 16.0)
        near("sum", 1.0, g.sum(), 1e-9)
        assertTrue(g[1] > 0.3 && g[0] < 0.5 && g[2] < 0.2)
    }

    @Test
    fun easingMatchesCssCubicBezier() {
        near("linear", 0.3, ease(linear, 0.3), 1e-6)
        near("ease", 0.8024, ease(listOf(0.25, 0.1, 0.25, 1.0), 0.5), 1e-3)
        near("start", 0.0, ease(springy, 0.0), 0.0)
        near("end", 1.0, ease(springy, 1.0), 0.0)
        assertTrue((0 until 50).maxOf { ease(springy, it / 50.0) } > 1.05)
    }

    @Test
    fun textWaitsUntilTheFieldsStayInPlace() {
        near("linear", 0.93, settledAt(linear), 0.01)
        assertTrue(settledAt(soft) < 0.6)
        for ((name, curve) in curves) {
            val from = settledAt(curve)
            for (i in 0..100) {
                val t = from + (1 - from) * i / 100
                assertTrue("$name at $t", abs(1 - ease(curve, t)) <= 0.071)
            }
        }
    }

    @Test
    fun `no fields at all still give a frame, right or left, on every size`() {
        for ((_, size) in sizes) for (right in listOf(true, false)) {
            val frame = startFrame(emptyList(), size, right)
            assertEquals(1, frame.bounds.size)
        }
        assertEquals(emptyList<Double>(), shares(emptyList(), evening = false, compact = true))
    }
}
