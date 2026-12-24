package com.n3ri.blossom.neu

import android.content.Context
import com.n3ri.blossom.container

fun createNeuApi(context: Context): NeuApi = with(context.container) {
    HttpApi(http, { settings.server }, auth::accessToken, { auth.logout(revoke = false) }, { bereich.current })
}
