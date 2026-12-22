package com.n3ri.blossom.neu

private fun minutes(clock: String): Int? {
    val (hour, minute) = Regex("(\\d{1,2}):(\\d{2})").matchEntire(clock)?.destructured ?: return null
    return hour.toInt() * 60 + minute.toInt()
}

/** Abend nach `ui.time`, auch über Mitternacht. [minute] ist die Minute des Tages in Ortszeit. */
fun isEvening(time: TimeConfig, minute: Int): Boolean {
    val day = minutes(time.dayFrom) ?: 7 * 60
    val evening = minutes(time.eveningFrom) ?: 20 * 60
    return if (day < evening) minute < day || minute >= evening else minute in evening until day
}

/** Dunkle Farben. Das Gewicht der Felder hängt dagegen immer an [isEvening]. */
fun isDark(time: TimeConfig, minute: Int, systemDark: Boolean): Boolean = when (time.dark) {
    "always" -> true
    "never" -> false
    "system" -> systemDark
    else -> isEvening(time, minute)
}
