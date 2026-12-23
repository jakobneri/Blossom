package com.n3ri.blossom.neu

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.n3ri.blossom.R

/** Abläufe im Code in Alltagssprache (ADR 0027): die Liste, oder mit [id] ein Ablauf als Kette von Schritten. */
@Composable
internal fun Wege(api: NeuApi, store: Vorrat, id: String?, ground: Paint, go: (Ziel) -> Unit) {
    if (id == null) {
        Load(store, "wege", ground, { api.wege() }) { list ->
            Page(ground) {
                Title(stringResource(R.string.neu_flows_title), ground)
                if (list.isEmpty()) Text(stringResource(R.string.neu_flows_none), color = ground.ink, fontSize = 17.sp)
                for (weg in list) {
                    val card = Paint(ground.ink, ground.ground)
                    Column(
                        Modifier.fillMaxWidth().padding(vertical = 6.dp).heightIn(min = 48.dp)
                            .background(card.ground)
                            .clickable(role = Role.Button) { go(Ziel.Wege(weg.id)) }
                            .padding(horizontal = 18.dp, vertical = 14.dp),
                    ) {
                        Text(weg.title, color = card.ink, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                        Text(weg.summary, color = card.ink, fontSize = 16.sp)
                        Text(
                            stringResource(R.string.neu_flows_count, weg.steps, weg.gaps),
                            Modifier.padding(top = 8.dp), color = card.ink.copy(alpha = 0.75f), fontSize = 14.sp,
                        )
                    }
                }
            }
        }
        return
    }
    Load(store, "weg:$id", ground, { api.weg(id) }) { weg ->
        Page(ground) {
            Title(weg.title, ground)
            Text(weg.summary, color = ground.ink, fontSize = 18.sp, modifier = Modifier.padding(bottom = 12.dp))
            if (!weg.graphFound) {
                Text(stringResource(R.string.neu_flows_nograph, weg.graph), color = ground.ink.copy(alpha = 0.75f), fontSize = 14.sp)
            }
            weg.steps.forEachIndexed { i, step ->
                StepCard("$i", i + 1, step, ground, small = false)
                for ((j, branch) in step.branches.withIndex()) {
                    Column(Modifier.padding(start = 20.dp, bottom = 8.dp)) {
                        Text(branch.label.uppercase(), color = ground.ink, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                        branch.steps.forEachIndexed { k, s -> StepCard("$i:$j:$k", k + 1, s, ground, small = true) }
                    }
                }
            }
            weg.builtAtCommit?.let {
                Text(
                    stringResource(R.string.neu_flows_as_of, it.take(7)),
                    Modifier.padding(top = 12.dp), color = ground.ink.copy(alpha = 0.75f), fontSize = 14.sp,
                )
            }
        }
    }
}

/** Ein Schritt. Antippen klappt Ort, Signatur und Doku auf. Gestrichelt heißt: Lücke. */
@Composable
private fun StepCard(key: String, number: Int, step: WegStep, ground: Paint, small: Boolean) {
    var open by rememberSaveable(key) { mutableStateOf(false) }
    val gap = step.gap != null
    val ink = ground.ink
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(
            Modifier.size(if (small) 26.dp else 36.dp).background(ink, CircleShape),
            contentAlignment = Alignment.Center,
        ) { Text("$number", color = ground.ground, fontSize = if (small) 13.sp else 15.sp, fontWeight = FontWeight.ExtraBold) }
        Column(Modifier.weight(1f)) {
            Column(
                Modifier.fillMaxWidth().heightIn(min = 48.dp)
                    .then(if (gap) Modifier.drawBehind {
                        drawRect(ink, Offset.Zero, Size(size.width, size.height), style = Stroke(4f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(14f, 10f))))
                    } else Modifier.border(2.dp, ink))
                    .clickable(role = Role.Button) { open = !open }
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            ) {
                Text(step.title, color = ink, fontSize = 17.sp, fontWeight = FontWeight.Bold)
                step.symbol?.let { Text(it, color = ink.copy(alpha = 0.8f), fontSize = 13.sp, fontFamily = FontFamily.Monospace) }
                if (gap) Text(stringResource(R.string.neu_flows_gap), color = ink.copy(alpha = 0.7f), fontSize = 13.sp)
            }
            if (open) {
                Column(Modifier.fillMaxWidth().background(ink).padding(12.dp)) {
                    step.file?.let { f ->
                        Text(f + (step.line?.let { ":$it" } ?: ""), color = ground.ground, fontSize = 13.sp, fontFamily = FontFamily.Monospace)
                    }
                    step.signature?.let { Text(it, Modifier.padding(top = 6.dp), color = ground.ground, fontSize = 13.sp, fontFamily = FontFamily.Monospace) }
                    Text(
                        step.doc ?: step.note ?: stringResource(R.string.neu_flows_nodoc),
                        Modifier.padding(top = 6.dp), color = ground.ground, fontSize = 15.sp,
                    )
                    if (step.doc != null) step.note?.let { Text(it, Modifier.padding(top = 6.dp), color = ground.ground, fontSize = 15.sp) }
                    step.gap?.let { Text(it, Modifier.padding(top = 6.dp), color = ground.ground, fontSize = 15.sp) }
                }
            }
        }
    }
}
