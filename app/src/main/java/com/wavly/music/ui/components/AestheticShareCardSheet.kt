package com.wavly.music.ui.components

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import coil3.imageLoader
import coil3.request.ImageRequest
import com.wavly.music.data.lyrics.LyricsRepository
import com.wavly.music.data.model.Song
import com.wavly.music.data.settings.AppSettings
import com.wavly.music.social.WavlySocialRepository
import com.wavly.music.ui.graphics.forPixelAccess
import com.wavly.music.ui.graphics.toImageBitmap
import com.wavly.music.ui.share.SongCard
import com.wavly.music.ui.share.SongCardFormat
import com.wavly.music.ui.share.SongCardPicture
import com.wavly.music.ui.share.SongCardStyle
import com.wavly.music.ui.share.drawSongCard
import com.wavly.music.ui.share.rememberSongCardFonts
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream

/**
 * A song as a picture to share, in the four styles of the web and Windows apps. The preview is the
 * very picture that is shared ([drawSongCard]).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AestheticShareCardSheet(
    song: Song,
    /** Where the song is while it plays, for the style that shows a player. */
    positionMs: Long,
    durationMs: Long,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val fonts = rememberSongCardFonts()

    var style by remember { mutableStateOf(SongCardStyle.Aura) }
    var format by remember { mutableStateOf(SongCardFormat.Card) }
    var words by remember { mutableStateOf(emptyList<String>()) }
    var chosen by remember { mutableStateOf(emptyList<Int>()) }
    var choosing by remember { mutableStateOf(false) }
    var picture by remember { mutableStateOf<SongCardPicture?>(null) }
    var samples by remember { mutableStateOf(emptyList<ImageBitmap>()) }
    var preview by remember { mutableStateOf<ImageBitmap?>(null) }
    var drawn by remember { mutableStateOf<SongCard?>(null) }
    var sharing by remember { mutableStateOf(false) }

    val card = SongCard(
        song.title, song.artist.ifBlank { "Wavly" }, song.albumName.orEmpty(),
        positionMs, durationMs, style, format, chosen.map(words::get),
    )

    LaunchedEffect(song.videoId, song.thumbnailUrl) {
        val cover = loadCover(context, song.thumbnailUrl)
        picture = withContext(Dispatchers.Default) { SongCardPicture(cover) }
    }
    LaunchedEffect(card, picture, fonts) {
        val from = picture ?: return@LaunchedEffect
        preview = withContext(Dispatchers.Default) { drawSongCard(card, from, fonts) }
        drawn = card
    }
    LaunchedEffect(picture, fonts) {
        val from = picture ?: return@LaunchedEffect
        samples = withContext(Dispatchers.Default) {
            SongCardStyle.entries.map { drawSongCard(card.copy(style = it, format = SongCardFormat.Card, lines = emptyList()), from, fonts, scale = 0.2f) }
        }
    }
    LaunchedEffect(song.videoId) { words = loadWords(song, durationMs) }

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
                .verticalScroll(rememberScrollState())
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

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(310.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(Color.Black.copy(alpha = 0.42f)),
                contentAlignment = Alignment.Center,
            ) {
                preview?.let {
                    Image(
                        bitmap = it,
                        contentDescription = song.title,
                        contentScale = ContentScale.Fit,
                        modifier = Modifier
                            .padding(12.dp)
                            .aspectRatio(it.width.toFloat() / it.height, matchHeightConstraintsFirst = true),
                    )
                } ?: CircularProgressIndicator(modifier = Modifier.size(24.dp))
            }

            Spacer(Modifier.height(14.dp))

            if (choosing) {
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(172.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(onSurface.copy(alpha = 0.05f))
                        .padding(4.dp),
                ) {
                    itemsIndexed(words) { index, line ->
                        val on = index in chosen
                        Text(
                            text = line,
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (on) surfaceBg else onSurface,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(9.dp))
                                .background(if (on) onSurface else Color.Transparent)
                                .clickable {
                                    // The oldest makes room for one more. They stay in the order they are sung.
                                    chosen = if (on) chosen - index else (chosen.takeLast(SongCard.MOST_LINES - 1) + index).sorted()
                                }
                                .padding(horizontal = 10.dp, vertical = 9.dp),
                        )
                    }
                }
            } else {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(onSurface.copy(alpha = 0.06f))
                        .padding(4.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    SongCardFormat.entries.forEach { opt ->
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
                                text = opt.name,
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                                color = if (active) onSurface else secondaryInk,
                            )
                        }
                    }
                }

                Spacer(Modifier.height(12.dp))

                // Small ones of the cards themselves.
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceEvenly,
                ) {
                    SongCardStyle.entries.forEach { opt ->
                        val active = style == opt
                        val shape = RoundedCornerShape(8.dp)
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            modifier = Modifier.clip(shape).clickable { style = opt }.padding(4.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(width = 64.dp, height = 80.dp)
                                    .clip(shape)
                                    .background(onSurface.copy(alpha = 0.08f))
                                    .border(if (active) 2.dp else 1.dp, if (active) onSurface else onSurface.copy(alpha = 0.15f), shape),
                            ) {
                                samples.getOrNull(opt.ordinal)?.let {
                                    Image(it, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.padding(if (active) 4.dp else 1.dp).clip(RoundedCornerShape(5.dp)))
                                }
                            }
                            Spacer(Modifier.height(5.dp))
                            Text(
                                text = opt.name,
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                                color = if (active) onSurface else secondaryInk,
                            )
                        }
                    }
                }
            }

            if (words.isNotEmpty()) {
                Spacer(Modifier.height(10.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    val count = if (chosen.isEmpty()) "Add lyrics" else "Lyrics, ${chosen.size} of ${SongCard.MOST_LINES}"
                    WordChip(if (choosing) "Done" else count, filled = choosing) { choosing = !choosing }
                    if (chosen.isNotEmpty()) WordChip("Clear", filled = false) { chosen = emptyList() }
                }
            }

            Spacer(Modifier.height(16.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = {
                        val bmp = preview?.asAndroidBitmap() ?: return@Button
                        sharing = true
                        scope.launch {
                            val uri = withContext(Dispatchers.IO) {
                                runCatching {
                                    val dir = File(context.cacheDir, "shared").apply { mkdirs() }
                                    val outFile = File(dir, "wavly_share_card.png")
                                    FileOutputStream(outFile).use { fos ->
                                        bmp.compress(Bitmap.CompressFormat.PNG, 100, fos)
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
                    enabled = drawn == card && !sharing,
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

@Composable
private fun WordChip(label: String, filled: Boolean, onClick: () -> Unit) {
    val ink = MaterialTheme.colorScheme.onSurface
    Text(
        text = label,
        style = MaterialTheme.typography.labelMedium,
        fontWeight = FontWeight.SemiBold,
        color = if (filled) MaterialTheme.colorScheme.surface else ink,
        modifier = Modifier
            .clip(CircleShape)
            .background(if (filled) ink else ink.copy(alpha = 0.09f))
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
    )
}

private suspend fun loadCover(context: Context, url: String?): ImageBitmap? {
    val large = url?.takeIf(String::isNotBlank)
        ?.replace(Regex("=w\\d+-h\\d+[^&]*"), "=w1200-h1200-l90-rj")
        ?.replace(Regex("=s\\d+[^&]*"), "=s1200")
        ?: return null
    val request = ImageRequest.Builder(context).data(large).size(1200).forPixelAccess().build()
    return context.imageLoader.execute(request).image?.toImageBitmap()
}

/** The lines somebody can choose from: from the sources the player asks, and none if lyrics are off. */
private suspend fun loadWords(song: Song, durationMs: Long): List<String> {
    if (!AppSettings.syncedLyrics.value || durationMs <= 0) return emptyList()
    val found = try {
        LyricsRepository.lyrics(
            videoId = song.videoId,
            title = song.title,
            artist = song.artist,
            durationMs = durationMs,
            album = song.albumName,
            sources = AppSettings.lyricsSources.value,
            order = AppSettings.lyricsSourceOrder.value,
        )
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }
    return found?.lines.orEmpty().map { it.text.trim() }.filter { it.length > 1 }
}
