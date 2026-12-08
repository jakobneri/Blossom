package com.n3ri.blossom.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.n3ri.blossom.BuildConfig
import com.n3ri.blossom.container
import com.n3ri.blossom.ui.theme.Muted
import kotlinx.coroutines.launch

@Composable
fun SettingsScreen(nav: Nav) {
    val c = LocalContext.current.container
    val scope = rememberCoroutineScope()
    val tokens by c.auth.tokens.collectAsState()
    val colors = ListItemDefaults.colors(containerColor = Color.Transparent)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        BlossomTopBar("Mehr", nav)
        ListItem(
            headlineContent = { Text("Server") },
            supportingContent = { Text(tokens?.server ?: c.settings.server, color = Muted) },
            colors = colors,
        )
        ListItem(
            headlineContent = { Text("Berechtigungen") },
            supportingContent = { Text(tokens?.scope?.replace(" ", ", ") ?: "", color = Muted) },
            colors = colors,
        )
        ListItem(
            headlineContent = { Text("Version") },
            supportingContent = { Text(BuildConfig.VERSION_NAME, color = Muted) },
            colors = colors,
        )
        OutlinedButton(
            onClick = { scope.launch { c.auth.logout() } },
            modifier = Modifier.padding(16.dp),
        ) { Text("Abmelden") }
    }
}
