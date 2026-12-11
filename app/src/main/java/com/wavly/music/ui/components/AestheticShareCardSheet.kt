package com.wavly.music.ui.components

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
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
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.text.style.TextOverflow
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

private enum class EditorialCardStyle(val label: String, val swatchColor: Color) {
    GLASS("Glass", Color(0xFF2B2B34)),
    POSTER("Poster", Color(0xFF52525B)),
    PAPER("Paper", Color(0xFFF2EFE9)),
    OBSIDIAN("Obsidian", Color(0xFF0D0D10)),
}

private enum class EditorialCardFormat(val label: String, val w: Int, val h: Int) {
    STORY("Story 9:16", 1080, 1920),
    SQUARE("Square 1:1", 1080, 1080),
}

/**
 * Clean Editorial Music Share Card Studio (Android):
 * 4 museum-grade layouts (Glass, Poster, Paper, Obsidian) with real blurred artwork backdrop
 * and sharp Swiss/Apple typography — zero fake progress bars, zero cartoon gimmicks.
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

    var style by remember { mutableStateOf(EditorialCardStyle.GLASS) }
    var format by remember { mutableStateOf(EditorialCardFormat.STORY) }
    var coverBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var previewBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var sharing by remember { mutableStateOf(false) }

    LaunchedEffect(song.videoId, song.thumbnailUrl) {
        coverBitmap = withContext(Dispatchers.IO) { loadArtworkBitmap(song.thumbnailUrl) }
    }

    LaunchedEffect(song.videoId, coverBitmap, style, format) {
        previewBitmap = withContext(Dispatchers.Default) {
            renderEditorialAndroidCard(song, coverBitmap, style, format)
        }
    }

    val surfaceBg = MaterialTheme.colorScheme.surface
    val onSurface = MaterialTheme.colorScheme.onSurface
    val secondaryInk = MaterialTheme.colorScheme.onSurfaceVariant

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = surfaceBg,
        contentColor = onSurface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp, vertical = 4.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = song.title,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                color = onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = song.artist.ifBlank { "Wavly" },
                style = MaterialTheme.typography.bodySmall,
                color = secondaryInk,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )

            Spacer(Modifier.height(14.dp))

            // Clean preview stage
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(330.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(Color.Black.copy(alpha = 0.45f)),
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
                            .clip(RoundedCornerShape(12.dp))
                            .aspectRatio(format.w.toFloat() / format.h.toFloat()),
                    )
                } else {
                    CircularProgressIndicator(modifier = Modifier.size(24.dp))
                }
            }

            Spacer(Modifier.height(14.dp))

            // Format segmented bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(onSurface.copy(alpha = 0.06f))
                    .padding(4.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                EditorialCardFormat.entries.forEach { opt ->
                    val active = format == opt
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(9.dp))
                            .background(if (active) onSurface.copy(alpha = 0.14f) else Color.Transparent)
                            .clickable { format = opt }
                            .padding(vertical = 8.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = opt.label,
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (active) onSurface else secondaryInk,
                        )
                    }
                }
            }

            Spacer(Modifier.height(10.dp))

            // 4 minimal style chips with swatches
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                EditorialCardStyle.entries.forEach { opt ->
                    val active = style == opt
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(11.dp))
                            .background(if (active) onSurface.copy(alpha = 0.12f) else onSurface.copy(alpha = 0.04f))
                            .border(
                                1.dp,
                                if (active) onSurface.copy(alpha = 0.32f) else onSurface.copy(alpha = 0.08f),
                                RoundedCornerShape(11.dp),
                            )
                            .clickable { style = opt }
                            .padding(vertical = 9.dp, horizontal = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.Center,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(11.dp)
                                .clip(CircleShape)
                                .background(opt.swatchColor)
                                .border(0.5.dp, Color.White.copy(alpha = 0.3f), CircleShape),
                        )
                        Spacer(Modifier.width(5.dp))
                        Text(
                            text = opt.label,
                            style = MaterialTheme.typography.labelSmall,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (active) onSurface else secondaryInk,
                            maxLines = 1,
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
                                FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", outFile)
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
                            Toast.makeText(context, "Gagal menyiapkan gambar.", Toast.LENGTH_SHORT).show()
                        }
                    }
                },
                enabled = previewBitmap != null && !sharing,
                colors = ButtonDefaults.buttonColors(containerColor = onSurface, contentColor = surfaceBg),
                shape = RoundedCornerShape(999.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(46.dp),
            ) {
                Icon(Icons.Rounded.IosShare, contentDescription = null, modifier = Modifier.size(17.dp))
                Spacer(Modifier.width(8.dp))
                Text(if (sharing) "Menyiapkan…" else "Share Card", fontWeight = FontWeight.SemiBold)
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
                    .height(42.dp),
            ) {
                Icon(Icons.Rounded.Link, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text("Share Link")
            }

            Spacer(Modifier.height(14.dp))
        }
    }
}

private fun loadArtworkBitmap(rawUrl: String?): Bitmap? {
    if (rawUrl.isNullOrBlank()) return null
    val hiRes = rawUrl
        .replace(Regex("=w\\d+-h\\d+[^&]*"), "=w800-h800-l90-rj")
        .replace(Regex("=s\\d+[^&]*"), "=s800")
    return runCatching {
        URL(hiRes).openStream().use { BitmapFactory.decodeStream(it) }
    }.getOrNull()
}

private data class CoverTones(val dark: Int, val mid: Int, val bottom: Int)

private fun sampleTones(bmp: Bitmap?): CoverTones {
    if (bmp == null) return CoverTones(0xFF141418.toInt(), 0xFF2E2E36.toInt(), 0xFF0E0E12.toInt())
    val scaled = Bitmap.createScaledBitmap(bmp, 24, 24, true)
    var rAll = 0L; var gAll = 0L; var bAll = 0L; var nAll = 0
    var rBot = 0L; var gBot = 0L; var bBot = 0L; var nBot = 0
    for (y in 0 until 24) {
        for (x in 0 until 24) {
            val px = scaled.getPixel(x, y)
            val r = android.graphics.Color.red(px)
            val g = android.graphics.Color.green(px)
            val b = android.graphics.Color.blue(px)
            rAll += r; gAll += g; bAll += b; nAll++
            if (y >= 18) { rBot += r; gBot += g; bBot += b; nBot++ }
        }
    }
    if (scaled != bmp) scaled.recycle()
    val ar = (rAll / max(1, nAll)).toInt()
    val ag = (gAll / max(1, nAll)).toInt()
    val ab = (bAll / max(1, nAll)).toInt()
    val br = (rBot / max(1, nBot)).toInt()
    val bg = (gBot / max(1, nBot)).toInt()
    val bb = (bBot / max(1, nBot)).toInt()
    return CoverTones(
        dark = android.graphics.Color.rgb((ar * 0.24).toInt().coerceIn(8, 56), (ag * 0.24).toInt().coerceIn(8, 56), (ab * 0.26).toInt().coerceIn(10, 62)),
        mid = android.graphics.Color.rgb((ar * 0.6).toInt().coerceIn(20, 140), (ag * 0.6).toInt().coerceIn(20, 140), (ab * 0.64).toInt().coerceIn(22, 150)),
        bottom = android.graphics.Color.rgb((br * 0.2).toInt().coerceIn(8, 46), (bg * 0.2).toInt().coerceIn(8, 46), (bb * 0.22).toInt().coerceIn(10, 52)),
    )
}

private fun withAlpha(color: Int, alpha: Int): Int =
    android.graphics.Color.argb(
        alpha.coerceIn(0, 255),
        android.graphics.Color.red(color),
        android.graphics.Color.green(color),
        android.graphics.Color.blue(color),
    )

/** Fast optical blur by downsampling + 2 box-blur passes + smooth bilinear upscale. */
private fun createSoftBlurredBackdrop(src: Bitmap, outW: Int, outH: Int): Bitmap {
    val smallW = 48
    val smallH = (smallW * (outH.toFloat() / outW)).toInt().coerceAtLeast(48)
    val small = Bitmap.createScaledBitmap(src, smallW, smallH, true)
    val pix = IntArray(smallW * smallH)
    small.getPixels(pix, 0, smallW, 0, 0, smallW, smallH)
    val tmp = IntArray(pix.size)
    repeat(3) {
        // Horizontal 5-tap pass
        for (y in 0 until smallH) {
            for (x in 0 until smallW) {
                var r = 0; var g = 0; var b = 0; var c = 0
                for (dx in -2..2) {
                    val nx = (x + dx).coerceIn(0, smallW - 1)
                    val p = pix[y * smallW + nx]
                    r += android.graphics.Color.red(p)
                    g += android.graphics.Color.green(p)
                    b += android.graphics.Color.blue(p)
                    c++
                }
                tmp[y * smallW + x] = android.graphics.Color.rgb(r / c, g / c, b / c)
            }
        }
        // Vertical 5-tap pass
        for (y in 0 until smallH) {
            for (x in 0 until smallW) {
                var r = 0; var g = 0; var b = 0; var c = 0
                for (dy in -2..2) {
                    val ny = (y + dy).coerceIn(0, smallH - 1)
                    val p = tmp[ny * smallW + x]
                    r += android.graphics.Color.red(p)
                    g += android.graphics.Color.green(p)
                    b += android.graphics.Color.blue(p)
                    c++
                }
                pix[y * smallW + x] = android.graphics.Color.rgb(r / c, g / c, b / c)
            }
        }
    }
    small.setPixels(pix, 0, smallW, 0, 0, smallW, smallH)
    return small
}

private fun drawCenterCropped(canvas: Canvas, bmp: Bitmap, dst: RectF, paint: Paint) {
    val srcRatio = bmp.width.toFloat() / max(1, bmp.height)
    val dstRatio = dst.width() / max(1f, dst.height())
    val srcRect = if (srcRatio > dstRatio) {
        val sw = (bmp.height * dstRatio).toInt()
        val sx = (bmp.width - sw) / 2
        Rect(sx, 0, sx + sw, bmp.height)
    } else {
        val sh = (bmp.width / dstRatio).toInt()
        val sy = (bmp.height - sh) / 2
        Rect(0, sy, bmp.width, sy + sh)
    }
    canvas.drawBitmap(bmp, srcRect, dst, paint)
}

private fun drawWordmark(canvas: Canvas, x: Float, y: Float, width: Float, light: Boolean, rightText: String?) {
    val leftPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = if (light) 0xB8FFFFFF.toInt() else 0xAD141418.toInt()
        textSize = 22f
        letterSpacing = 0.14f
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
    }
    canvas.drawText("WAVLY", x, y, leftPaint)
    if (!rightText.isNullOrBlank()) {
        val rightPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = if (light) 0x70FFFFFF else 0x6B141418
            textSize = 20f
            textAlign = Paint.Align.RIGHT
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
        }
        val clean = if (rightText.length > 32) rightText.take(31) + "…" else rightText
        canvas.drawText(clean, x + width, y, rightPaint)
    }
}

private fun renderEditorialAndroidCard(
    song: Song,
    cover: Bitmap?,
    style: EditorialCardStyle,
    format: EditorialCardFormat,
): Bitmap {
    val w = format.w
    val h = format.h
    val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(out)
    val tones = sampleTones(cover)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    val artistText = song.artist.ifBlank { "Wavly" }
    val albumText = song.albumName
    val isStory = format == EditorialCardFormat.STORY

    when (style) {
        EditorialCardStyle.POSTER -> {
            paint.color = tones.bottom
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            val heroH = if (isStory) h * 0.74f else h * 0.78f
            val heroRect = RectF(0f, 0f, w.toFloat(), heroH)
            if (cover != null) {
                drawCenterCropped(canvas, cover, heroRect, paint)
            } else {
                paint.color = tones.mid
                canvas.drawRect(heroRect, paint)
            }
            paint.shader = LinearGradient(
                0f, heroH * 0.34f, 0f, heroH + 60f,
                intArrayOf(
                    withAlpha(tones.bottom, 0),
                    withAlpha(tones.bottom, 82),
                    withAlpha(tones.bottom, 224),
                    tones.bottom,
                ),
                floatArrayOf(0f, 0.45f, 0.78f, 1f),
                Shader.TileMode.CLAMP,
            )
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            paint.shader = null

            val padX = 82f
            val contentW = (w - padX * 2).toInt()
            val footerY = h - if (isStory) 96f else 58f

            val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                color = android.graphics.Color.WHITE
                textSize = if (isStory) 66f else 52f
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            }
            val titleLayout = StaticLayout.Builder.obtain(song.title, 0, song.title.length, titlePaint, contentW).setMaxLines(2).build()
            val artistPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                color = 0xB8FFFFFF.toInt()
                textSize = if (isStory) 35f else 29f
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
            }
            val artistLayout = StaticLayout.Builder.obtain(artistText, 0, artistText.length, artistPaint, contentW).setMaxLines(1).build()

            val artistY = footerY - if (isStory) 124f else 90f
            val titleY = artistY - titleLayout.height - 14f
            canvas.save(); canvas.translate(padX, titleY); titleLayout.draw(canvas); canvas.restore()
            canvas.save(); canvas.translate(padX, artistY); artistLayout.draw(canvas); canvas.restore()

            paint.color = 0x24FFFFFF
            canvas.drawRect(padX, footerY - 38f, padX + contentW, footerY - 36.5f, paint)
            drawWordmark(canvas, padX, footerY, contentW.toFloat(), light = true, rightText = albumText)
        }

        EditorialCardStyle.GLASS -> {
            paint.color = tones.dark
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            if (cover != null) {
                val blurred = createSoftBlurredBackdrop(cover, w, h)
                canvas.drawBitmap(blurred, null, RectF(-40f, -40f, w + 40f, h + 40f), paint)
                blurred.recycle()
                paint.shader = LinearGradient(
                    0f, 0f, 0f, h.toFloat(),
                    intArrayOf(0x28000000, 0x48000000, 0x84000000.toInt()),
                    floatArrayOf(0f, 0.5f, 1f),
                    Shader.TileMode.CLAMP,
                )
                canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
                paint.shader = null
            }

            val cardW = if (isStory) 840f else 880f
            val innerPad = 48f
            val artSize = if (isStory) cardW - innerPad * 2f else 520f
            val cardH = if (isStory) artSize + 300f else 880f
            val cardX = (w - cardW) / 2f
            val cardY = (h - cardH) / 2f
            val cardRect = RectF(cardX, cardY, cardX + cardW, cardY + cardH)

            paint.style = Paint.Style.FILL
            paint.color = 0x70121216
            canvas.drawRoundRect(cardRect, 40f, 40f, paint)
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = 1.5f
            paint.color = 0x2EFFFFFF
            canvas.drawRoundRect(cardRect, 40f, 40f, paint)
            paint.style = Paint.Style.FILL

            val artX = if (isStory) cardX + innerPad else (w - artSize) / 2f
            val artY = cardY + innerPad
            val artRect = RectF(artX, artY, artX + artSize, artY + artSize)
            canvas.save()
            canvas.clipPath(Path().apply { addRoundRect(artRect, 24f, 24f, Path.Direction.CW) })
            if (cover != null) drawCenterCropped(canvas, cover, artRect, paint)
            else { paint.color = tones.mid; canvas.drawRect(artRect, paint) }
            canvas.restore()

            val tx = cardX + innerPad
            val tw = (cardW - innerPad * 2f).toInt()
            val ty = artY + artSize + if (isStory) 36f else 30f
            val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                color = android.graphics.Color.WHITE
                textSize = if (isStory) 44f else 38f
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            }
            val titleLayout = StaticLayout.Builder.obtain(song.title, 0, song.title.length, titlePaint, tw).setMaxLines(2).build()
            canvas.save(); canvas.translate(tx, ty); titleLayout.draw(canvas); canvas.restore()

            val artistPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                color = 0xB0FFFFFF.toInt()
                textSize = if (isStory) 30f else 26f
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
            }
            val artistLayout = StaticLayout.Builder.obtain(artistText, 0, artistText.length, artistPaint, tw).setMaxLines(1).build()
            canvas.save(); canvas.translate(tx, ty + titleLayout.height + 8f); artistLayout.draw(canvas); canvas.restore()

            drawWordmark(canvas, tx, cardY + cardH - innerPad + 6f, tw.toFloat(), light = true, rightText = albumText)
        }

        EditorialCardStyle.PAPER, EditorialCardStyle.OBSIDIAN -> {
            val isLight = style == EditorialCardStyle.PAPER
            paint.color = if (isLight) 0xFFF2EFE9.toInt() else 0xFF0D0D10.toInt()
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)

            val margin = if (isStory) 96f else 86f
            val contentW = w - margin * 2f
            val artSize = if (isStory) contentW else 580f
            val artX = if (isStory) margin else (w - artSize) / 2f
            val artY = if (isStory) 220f else 88f
            val artRect = RectF(artX, artY, artX + artSize, artY + artSize)

            canvas.save()
            canvas.clipPath(Path().apply { addRoundRect(artRect, 16f, 16f, Path.Direction.CW) })
            if (cover != null) drawCenterCropped(canvas, cover, artRect, paint)
            else { paint.color = tones.mid; canvas.drawRect(artRect, paint) }
            canvas.restore()

            paint.style = Paint.Style.STROKE
            paint.strokeWidth = 1.5f
            paint.color = if (isLight) 0x14141418 else 0x17FFFFFF
            canvas.drawRoundRect(artRect, 16f, 16f, paint)
            paint.style = Paint.Style.FILL

            val metaY = artY + artSize + if (isStory) 66f else 42f
            val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                color = if (isLight) 0xFF141418.toInt() else 0xFFF6F6F9.toInt()
                textSize = if (isStory) 54f else 42f
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            }
            val titleLayout = StaticLayout.Builder.obtain(song.title, 0, song.title.length, titlePaint, contentW.toInt()).setMaxLines(2).build()
            canvas.save(); canvas.translate(margin, metaY); titleLayout.draw(canvas); canvas.restore()

            val artistPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
                color = if (isLight) 0x9E141418.toInt() else 0x9EFFFFFF.toInt()
                textSize = if (isStory) 33f else 27f
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
            }
            val artistLayout = StaticLayout.Builder.obtain(artistText, 0, artistText.length, artistPaint, contentW.toInt()).setMaxLines(1).build()
            canvas.save(); canvas.translate(margin, metaY + titleLayout.height + 12f); artistLayout.draw(canvas); canvas.restore()

            val footerY = h - if (isStory) 114f else 62f
            paint.color = if (isLight) 0x1E141418 else 0x1EFFFFFF
            canvas.drawRect(margin, footerY - 38f, margin + contentW, footerY - 36.5f, paint)
            drawWordmark(canvas, margin, footerY, contentW, light = !isLight, rightText = albumText)
        }
    }

    return out
}
