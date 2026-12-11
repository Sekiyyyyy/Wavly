package com.wavly.music.ui.components

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.widget.Toast
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.IosShare
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import com.wavly.music.data.model.Song
import com.wavly.music.social.WavlySocialRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream
import java.net.URL
import kotlin.math.max
import kotlin.math.min

private enum class ShareCardTheme(val label: String) {
    OBSIDIAN("Obsidian"),
    LIQUID("Liquid Aura"),
    VINYL("Vinyl"),
}

private enum class ShareCardFormat(val label: String, val w: Int, val h: Int) {
    STORY("Story 9:16", 1080, 1920),
    SQUARE("Square 1:1", 1080, 1080),
}

/**
 * Native Android Aesthetic Music Share Card Studio:
 * Renders a crisp 1080px Obsidian & Sonic Glass share card with adaptive artwork colors
 * and opens Android's native Share Sheet directly for IG Story / WA Status / Apps.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AestheticShareCardSheet(
    song: Song,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    var theme by remember { mutableStateOf(ShareCardTheme.OBSIDIAN) }
    var format by remember { mutableStateOf(ShareCardFormat.STORY) }
    var coverBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var previewBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var sharing by remember { mutableStateOf(false) }

    LaunchedEffect(song.videoId, song.thumbnailUrl) {
        coverBitmap = withContext(Dispatchers.IO) {
            loadArtworkBitmap(song.thumbnailUrl)
        }
    }

    LaunchedEffect(song.videoId, coverBitmap, theme, format) {
        val rendered = withContext(Dispatchers.Default) {
            renderShareCardBitmap(song, coverBitmap, theme, format)
        }
        previewBitmap = rendered
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = Color(0xFF121218),
        contentColor = Color.White,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp, vertical = 6.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = "Share Music Card",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                color = Color.White,
            )
            Text(
                text = "Siap bagikan ke IG Story, WA Status, atau salin link",
                style = MaterialTheme.typography.bodySmall,
                color = Color(0xFF9A9AB2),
            )

            Spacer(Modifier.height(14.dp))

            // Preview card stage
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(320.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .background(Color(0xFF09090D))
                    .border(1.dp, Color.White.copy(alpha = 0.08f), RoundedCornerShape(20.dp)),
                contentAlignment = Alignment.Center,
            ) {
                val bmp = previewBitmap
                if (bmp != null) {
                    Image(
                        bitmap = bmp.asImageBitmap(),
                        contentDescription = song.title,
                        contentScale = ContentScale.Fit,
                        modifier = Modifier
                            .padding(12.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .aspectRatio(format.w.toFloat() / format.h.toFloat()),
                    )
                } else {
                    CircularProgressIndicator(modifier = Modifier.size(28.dp), color = Color(0xFFFA2D48))
                }
            }

            Spacer(Modifier.height(14.dp))

            // Format chips
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                ShareCardFormat.entries.forEach { opt ->
                    val active = format == opt
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (active) Color(0x33FA2D48) else Color.White.copy(alpha = 0.06f))
                            .border(
                                1.dp,
                                if (active) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.10f),
                                RoundedCornerShape(12.dp),
                            )
                            .clickable { format = opt }
                            .padding(vertical = 9.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = opt.label,
                            style = MaterialTheme.typography.labelLarge,
                            color = if (active) Color.White else Color(0xFFB4B4C6),
                        )
                    }
                }
            }

            Spacer(Modifier.height(8.dp))

            // Theme chips
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                ShareCardTheme.entries.forEach { opt ->
                    val active = theme == opt
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (active) Color(0x33FA2D48) else Color.White.copy(alpha = 0.06f))
                            .border(
                                1.dp,
                                if (active) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.10f),
                                RoundedCornerShape(12.dp),
                            )
                            .clickable { theme = opt }
                            .padding(vertical = 9.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = opt.label,
                            style = MaterialTheme.typography.labelMedium,
                            color = if (active) Color.White else Color(0xFFB4B4C6),
                        )
                    }
                }
            }

            Spacer(Modifier.height(16.dp))

            Button(
                onClick = {
                    val bmp = previewBitmap ?: return@Button
                    sharing = true
                    scope.launch {
                        val uri = withContext(Dispatchers.IO) {
                            runCatching {
                                val dir = File(context.cacheDir, "shared").apply { mkdirs() }
                                val outFile = File(dir, "wavly_share_card.png")
                                FileOutputStream(outFile).use { fos ->
                                    bmp.compress(Bitmap.CompressFormat.PNG, 96, fos)
                                }
                                FileProvider.getUriForFile(
                                    context,
                                    "${context.packageName}.fileprovider",
                                    outFile,
                                )
                            }.getOrNull()
                        }
                        sharing = false
                        if (uri != null) {
                            val shareIntent = Intent(Intent.ACTION_SEND).apply {
                                type = "image/png"
                                putExtra(Intent.EXTRA_STREAM, uri)
                                putExtra(
                                    Intent.EXTRA_TEXT,
                                    "${song.title} — ${song.artist}\n${WavlySocialRepository.PUBLIC_WEB_ORIGIN}/track/${song.videoId}",
                                )
                                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            }
                            context.startActivity(Intent.createChooser(shareIntent, song.title))
                            onDismiss()
                        } else {
                            Toast.makeText(context, "Gagal menyiapkan gambar share.", Toast.LENGTH_SHORT).show()
                        }
                    }
                },
                enabled = previewBitmap != null && !sharing,
                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                shape = RoundedCornerShape(999.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp),
            ) {
                Icon(Icons.Rounded.IosShare, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text(if (sharing) "Menyiapkan…" else "Share Aesthetic Card", fontWeight = FontWeight.Bold)
            }

            Spacer(Modifier.height(8.dp))

            OutlinedButton(
                onClick = {
                    val sendIntent = Intent(Intent.ACTION_SEND).apply {
                        type = "text/plain"
                        putExtra(
                            Intent.EXTRA_TEXT,
                            "${song.title} — ${song.artist}\n${WavlySocialRepository.PUBLIC_WEB_ORIGIN}/track/${song.videoId}",
                        )
                    }
                    context.startActivity(Intent.createChooser(sendIntent, song.title))
                    onDismiss()
                },
                shape = RoundedCornerShape(999.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(44.dp),
            ) {
                Icon(Icons.Rounded.Link, contentDescription = null, modifier = Modifier.size(17.dp), tint = Color.White)
                Spacer(Modifier.width(8.dp))
                Text("Share Link Lagu Saja", color = Color.White)
            }

            Spacer(Modifier.height(14.dp))
        }
    }
}

private fun loadArtworkBitmap(rawUrl: String?): Bitmap? {
    if (rawUrl.isNullOrBlank()) return null
    val hiRes = rawUrl
        .replace(Regex("=w\\d+-h\\d+[^&]*"), "=w640-h640-l90-rj")
        .replace(Regex("=s\\d+[^&]*"), "=s640")
    return runCatching {
        URL(hiRes).openStream().use { stream ->
            BitmapFactory.decodeStream(stream)
        }
    }.getOrNull()
}

private data class CardPalette(val primary: Int, val secondary: Int, val deep: Int)

private fun extractAndroidPalette(bmp: Bitmap?): CardPalette {
    if (bmp == null) {
        return CardPalette(
            primary = android.graphics.Color.rgb(250, 45, 72),
            secondary = android.graphics.Color.rgb(99, 102, 241),
            deep = android.graphics.Color.rgb(14, 14, 22),
        )
    }
    val scaled = Bitmap.createScaledBitmap(bmp, 24, 24, true)
    var bestSat = -1f
    var primary = android.graphics.Color.rgb(250, 45, 72)
    var secondSat = -1f
    var secondary = android.graphics.Color.rgb(110, 90, 230)
    var rSum = 0L
    var gSum = 0L
    var bSum = 0L
    var n = 0
    val hsv = FloatArray(3)
    for (y in 0 until scaled.height) {
        for (x in 0 until scaled.width) {
            val px = scaled.getPixel(x, y)
            val r = android.graphics.Color.red(px)
            val g = android.graphics.Color.green(px)
            val b = android.graphics.Color.blue(px)
            rSum += r; gSum += g; bSum += b; n++
            android.graphics.Color.RGBToHSV(r, g, b, hsv)
            if (hsv[2] < 0.16f || hsv[2] > 0.94f) continue
            if (hsv[1] > bestSat) {
                bestSat = hsv[1]
                primary = android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], min(1f, hsv[1] * 1.2f), max(0.65f, hsv[2])))
            } else if (hsv[1] > secondSat) {
                secondSat = hsv[1]
                secondary = android.graphics.Color.HSVToColor(floatArrayOf(hsv[0], min(1f, hsv[1] * 1.15f), max(0.55f, hsv[2])))
            }
        }
    }
    if (scaled != bmp) scaled.recycle()
    val deep = android.graphics.Color.rgb(
        ((rSum / max(1, n)) * 0.16).toInt().coerceIn(8, 36),
        ((gSum / max(1, n)) * 0.16).toInt().coerceIn(8, 36),
        ((bSum / max(1, n)) * 0.22).toInt().coerceIn(12, 46),
    )
    return CardPalette(primary, secondary, deep)
}

private fun withAlpha(color: Int, alpha: Int): Int =
    android.graphics.Color.argb(
        alpha.coerceIn(0, 255),
        android.graphics.Color.red(color),
        android.graphics.Color.green(color),
        android.graphics.Color.blue(color),
    )

private fun renderShareCardBitmap(
    song: Song,
    cover: Bitmap?,
    theme: ShareCardTheme,
    format: ShareCardFormat,
): Bitmap {
    val w = format.w
    val h = format.h
    val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(out)
    val pal = extractAndroidPalette(cover)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG)

    // 1. Background
    when (theme) {
        ShareCardTheme.OBSIDIAN -> {
            paint.shader = LinearGradient(
                0f, 0f, w.toFloat(), h.toFloat(),
                intArrayOf(pal.deep, 0xFF0B0B12.toInt(), 0xFF07070B.toInt()),
                floatArrayOf(0f, 0.55f, 1f),
                Shader.TileMode.CLAMP,
            )
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            paint.shader = RadialGradient(
                w * 0.22f, h * 0.20f, w * 0.85f,
                intArrayOf(withAlpha(pal.primary, 150), withAlpha(pal.primary, 36), 0x00000000),
                floatArrayOf(0f, 0.55f, 1f),
                Shader.TileMode.CLAMP,
            )
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            paint.shader = RadialGradient(
                w * 0.85f, h * 0.78f, w * 0.80f,
                intArrayOf(withAlpha(pal.secondary, 130), withAlpha(pal.secondary, 28), 0x00000000),
                floatArrayOf(0f, 0.6f, 1f),
                Shader.TileMode.CLAMP,
            )
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
        }
        ShareCardTheme.LIQUID -> {
            paint.shader = LinearGradient(
                0f, 0f, w.toFloat(), h.toFloat(),
                intArrayOf(withAlpha(pal.primary, 225), withAlpha(pal.secondary, 200), pal.deep),
                floatArrayOf(0f, 0.52f, 1f),
                Shader.TileMode.CLAMP,
            )
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            paint.shader = null
            paint.color = 0x5206060C
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
        }
        ShareCardTheme.VINYL -> {
            paint.shader = null
            paint.color = 0xFF0C0C10.toInt()
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            paint.shader = RadialGradient(
                w * 0.5f, h * 0.28f, w * 0.85f,
                intArrayOf(withAlpha(pal.primary, 75), 0x00000000),
                null,
                Shader.TileMode.CLAMP,
            )
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
        }
    }

    // 2. Glass Card Frame
    val padX = if (format == ShareCardFormat.STORY) 84f else 74f
    val cardW = w - padX * 2f
    val cardY = if (format == ShareCardFormat.STORY) 260f else 74f
    val cardH = if (format == ShareCardFormat.STORY) 1380f else h - 148f
    val cardRect = RectF(padX, cardY, padX + cardW, cardY + cardH)
    val radius = if (theme == ShareCardTheme.VINYL) 38f else 48f

    paint.shader = null
    paint.style = Paint.Style.FILL
    paint.color = when (theme) {
        ShareCardTheme.OBSIDIAN -> 0xCC161620.toInt()
        ShareCardTheme.LIQUID -> 0x580A0A12.toInt()
        ShareCardTheme.VINYL -> 0x10FFFFFF
    }
    canvas.drawRoundRect(cardRect, radius, radius, paint)

    paint.style = Paint.Style.STROKE
    paint.strokeWidth = 2.5f
    paint.color = when (theme) {
        ShareCardTheme.LIQUID -> 0x40FFFFFF
        else -> 0x26FFFFFF
    }
    canvas.drawRoundRect(cardRect, radius, radius, paint)
    paint.style = Paint.Style.FILL

    // 3. Album Art (+ Vinyl disc in Vinyl mode)
    val innerPad = 64f
    val contentX = padX + innerPad
    val contentW = cardW - innerPad * 2f
    val artSize = if (format == ShareCardFormat.STORY) contentW else 540f
    val artX = if (format == ShareCardFormat.STORY) {
        contentX
    } else {
        padX + (cardW - artSize) / 2f - if (theme == ShareCardTheme.VINYL) 46f else 0f
    }
    val artY = cardY + if (format == ShareCardFormat.STORY) innerPad + 16f else 62f

    if (theme == ShareCardTheme.VINYL) {
        val cx = artX + artSize * 0.88f
        val cy = artY + artSize / 2f
        val rDisc = artSize * 0.44f
        paint.color = 0xFF15151C.toInt()
        canvas.drawCircle(cx, cy, rDisc, paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 2f
        paint.color = 0x18FFFFFF
        var gr = rDisc * 0.45f
        while (gr < rDisc * 0.94f) {
            canvas.drawCircle(cx, cy, gr, paint)
            gr += 18f
        }
        paint.style = Paint.Style.FILL
        paint.color = pal.primary
        canvas.drawCircle(cx, cy, rDisc * 0.27f, paint)
        paint.color = 0xFF0C0C10.toInt()
        canvas.drawCircle(cx, cy, rDisc * 0.06f, paint)
    }

    val artRect = RectF(artX, artY, artX + artSize, artY + artSize)
    canvas.save()
    val clipPath = Path().apply { addRoundRect(artRect, 32f, 32f, Path.Direction.CW) }
    canvas.clipPath(clipPath)
    if (cover != null) {
        canvas.drawBitmap(cover, Rect(0, 0, cover.width, cover.height), artRect, paint)
    } else {
        paint.shader = LinearGradient(
            artX, artY, artX + artSize, artY + artSize,
            pal.primary, pal.secondary, Shader.TileMode.CLAMP,
        )
        canvas.drawRect(artRect, paint)
        paint.shader = null
    }
    canvas.restore()

    paint.style = Paint.Style.STROKE
    paint.strokeWidth = 2f
    paint.color = 0x2BFFFFFF
    canvas.drawRoundRect(artRect, 32f, 32f, paint)
    paint.style = Paint.Style.FILL

    // 4. Title & Artist
    val metaY = artY + artSize + if (format == ShareCardFormat.STORY) 64f else 44f
    val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        color = android.graphics.Color.WHITE
        textSize = if (format == ShareCardFormat.STORY) 54f else 44f
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
    }
    val titleLayout = StaticLayout.Builder
        .obtain(song.title, 0, song.title.length, titlePaint, contentW.toInt())
        .setMaxLines(2)
        .setAlignment(Layout.Alignment.ALIGN_NORMAL)
        .build()
    canvas.save()
    canvas.translate(contentX, metaY)
    titleLayout.draw(canvas)
    canvas.restore()

    val artistY = metaY + titleLayout.height + 14f
    val artistPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xB8FFFFFF.toInt()
        textSize = if (format == ShareCardFormat.STORY) 34f else 28f
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
    }
    val artistText = song.artist.ifBlank { "Wavly Music" }
    val artistLayout = StaticLayout.Builder
        .obtain(artistText, 0, artistText.length, artistPaint, contentW.toInt())
        .setMaxLines(1)
        .build()
    canvas.save()
    canvas.translate(contentX, artistY)
    artistLayout.draw(canvas)
    canvas.restore()

    if (format == ShareCardFormat.STORY) {
        val barY = artistY + artistLayout.height + 64f
        paint.color = 0x28FFFFFF
        canvas.drawRoundRect(RectF(contentX, barY, contentX + contentW, barY + 8f), 4f, 4f, paint)
        paint.color = 0xE6FFFFFF.toInt()
        canvas.drawRoundRect(RectF(contentX, barY, contentX + contentW * 0.44f, barY + 8f), 4f, 4f, paint)
    }

    // 5. Wavly Sonic Footer
    val footerY = cardY + cardH - innerPad - 12f
    val bars = intArrayOf(12, 24, 16, 30, 18, 12)
    bars.forEachIndexed { idx, bh ->
        paint.color = if (idx % 2 == 0) pal.primary else 0xD4FFFFFF.toInt()
        val bx = contentX + idx * 11f
        canvas.drawRoundRect(RectF(bx, footerY - bh / 2f, bx + 5.5f, footerY + bh / 2f), 3f, 3f, paint)
    }
    val brandPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0xF2FFFFFF.toInt()
        textSize = 29f
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
    }
    canvas.drawText("Wavly", contentX + bars.size * 11f + 14f, footerY + 10f, brandPaint)

    val urlPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = 0x85FFFFFF.toInt()
        textSize = 21f
        textAlign = Paint.Align.RIGHT
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
    }
    canvas.drawText("wavly-web.vercel.app", contentX + contentW, footerY + 8f, urlPaint)

    return out
}
