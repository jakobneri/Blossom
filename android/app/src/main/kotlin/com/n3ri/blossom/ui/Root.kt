package com.n3ri.blossom.ui

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.container
import com.n3ri.blossom.neu.NeuRoot
import com.n3ri.blossom.neu.UpdateHinweis
import com.n3ri.blossom.ui.theme.BackgroundBrush

@Composable
fun BlossomRoot(loginError: MutableState<String?>, loginBusy: MutableState<Boolean>) {
    val c = LocalContext.current.container
    val tokens by c.auth.tokens.collectAsState()
    // Der Debug-Build hat Beispieldaten und braucht keine Anmeldung; im Release kommt zuerst die Anmeldung.
    if (BuildConfig.DEBUG || tokens != null) {
        val activity = LocalActivity.current
        // „Zurück“ am Start verlässt die App.
        NeuRoot(c.neuApi, c.bereich, onClose = { activity?.finish() })
        UpdateHinweis()
        return
    }
    Box(Modifier.fillMaxSize().background(BackgroundBrush)) {
        LoginScreen(loginError, loginBusy)
    }
}
