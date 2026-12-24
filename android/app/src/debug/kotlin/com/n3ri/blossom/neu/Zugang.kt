package com.n3ri.blossom.neu

import android.content.Context
import com.n3ri.blossom.container

/** Debug-Build: Beispieldaten, bis der Server die neuen Endpunkte hat. */
fun createNeuApi(context: Context): NeuApi = fakeApi(context, workspace = { context.container.bereich.current })
