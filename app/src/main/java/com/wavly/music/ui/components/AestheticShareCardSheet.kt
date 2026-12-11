package com.wavly.music.ui.components

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Matrix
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
import androidx.core.graphics.PathParser
import com.wavly.music.data.model.Song
import com.wavly.music.social.WavlySocialRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream
import java.net.URL
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

private enum class ShareCardStyle(val label: String) {
    COLOR("Color"),
    COVER("Cover"),
    LIGHT("Light"),
    DARK("Dark"),
}

private enum class ShareCardFormat(val label: String, val w: Int, val h: Int) {
    CARD("Card", 1080, 1350),
    STORY("Story", 1080, 1920),
    SQUARE("Square", 1080, 1080),
}

private data class AlbumPalette(val top: Int, val bottom: Int, val accent: Int)

private const val WAVLY_R3 = "M 128.40 108.00 L 154.90 74.00 L 174.40 98.00 L 143.40 130.00 Z"
private const val WAVLY_R2 =
    "M 77.90 117.00 L 110.60 71.60 C 117.20 62.20 125.80 60.00 133.20 60.00 C 142.90 60.00 151.20 65.20 158.20 76.00 L 160.90 80.20 C 154.60 79.50 150.00 83.50 146.20 89.60 L 113.20 141.50 L 78.40 147.00 Z"
private const val WAVLY_R1 =
    "M 14.70 91.00 A 23.10 23.10 0 1 1 53.80 67.20 L 97.60 133.60 C 102.20 139.80 107.80 141.50 113.20 140.20 C 108.40 148.00 100.60 156.30 90.80 159.80 C 85.80 161.30 80.20 161.50 74.70 160.50 C 64.90 158.60 56.70 153.20 50.30 144.00 Z"
private const val WAVLY_NOTE =
    "M 182.80 97.20 L 182.80 24.00 C 182.80 15.20 188.80 10.60 196.80 10.60 C 200.80 10.60 205.00 12.20 211.00 15.40 L 235.60 28.60 C 247.60 35.20 253.20 44.00 253.20 57.50 L 253.20 73.00 C 253.20 81.60 251.40 88.60 248.20 94.20 C 248.20 82.40 245.60 72.40 235.90 66.00 C 229.90 62.20 218.60 57.60 200.50 50.50 L 199.90 111.50 C 199.90 134.20 187.40 150.50 168.90 150.50 C 152.20 150.50 139.90 138.00 139.90 121.80 C 139.90 105.60 152.40 93.00 168.90 93.00 C 174.40 93.00 178.90 94.50 182.80 97.20 Z"

/**
 * Music-native Share Card Studio (Android):
 * Spotify/Apple-Music dominant-color card, full-bleed Cover, Light, and Dark studio sleeves
 * with the authentic official Wavly wave-and-note brand mark rendered onto PNG.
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

    var style by remember { mutableStateOf(ShareCardStyle.COLOR) }
    var format by remember { mutableStateOf(ShareCardFormat.CARD) }
    var coverBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var palette by remember { mutableStateOf(AlbumPalette(0xFF2C2C36.toInt(), 0xFF101016.toInt(), 0xFF40404E.toInt())) }
    var previewBitmap by remember { mutableStateOf<Bitmap?>(null) }
    var sharing by remember { mutableStateOf(false) }

    LaunchedEffect(song.videoId, song.thumbnailUrl) {
        val loaded = withContext(Dispatchers.IO) { loadArtworkBitmap(song.thumbnailUrl) }
        coverBitmap = loaded
        palette = extractAlbumPalette(loaded)
    }

    LaunchedEffect(song.videoId, coverBitmap, palette, style, format) {
        previewBitmap = withContext(Dispatchers.Default) {
            renderAndroidMusicCard(song, coverBitmap, palette, style, format)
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

            // Responsive preview stage
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(310.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(Color.Black.copy(alpha = 0.42f)),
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

            // Format segmented control (Card / Story / Square)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(onSurface.copy(alpha = 0.06f))
                    .padding(4.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                ShareCardFormat.entries.forEach { opt ->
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

            Spacer(Modifier.height(14.dp))

            // 4 minimal color swatches (Spotify/IG story style)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceEvenly,
            ) {
                ShareCardStyle.entries.forEach { opt ->
                    val active = style == opt
                    val swatch = when (opt) {
                        ShareCardStyle.COLOR -> Color(palette.top)
                        ShareCardStyle.COVER -> Color(palette.accent)
                        ShareCardStyle.LIGHT -> Color(0xFFF6F5F1)
                        ShareCardStyle.DARK -> Color(0xFF0A0A0D)
                    }
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier
                            .clip(RoundedCornerShape(10.dp))
                            .clickable { style = opt }
                            .padding(horizontal = 10.dp, vertical = 4.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(34.dp)
                                .clip(CircleShape)
                                .background(swatch)
                                .border(
                                    width = if (active) 2.dp else 1.dp,
                                    color = if (active) onSurface else onSurface.copy(alpha = 0.2f),
                                    shape = CircleShape,
                                ),
                        )
                        Spacer(Modifier.height(5.dp))
                        Text(
                            text = opt.label,
                            style = MaterialTheme.typography.labelSmall,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (active) onSurface else secondaryInk,
                        )
                    }
                }
            }

            Spacer(Modifier.height(16.dp))

            // Single clean action row
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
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
                        .weight(1f)
                        .height(46.dp),
                ) {
                    Icon(Icons.Rounded.IosShare, contentDescription = null, modifier = Modifier.size(17.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(if (sharing) "Menyiapkan…" else "Share Card", fontWeight = FontWeight.SemiBold)
                }

                Box(
                    modifier = Modifier
                        .size(46.dp)
                        .clip(CircleShape)
                        .background(onSurface.copy(alpha = 0.09f))
                        .clickable {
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
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Rounded.Link, contentDescription = "Share Link", tint = onSurface, modifier = Modifier.size(20.dp))
                }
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

private fun rgbToHsl(r: Int, g: Int, b: Int): FloatArray {
    val rn = r / 255f
    val gn = g / 255f
    val bn = b / 255f
    val mx = max(rn, max(gn, bn))
    val mn = min(rn, min(gn, bn))
    val l = (mx + mn) / 2f
    if (mx == mn) return floatArrayOf(0f, 0f, l)
    val d = mx - mn
    val s = if (l > 0.5f) d / (2f - mx - mn) else d / (mx + mn)
    val h = when (mx) {
        rn -> ((gn - bn) / d + if (gn < bn) 6f else 0f) / 6f
        gn -> ((bn - rn) / d + 2f) / 6f
        else -> ((rn - gn) / d + 4f) / 6f
    }
    return floatArrayOf(h, s, l)
}

private fun hslToRgbInt(h: Float, s: Float, l: Float): Int {
    if (s == 0f) {
        val v = (l * 255f).toInt().coerceIn(0, 255)
        return android.graphics.Color.rgb(v, v, v)
    }
    val q = if (l < 0.5f) l * (1f + s) else l + s - l * s
    val p = 2f * l - q
    fun hue2rgb(tIn: Float): Float {
        var t = tIn
        if (t < 0f) t += 1f
        if (t > 1f) t -= 1f
        return when {
            t < 1f / 6f -> p + (q - p) * 6f * t
            t < 0.5f -> q
            t < 2f / 3f -> p + (q - p) * (2f / 3f - t) * 6f
            else -> p
        }
    }
    val r = (hue2rgb(h + 1f / 3f) * 255f).toInt().coerceIn(0, 255)
    val g = (hue2rgb(h) * 255f).toInt().coerceIn(0, 255)
    val b = (hue2rgb(h - 1f / 3f) * 255f).toInt().coerceIn(0, 255)
    return android.graphics.Color.rgb(r, g, b)
}

private fun extractAlbumPalette(bmp: Bitmap?): AlbumPalette {
    if (bmp == null) return AlbumPalette(0xFF2C2C36.toInt(), 0xFF101016.toInt(), 0xFF40404E.toInt())
    val scaled = Bitmap.createScaledBitmap(bmp, 28, 28, true)
    val bw = FloatArray(18)
    val br = FloatArray(18)
    val bg = FloatArray(18)
    val bb = FloatArray(18)
    var avgR = 0L
    var avgG = 0L
    var avgB = 0L
    var n = 0
    for (y in 0 until 28) {
        for (x in 0 until 28) {
            val px = scaled.getPixel(x, y)
            val r = android.graphics.Color.red(px)
            val g = android.graphics.Color.green(px)
            val b = android.graphics.Color.blue(px)
            avgR += r; avgG += g; avgB += b; n++
            val hsl = rgbToHsl(r, g, b)
            val lum = hsl[2]
            if (lum < 0.08f || lum > 0.92f) continue
            val sat = hsl[1]
            val w = (0.15f + sat * sat * 2.4f) * (1f - abs(lum - 0.48f) * 0.9f)
            val idx = (hsl[0] * 18f).toInt().coerceIn(0, 17)
            bw[idx] += w; br[idx] += r * w; bg[idx] += g * w; bb[idx] += b * w
        }
    }
    if (scaled != bmp) scaled.recycle()
    var bestIdx = 0
    for (i in 1 until 18) if (bw[i] > bw[bestIdx]) bestIdx = i
    val baseR = if (bw[bestIdx] > 0.5f) (br[bestIdx] / bw[bestIdx]).toInt() else (avgR / max(1, n)).toInt()
    val baseG = if (bw[bestIdx] > 0.5f) (bg[bestIdx] / bw[bestIdx]).toInt() else (avgG / max(1, n)).toInt()
    val baseB = if (bw[bestIdx] > 0.5f) (bb[bestIdx] / bw[bestIdx]).toInt() else (avgB / max(1, n)).toInt()
    val hsl = rgbToHsl(baseR, baseG, baseB)
    val richSat = if (hsl[1] < 0.08f) hsl[1] * 0.6f else (hsl[1] * 0.95f).coerceIn(0.28f, 0.68f)
    val topL = (hsl[2] * 0.78f).coerceIn(0.22f, 0.42f)
    val botL = (topL * 0.42f).coerceAtLeast(0.09f)
    val accL = (topL + 0.12f).coerceAtMost(0.56f)
    return AlbumPalette(
        top = hslToRgbInt(hsl[0], richSat, topL),
        bottom = hslToRgbInt(hsl[0], (richSat * 0.88f).coerceAtMost(0.58f), botL),
        accent = hslToRgbInt(hsl[0], (richSat * 1.1f).coerceAtMost(0.75f), accL),
    )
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

private fun drawWavlyBrandFooter(
    canvas: Canvas,
    x: Float,
    centerY: Float,
    width: Float,
    lightInk: Boolean,
    albumName: String?,
) {
    val markW = 42f
    val scale = markW / 264f
    val markH = 172f * scale
    val ink = if (lightInk) 0xE0FFFFFF.toInt() else 0xDB121216.toInt()
    val inkMid = if (lightInk) 0xADFFFFFF.toInt() else 0xA6121216.toInt()
    val inkSoft = if (lightInk) 0x7AFFFFFF else 0x7A121216

    val matrix = Matrix().apply {
        setScale(scale, scale)
        postTranslate(x, centerY - markH / 2f)
    }
    val logoPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    runCatching {
        listOf(WAVLY_R3 to inkSoft, WAVLY_R2 to inkMid, WAVLY_R1 to ink, WAVLY_NOTE to ink).forEach { (d, col) ->
            val p = PathParser.createPathFromPathData(d)
            if (p != null) {
                p.transform(matrix)
                logoPaint.color = col
                canvas.drawPath(p, logoPaint)
            }
        }
    }

    val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = ink
        textSize = 26f
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
    }
    val fm = textPaint.fontMetrics
    val baseline = centerY - (fm.ascent + fm.descent) / 2f
    canvas.drawText("Wavly", x + markW + 12f, baseline, textPaint)

    if (!albumName.isNullOrBlank()) {
        val rightPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = if (lightInk) 0x85FFFFFF.toInt() else 0x7A121216
            textSize = 21f
            textAlign = Paint.Align.RIGHT
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
        }
        val clean = if (albumName.length > 30) albumName.take(29) + "…" else albumName
        canvas.drawText(clean, x + width, baseline, rightPaint)
    }
}

private fun renderAndroidMusicCard(
    song: Song,
    cover: Bitmap?,
    palette: AlbumPalette,
    style: ShareCardStyle,
    format: ShareCardFormat,
): Bitmap {
    val w = format.w
    val h = format.h
    val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(out)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    val artistText = song.artist.ifBlank { "Wavly" }
    val albumText = song.albumName
    val isStory = format == ShareCardFormat.STORY
    val isCard = format == ShareCardFormat.CARD

    if (style == ShareCardStyle.COVER) {
        paint.color = palette.bottom
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
        if (cover != null) {
            drawCenterCropped(canvas, cover, RectF(0f, 0f, w.toFloat(), h.toFloat()), paint)
        } else {
            paint.shader = LinearGradient(0f, 0f, 0f, h.toFloat(), palette.top, palette.bottom, Shader.TileMode.CLAMP)
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            paint.shader = null
        }
        paint.shader = LinearGradient(
            0f, h * 0.42f, 0f, h.toFloat(),
            intArrayOf(0x00000000, 0x61000000, 0xD1000000.toInt(), 0xF0000000.toInt()),
            floatArrayOf(0f, 0.42f, 0.78f, 1f),
            Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
        paint.shader = null

        val padX = 76f
        val contentW = (w - padX * 2f).toInt()
        val footerY = h - if (isStory) 96f else 62f

        val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.WHITE
            textSize = if (isStory) 66f else if (isCard) 58f else 50f
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        }
        val titleLayout = StaticLayout.Builder.obtain(song.title, 0, song.title.length, titlePaint, contentW).setMaxLines(2).build()
        val artistPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            color = 0xC7FFFFFF.toInt()
            textSize = if (isStory) 35f else if (isCard) 32f else 28f
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
        }
        val artistLayout = StaticLayout.Builder.obtain(artistText, 0, artistText.length, artistPaint, contentW).setMaxLines(1).build()

        val artistY = footerY - if (isStory) 108f else 88f
        val titleY = artistY - titleLayout.height - 12f
        canvas.save(); canvas.translate(padX, titleY); titleLayout.draw(canvas); canvas.restore()
        canvas.save(); canvas.translate(padX, artistY); artistLayout.draw(canvas); canvas.restore()
        drawWavlyBrandFooter(canvas, padX, footerY, contentW.toFloat(), lightInk = true, albumName = albumText)
        return out
    }

    // COLOR (Spotify/Apple Music tinted card), LIGHT, or DARK
    val isLight = style == ShareCardStyle.LIGHT
    when (style) {
        ShareCardStyle.LIGHT -> {
            paint.color = 0xFFF6F5F1.toInt()
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
        }
        ShareCardStyle.DARK -> {
            paint.color = 0xFF0A0A0D.toInt()
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
        }
        else -> {
            paint.shader = LinearGradient(0f, 0f, 0f, h.toFloat(), palette.top, palette.bottom, Shader.TileMode.CLAMP)
            canvas.drawRect(0f, 0f, w.toFloat(), h.toFloat(), paint)
            paint.shader = null
        }
    }

    val padX = if (format == ShareCardFormat.SQUARE) 88f else 84f
    val contentW = w - padX * 2f
    val artSize = if (format == ShareCardFormat.SQUARE) 660f else contentW
    val artX = (w - artSize) / 2f
    val artY = if (isStory) 310f else if (isCard) 84f else 68f
    val artRadius = if (format == ShareCardFormat.SQUARE) 18f else 22f
    val artRect = RectF(artX, artY, artX + artSize, artY + artSize)

    canvas.save()
    canvas.clipPath(Path().apply { addRoundRect(artRect, artRadius, artRadius, Path.Direction.CW) })
    if (cover != null) drawCenterCropped(canvas, cover, artRect, paint)
    else {
        paint.color = palette.accent
        canvas.drawRect(artRect, paint)
    }
    canvas.restore()

    paint.style = Paint.Style.STROKE
    paint.strokeWidth = 1.5f
    paint.color = if (isLight) 0x14121216 else 0x1FFFFFFF
    canvas.drawRoundRect(artRect, artRadius, artRadius, paint)
    paint.style = Paint.Style.FILL

    val textX = artX
    val textW = artSize.toInt()
    val metaY = artY + artSize + if (isStory) 54f else if (isCard) 42f else 34f

    val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        color = if (isLight) 0xFF121216.toInt() else android.graphics.Color.WHITE
        textSize = if (isStory) 54f else if (isCard) 48f else 40f
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
    }
    val titleLayout = StaticLayout.Builder.obtain(song.title, 0, song.title.length, titlePaint, textW).setMaxLines(2).build()
    canvas.save(); canvas.translate(textX, metaY); titleLayout.draw(canvas); canvas.restore()

    val artistPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        color = if (isLight) 0x9E121216.toInt() else 0xB8FFFFFF.toInt()
        textSize = if (isStory) 33f else if (isCard) 30f else 26f
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
    }
    val artistLayout = StaticLayout.Builder.obtain(artistText, 0, artistText.length, artistPaint, textW).setMaxLines(1).build()
    canvas.save(); canvas.translate(textX, metaY + titleLayout.height + 10f); artistLayout.draw(canvas); canvas.restore()

    val footerY = h - if (isStory) 104f else if (isCard) 62f else 56f
    drawWavlyBrandFooter(canvas, textX, footerY, textW.toFloat(), lightInk = !isLight, albumName = albumText)
    return out
}
