package com.n3ri.blossom.neu

import android.content.res.Resources
import com.n3ri.blossom.R

/** Grund für die Meldung „{Aktion} fehlgeschlagen: {Grund}“ aus dem Glossar. */
fun reasonOf(error: Throwable): Int = when ((error as? ApiError)?.status) {
    ApiError.OFFLINE -> R.string.neu_reason_offline
    401 -> R.string.neu_reason_unauthorized
    403 -> R.string.neu_reason_forbidden
    404 -> R.string.neu_reason_not_found
    409 -> R.string.neu_reason_conflict
    else -> R.string.neu_reason_server
}

/** [action] ist die Aktion als Hauptwort, etwa `R.string.neu_load`. */
fun Resources.failure(action: Int, error: Throwable): String =
    getString(R.string.neu_failed, getString(action), getString(reasonOf(error)))
