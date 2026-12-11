package com.wavly.music.ui.components

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Base64
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowBack
import androidx.compose.material.icons.rounded.BookmarkAdd
import androidx.compose.material.icons.rounded.CameraAlt
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.IosShare
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.PersonAdd
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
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
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.AsyncImage
import com.wavly.music.auth.SupabaseAuthManager
import com.wavly.music.data.model.Song
import com.wavly.music.data.spotify.LocalPlaylist
import com.wavly.music.data.spotify.LocalPlaylistStore
import com.wavly.music.social.WavlyFollowStats
import com.wavly.music.social.WavlySharedPlaylist
import com.wavly.music.social.WavlySocialRepository
import com.wavly.music.social.WavlyUserProfile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import kotlin.math.min

private enum class ProfileViewMode { MAIN, EDIT, SEARCH_PEOPLE, FOLLOWERS, FOLLOWING }

/**
 * Full-screen immersive native Android Profile screen matching Wavly's Apple Music /
 * Liquid Glass aesthetic: full-bleed blurred/banner hero fading into system background,
 * gallery photo picker for custom Avatar & Banner, horizontal Following circle shelf,
 * borderless Playlists grid, dedicated People Search, and zero manual Sync buttons.
 */
@Composable
fun WavlyProfileScreen(
    initialUsername: String? = null,
    onSignInWithGoogle: () -> Unit,
    onPlaySongs: (List<Song>, Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    val session by SupabaseAuthManager.session.collectAsStateWithLifecycle()
    val myProfile by WavlySocialRepository.myProfile.collectAsStateWithLifecycle()
    val localPlaylists by LocalPlaylistStore.playlists.collectAsStateWithLifecycle()

    var mode by remember { mutableStateOf(ProfileViewMode.MAIN) }
    var inspectedUser by remember { mutableStateOf<WavlyUserProfile?>(null) }
    var followStats by remember { mutableStateOf(WavlyFollowStats()) }
    var followingList by remember { mutableStateOf<List<WavlyUserProfile>>(emptyList()) }
    var followersList by remember { mutableStateOf<List<WavlyUserProfile>>(emptyList()) }
    var publicPlaylists by remember { mutableStateOf<List<WavlySharedPlaylist>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var followBusy by remember { mutableStateOf(false) }

    val activeProfile = inspectedUser ?: myProfile
    val isOwnProfile = activeProfile == null || activeProfile.userId == session?.userId

    BackHandler {
        when {
            mode != ProfileViewMode.MAIN -> mode = ProfileViewMode.MAIN
            !isOwnProfile && session != null && initialUsername.isNullOrBlank() -> inspectedUser = myProfile
            else -> onDismiss()
        }
    }

    LaunchedEffect(initialUsername, session?.userId) {
        loading = true
        val target = if (!initialUsername.isNullOrBlank()) {
            WavlySocialRepository.fetchProfileByUsername(initialUsername)
        } else {
            WavlySocialRepository.ensureMyProfile()
        }
        inspectedUser = target
        loading = false
    }

    LaunchedEffect(activeProfile?.userId) {
        val uid = activeProfile?.userId ?: return@LaunchedEffect
        followStats = WavlySocialRepository.fetchFollowStats(uid)
        publicPlaylists = WavlySocialRepository.fetchPublicPlaylistsByOwner(uid)
        followingList = WavlySocialRepository.listFollowProfiles(uid, followers = false)
    }

    LaunchedEffect(mode, activeProfile?.userId) {
        val uid = activeProfile?.userId ?: return@LaunchedEffect
        if (mode == ProfileViewMode.FOLLOWERS) {
            followersList = WavlySocialRepository.listFollowProfiles(uid, followers = true)
        } else if (mode == ProfileViewMode.FOLLOWING) {
            followingList = WavlySocialRepository.listFollowProfiles(uid, followers = false)
        }
    }

    val bgColor = MaterialTheme.colorScheme.background
    val onBg = MaterialTheme.colorScheme.onBackground
    val secondaryInk = MaterialTheme.colorScheme.onSurfaceVariant
    val primaryAccent = MaterialTheme.colorScheme.primary

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(bgColor),
    ) {
        when (mode) {
            ProfileViewMode.SEARCH_PEOPLE -> {
                PeopleSearchScreen(
                    myUserId = session?.userId,
                    onSelectUser = { user ->
                        inspectedUser = user
                        mode = ProfileViewMode.MAIN
                    },
                    onBack = { mode = ProfileViewMode.MAIN },
                )
            }

            ProfileViewMode.FOLLOWERS, ProfileViewMode.FOLLOWING -> {
                val isFollowers = mode == ProfileViewMode.FOLLOWERS
                FollowListScreen(
                    title = if (isFollowers) "Followers" else "Following",
                    users = if (isFollowers) followersList else followingList,
                    onSelectUser = { user ->
                        inspectedUser = user
                        mode = ProfileViewMode.MAIN
                    },
                    onBack = { mode = ProfileViewMode.MAIN },
                )
            }

            ProfileViewMode.EDIT -> {
                val editable = activeProfile ?: session?.let {
                    WavlyUserProfile(
                        userId = it.userId,
                        username = WavlySocialRepository.normalizeUsername(it.email.substringBefore('@')).ifBlank { "wavly" },
                        displayName = it.name,
                        avatarUrl = it.avatarUrl,
                    )
                }
                if (editable != null) {
                    EditProfileFullScreen(
                        profile = editable,
                        onSaved = { updated ->
                            inspectedUser = updated
                            mode = ProfileViewMode.MAIN
                            Toast.makeText(context, "Profil disimpan", Toast.LENGTH_SHORT).show()
                        },
                        onBack = { mode = ProfileViewMode.MAIN },
                    )
                } else {
                    mode = ProfileViewMode.MAIN
                }
            }

            ProfileViewMode.MAIN -> {
                if (session == null && isOwnProfile) {
                    // Clean signed-out state
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .statusBarsPadding()
                            .navigationBarsPadding()
                            .padding(horizontal = 28.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Text(
                            text = "Sign in to Wavly",
                            style = MaterialTheme.typography.headlineMedium,
                            fontWeight = FontWeight.Bold,
                            color = onBg,
                        )
                        Spacer(Modifier.height(10.dp))
                        Text(
                            text = "Liked songs, playlist, dan histori kamu tersinkron otomatis antara HP dan laptop — plus profil publik & follow teman.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = secondaryInk,
                            textAlign = TextAlign.Center,
                        )
                        Spacer(Modifier.height(24.dp))
                        Button(
                            onClick = {
                                onDismiss()
                                onSignInWithGoogle()
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = onBg, contentColor = bgColor),
                            shape = RoundedCornerShape(999.dp),
                            contentPadding = PaddingValues(horizontal = 28.dp, vertical = 12.dp),
                        ) {
                            Text("Continue with Google", fontWeight = FontWeight.SemiBold)
                        }
                    }

                    // Top close button
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .statusBarsPadding()
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                    ) {
                        GlassCircleButton(icon = Icons.Rounded.ArrowBack, contentDescription = "Back", onClick = onDismiss)
                    }
                } else if (loading) {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = primaryAccent)
                    }
                } else {
                    val displayProfile = activeProfile ?: session?.let {
                        WavlyUserProfile(
                            userId = it.userId,
                            username = WavlySocialRepository.normalizeUsername(it.email.substringBefore('@')).ifBlank { "wavly" },
                            displayName = it.name,
                            avatarUrl = it.avatarUrl,
                        )
                    }

                    if (displayProfile == null) {
                        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            Text("Profil tidak ditemukan", color = secondaryInk)
                        }
                    } else {
                        val playlistCount = if (isOwnProfile) localPlaylists.size else publicPlaylists.size

                        LazyColumn(
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(bottom = 110.dp),
                        ) {
                            // 1. Full-Bleed Edge-to-Edge Apple Music Hero Header
                            item {
                                Box(modifier = Modifier.fillMaxWidth()) {
                                    // Atmospheric full-bleed banner or blurred avatar wash
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .height(275.dp),
                                    ) {
                                        if (!displayProfile.bannerUrl.isNullOrBlank()) {
                                            WavlyRemoteOrDataImage(
                                                src = displayProfile.bannerUrl,
                                                contentDescription = null,
                                                modifier = Modifier.fillMaxSize(),
                                            )
                                        } else if (!displayProfile.avatarUrl.isNullOrBlank()) {
                                            WavlyRemoteOrDataImage(
                                                src = displayProfile.avatarUrl,
                                                contentDescription = null,
                                                modifier = Modifier
                                                    .fillMaxSize()
                                                    .blur(36.dp),
                                            )
                                        } else {
                                            Box(
                                                modifier = Modifier
                                                    .fillMaxSize()
                                                    .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.45f)),
                                            )
                                        }
                                        // Smooth scrim melting into system background
                                        Box(
                                            modifier = Modifier
                                                .fillMaxSize()
                                                .background(
                                                    Brush.verticalGradient(
                                                        0f to Color.Black.copy(alpha = 0.28f),
                                                        0.55f to bgColor.copy(alpha = 0.72f),
                                                        1f to bgColor,
                                                    ),
                                                ),
                                        )
                                    }

                                    // Profile identity centered gracefully over fade
                                    Column(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .statusBarsPadding()
                                            .padding(top = 64.dp, start = 24.dp, end = 24.dp),
                                        horizontalAlignment = Alignment.CenterHorizontally,
                                    ) {
                                        Box(
                                            modifier = Modifier
                                                .size(108.dp)
                                                .clip(CircleShape)
                                                .background(MaterialTheme.colorScheme.surfaceVariant)
                                                .border(1.5.dp, Color.White.copy(alpha = 0.16f), CircleShape)
                                                .clickable(enabled = isOwnProfile) { mode = ProfileViewMode.EDIT },
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            ProfileAvatarContent(displayProfile.avatarUrl, displayProfile.displayName, 108.dp)
                                        }

                                        Spacer(Modifier.height(14.dp))
                                        Text(
                                            text = displayProfile.displayName,
                                            style = MaterialTheme.typography.headlineSmall,
                                            fontWeight = FontWeight.Bold,
                                            color = onBg,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        Text(
                                            text = "@${displayProfile.username}",
                                            style = MaterialTheme.typography.bodySmall,
                                            color = secondaryInk,
                                        )

                                        if (displayProfile.bio.isNotBlank()) {
                                            Spacer(Modifier.height(8.dp))
                                            Text(
                                                text = displayProfile.bio,
                                                style = MaterialTheme.typography.bodyMedium,
                                                color = onBg.copy(alpha = 0.78f),
                                                textAlign = TextAlign.Center,
                                                maxLines = 3,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }

                                        Spacer(Modifier.height(14.dp))
                                        // Clean inline Apple-style metrics
                                        Row(
                                            horizontalArrangement = Arrangement.spacedBy(18.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            MetricStat(
                                                value = followStats.followersCount.toString(),
                                                label = "Followers",
                                                onClick = { mode = ProfileViewMode.FOLLOWERS },
                                            )
                                            MetricStat(
                                                value = followStats.followingCount.toString(),
                                                label = "Following",
                                                onClick = { mode = ProfileViewMode.FOLLOWING },
                                            )
                                            MetricStat(
                                                value = playlistCount.toString(),
                                                label = "Playlists",
                                                onClick = null,
                                            )
                                        }

                                        Spacer(Modifier.height(18.dp))

                                        if (isOwnProfile) {
                                            Box(
                                                modifier = Modifier
                                                    .clip(RoundedCornerShape(999.dp))
                                                    .background(onBg.copy(alpha = 0.10f))
                                                    .clickable { mode = ProfileViewMode.EDIT }
                                                    .padding(horizontal = 24.dp, vertical = 10.dp),
                                            ) {
                                                Text(
                                                    text = "Edit Profile",
                                                    style = MaterialTheme.typography.labelLarge,
                                                    fontWeight = FontWeight.SemiBold,
                                                    color = onBg,
                                                )
                                            }
                                        } else {
                                            val following = followStats.isFollowing
                                            Box(
                                                modifier = Modifier
                                                    .clip(RoundedCornerShape(999.dp))
                                                    .background(if (following) onBg.copy(alpha = 0.12f) else primaryAccent)
                                                    .clickable(enabled = !followBusy) {
                                                        followBusy = true
                                                        val prev = followStats
                                                        val next = !prev.isFollowing
                                                        followStats = prev.copy(
                                                            isFollowing = next,
                                                            followersCount = maxOf(0, prev.followersCount + if (next) 1 else -1),
                                                        )
                                                        scope.launch {
                                                            val res = WavlySocialRepository.toggleFollow(displayProfile.userId, prev.isFollowing)
                                                            followBusy = false
                                                            res.onFailure {
                                                                followStats = prev
                                                                Toast.makeText(context, it.message ?: "Gagal follow", Toast.LENGTH_SHORT).show()
                                                            }
                                                        }
                                                    }
                                                    .padding(horizontal = 28.dp, vertical = 10.dp),
                                            ) {
                                                Row(verticalAlignment = Alignment.CenterVertically) {
                                                    Icon(
                                                        imageVector = if (following) Icons.Rounded.Check else Icons.Rounded.PersonAdd,
                                                        contentDescription = null,
                                                        tint = if (following) onBg else Color.White,
                                                        modifier = Modifier.size(16.dp),
                                                    )
                                                    Spacer(Modifier.width(6.dp))
                                                    Text(
                                                        text = if (following) "Following" else "Follow",
                                                        style = MaterialTheme.typography.labelLarge,
                                                        fontWeight = FontWeight.SemiBold,
                                                        color = if (following) onBg else Color.White,
                                                    )
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // 2. Following Circle Shelf (Native Apple Music Artists style)
                            if (followingList.isNotEmpty()) {
                                item {
                                    Spacer(Modifier.height(26.dp))
                                    Text(
                                        text = "Following",
                                        style = MaterialTheme.typography.titleMedium,
                                        fontWeight = FontWeight.Bold,
                                        color = onBg,
                                        modifier = Modifier.padding(horizontal = 20.dp),
                                    )
                                    Spacer(Modifier.height(12.dp))
                                    LazyRow(
                                        contentPadding = PaddingValues(horizontal = 20.dp),
                                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                                    ) {
                                        items(followingList, key = { it.userId }) { friend ->
                                            Column(
                                                modifier = Modifier
                                                    .width(74.dp)
                                                    .clickable { inspectedUser = friend },
                                                horizontalAlignment = Alignment.CenterHorizontally,
                                            ) {
                                                Box(
                                                    modifier = Modifier
                                                        .size(68.dp)
                                                        .clip(CircleShape)
                                                        .background(MaterialTheme.colorScheme.surfaceVariant),
                                                    contentAlignment = Alignment.Center,
                                                ) {
                                                    ProfileAvatarContent(friend.avatarUrl, friend.displayName, 68.dp)
                                                }
                                                Spacer(Modifier.height(6.dp))
                                                Text(
                                                    text = friend.displayName,
                                                    style = MaterialTheme.typography.labelMedium,
                                                    color = onBg,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                            }
                                        }
                                    }
                                }
                            }

                            // 3. Borderless 2-Column Playlists Grid
                            item {
                                Spacer(Modifier.height(28.dp))
                                Text(
                                    text = if (isOwnProfile) "Playlists" else "Public Playlists",
                                    style = MaterialTheme.typography.titleMedium,
                                    fontWeight = FontWeight.Bold,
                                    color = onBg,
                                    modifier = Modifier.padding(horizontal = 20.dp),
                                )
                                Spacer(Modifier.height(12.dp))
                            }

                            if (isOwnProfile) {
                                if (localPlaylists.isEmpty()) {
                                    item {
                                        Text(
                                            text = "Belum ada playlist.",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = secondaryInk,
                                            modifier = Modifier.padding(horizontal = 20.dp),
                                        )
                                    }
                                } else {
                                    val rows = localPlaylists.chunked(2)
                                    items(rows) { pair ->
                                        Row(
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .padding(horizontal = 20.dp, vertical = 7.dp),
                                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                                        ) {
                                            pair.forEach { pl ->
                                                OwnPlaylistGridTile(
                                                    playlist = pl,
                                                    onPlay = {
                                                        if (pl.songs.isNotEmpty()) {
                                                            onPlaySongs(pl.songs, 0)
                                                            onDismiss()
                                                        }
                                                    },
                                                    onShare = {
                                                        Toast.makeText(context, "Menyiapkan link playlist…", Toast.LENGTH_SHORT).show()
                                                        scope.launch {
                                                            WavlySocialRepository.publishSharedPlaylist(pl).fold(
                                                                onSuccess = { url ->
                                                                    val intent = Intent(Intent.ACTION_SEND).apply {
                                                                        type = "text/plain"
                                                                        putExtra(Intent.EXTRA_TEXT, "${pl.title} — Playlist di Wavly\n$url")
                                                                    }
                                                                    context.startActivity(Intent.createChooser(intent, pl.title))
                                                                },
                                                                onFailure = { err ->
                                                                    Toast.makeText(context, err.message ?: "Gagal share", Toast.LENGTH_LONG).show()
                                                                },
                                                            )
                                                        }
                                                    },
                                                    modifier = Modifier.weight(1f),
                                                )
                                            }
                                            if (pair.size == 1) Spacer(Modifier.weight(1f))
                                        }
                                    }
                                }
                            } else if (publicPlaylists.isEmpty()) {
                                item {
                                    Text(
                                        text = "Belum ada playlist publik.",
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = secondaryInk,
                                        modifier = Modifier.padding(horizontal = 20.dp),
                                    )
                                }
                            } else {
                                val rows = publicPlaylists.chunked(2)
                                items(rows) { pair ->
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(horizontal = 20.dp, vertical = 7.dp),
                                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                                    ) {
                                        pair.forEach { pl ->
                                            PublicPlaylistGridTile(
                                                playlist = pl,
                                                onPlay = {
                                                    if (pl.tracks.isNotEmpty()) {
                                                        onPlaySongs(pl.tracks, 0)
                                                        onDismiss()
                                                    }
                                                },
                                                onSave = {
                                                    LocalPlaylistStore.savePlaylist(pl.name, pl.tracks, pl.description, pl.coverImage)
                                                    Toast.makeText(context, "Disimpan ke Library", Toast.LENGTH_SHORT).show()
                                                },
                                                modifier = Modifier.weight(1f),
                                            )
                                        }
                                        if (pair.size == 1) Spacer(Modifier.weight(1f))
                                    }
                                }
                            }
                        }

                        // Floating translucent top navigation bar
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .statusBarsPadding()
                                .padding(horizontal = 16.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            GlassCircleButton(
                                icon = Icons.Rounded.ArrowBack,
                                contentDescription = "Back",
                                onClick = {
                                    if (!isOwnProfile && session != null && initialUsername.isNullOrBlank()) {
                                        inspectedUser = myProfile
                                    } else {
                                        onDismiss()
                                    }
                                },
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                GlassCircleButton(
                                    icon = Icons.Rounded.Search,
                                    contentDescription = "Find People",
                                    onClick = { mode = ProfileViewMode.SEARCH_PEOPLE },
                                )
                                GlassCircleButton(
                                    icon = Icons.Rounded.IosShare,
                                    contentDescription = "Share Profile",
                                    onClick = {
                                        val url = "${WavlySocialRepository.PUBLIC_WEB_ORIGIN}/u/${displayProfile.username}"
                                        val sendIntent = Intent(Intent.ACTION_SEND).apply {
                                            type = "text/plain"
                                            putExtra(Intent.EXTRA_TEXT, url)
                                        }
                                        context.startActivity(Intent.createChooser(sendIntent, "Share Profile"))
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun GlassCircleButton(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .size(38.dp)
            .clip(CircleShape)
            .background(Color.Black.copy(alpha = 0.42f))
            .border(0.5.dp, Color.White.copy(alpha = 0.16f), CircleShape)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = contentDescription, tint = Color.White, modifier = Modifier.size(19.dp))
    }
}

@Composable
private fun MetricStat(value: String, label: String, onClick: (() -> Unit)?) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = if (onClick != null) Modifier.clickable(onClick = onClick).padding(horizontal = 4.dp) else Modifier.padding(horizontal = 4.dp),
    ) {
        Text(
            text = value,
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.Bold,
            color = MaterialTheme.colorScheme.onBackground,
        )
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun WavlyRemoteOrDataImage(
    src: String,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    contentScale: ContentScale = ContentScale.Crop,
) {
    if (src.startsWith("data:image", ignoreCase = true)) {
        val imageBitmap = remember(src) {
            runCatching {
                val base64Part = src.substringAfter("base64,", missingDelimiterValue = "")
                if (base64Part.isBlank()) return@runCatching null
                val bytes = Base64.decode(base64Part, Base64.DEFAULT)
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
            }.getOrNull()
        }
        if (imageBitmap != null) {
            Image(
                bitmap = imageBitmap,
                contentDescription = contentDescription,
                contentScale = contentScale,
                modifier = modifier,
            )
        }
    } else {
        AsyncImage(
            model = src,
            contentDescription = contentDescription,
            contentScale = contentScale,
            modifier = modifier,
        )
    }
}

@Composable
private fun ProfileAvatarContent(url: String?, name: String, size: Dp) {
    if (!url.isNullOrBlank()) {
        WavlyRemoteOrDataImage(
            src = url,
            contentDescription = name,
            modifier = Modifier.size(size),
        )
    } else {
        Text(
            text = name.take(1).uppercase(),
            fontSize = (size.value * 0.36f).sp,
            fontWeight = FontWeight.Bold,
            color = MaterialTheme.colorScheme.onSurface,
        )
    }
}

@Composable
private fun OwnPlaylistGridTile(
    playlist: LocalPlaylist,
    onPlay: () -> Unit,
    onShare: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val cover = playlist.coverImage ?: playlist.songs.firstOrNull { !it.thumbnailUrl.isNullOrBlank() }?.thumbnailUrl
    Column(modifier = modifier.clickable(onClick = onPlay)) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(RoundedCornerShape(12.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant),
        ) {
            if (!cover.isNullOrBlank()) {
                WavlyRemoteOrDataImage(src = cover, contentDescription = playlist.title, modifier = Modifier.fillMaxSize())
            } else {
                Icon(
                    Icons.Rounded.MusicNote,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(38.dp).align(Alignment.Center),
                )
            }
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(8.dp)
                    .size(32.dp)
                    .clip(CircleShape)
                    .background(Color.Black.copy(alpha = 0.55f))
                    .clickable(onClick = onShare),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.IosShare, contentDescription = "Share Playlist", tint = Color.White, modifier = Modifier.size(15.dp))
            }
        }
        Spacer(Modifier.height(7.dp))
        Text(
            text = playlist.title,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onBackground,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = "${playlist.songs.size} songs",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun PublicPlaylistGridTile(
    playlist: WavlySharedPlaylist,
    onPlay: () -> Unit,
    onSave: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val cover = playlist.coverImage ?: playlist.tracks.firstOrNull { !it.thumbnailUrl.isNullOrBlank() }?.thumbnailUrl
    Column(modifier = modifier.clickable(onClick = onPlay)) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(RoundedCornerShape(12.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant),
        ) {
            if (!cover.isNullOrBlank()) {
                WavlyRemoteOrDataImage(src = cover, contentDescription = playlist.name, modifier = Modifier.fillMaxSize())
            } else {
                Icon(
                    Icons.Rounded.MusicNote,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(38.dp).align(Alignment.Center),
                )
            }
            Box(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(8.dp)
                    .size(32.dp)
                    .clip(CircleShape)
                    .background(Color.Black.copy(alpha = 0.55f))
                    .clickable(onClick = onSave),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.BookmarkAdd, contentDescription = "Save Playlist", tint = Color.White, modifier = Modifier.size(16.dp))
            }
        }
        Spacer(Modifier.height(7.dp))
        Text(
            text = playlist.name,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onBackground,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = "${playlist.tracks.size} songs",
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun EditProfileFullScreen(
    profile: WavlyUserProfile,
    onSaved: (WavlyUserProfile) -> Unit,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val onBg = MaterialTheme.colorScheme.onBackground
    val secondaryInk = MaterialTheme.colorScheme.onSurfaceVariant

    var displayName by remember { mutableStateOf(profile.displayName) }
    var username by remember { mutableStateOf(profile.username) }
    var bio by remember { mutableStateOf(profile.bio) }
    var isPublic by remember { mutableStateOf(profile.isPublic) }
    var avatarUrl by remember { mutableStateOf(profile.avatarUrl) }
    var bannerUrl by remember { mutableStateOf(profile.bannerUrl) }
    var avatarChanged by remember { mutableStateOf(false) }
    var bannerChanged by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) {
            scope.launch {
                val encoded = encodeUriToDataUrl(context, uri, maxW = 360, maxH = 360, quality = 82)
                if (encoded != null) {
                    avatarUrl = encoded
                    avatarChanged = true
                }
            }
        }
    }
    val bannerPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) {
            scope.launch {
                val encoded = encodeUriToDataUrl(context, uri, maxW = 1200, maxH = 420, quality = 78)
                if (encoded != null) {
                    bannerUrl = encoded
                    bannerChanged = true
                }
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState()),
    ) {
        // Minimal iOS-style top bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "Batal",
                style = MaterialTheme.typography.bodyLarge,
                color = secondaryInk,
                modifier = Modifier.clickable(onClick = onBack).padding(4.dp),
            )
            Text(
                text = "Edit Profile",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                color = onBg,
            )
            Text(
                text = if (saving) "…" else "Simpan",
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = FontWeight.Bold,
                color = if (saving) secondaryInk else MaterialTheme.colorScheme.primary,
                modifier = Modifier
                    .clickable(enabled = !saving) {
                        saving = true
                        scope.launch {
                            val res = WavlySocialRepository.updateMyProfile(
                                displayName = displayName,
                                username = username,
                                bio = bio,
                                isPublic = isPublic,
                                avatarUrl = avatarUrl,
                                bannerUrl = bannerUrl,
                                overrideAvatar = avatarChanged,
                                overrideBanner = bannerChanged,
                            )
                            saving = false
                            res.onSuccess(onSaved).onFailure { err ->
                                Toast.makeText(context, err.message ?: "Gagal menyimpan", Toast.LENGTH_LONG).show()
                            }
                        }
                    }
                    .padding(4.dp),
            )
        }

        // Banner & Avatar pickers
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(132.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(MaterialTheme.colorScheme.surfaceVariant)
                    .clickable {
                        bannerPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                    },
            ) {
                if (!bannerUrl.isNullOrBlank()) {
                    WavlyRemoteOrDataImage(src = bannerUrl!!, contentDescription = null, modifier = Modifier.fillMaxSize())
                }
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.28f)),
                    contentAlignment = Alignment.Center,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(Color.Black.copy(alpha = 0.5f))
                            .padding(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Icon(Icons.Rounded.CameraAlt, null, tint = Color.White, modifier = Modifier.size(14.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Header Photo", style = MaterialTheme.typography.labelMedium, color = Color.White)
                    }
                }
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp, vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(72.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.surfaceVariant)
                    .clickable {
                        avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                    },
                contentAlignment = Alignment.Center,
            ) {
                ProfileAvatarContent(avatarUrl, displayName.ifBlank { username }, 72.dp)
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.30f)),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Rounded.CameraAlt, null, tint = Color.White, modifier = Modifier.size(20.dp))
                }
            }
            Spacer(Modifier.width(14.dp))
            Column {
                Text(
                    text = "Ubah Foto Profil",
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.clickable {
                        avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                    },
                )
                Text("Pilih dari galeri HP", style = MaterialTheme.typography.bodySmall, color = secondaryInk)
            }
        }

        HorizontalDivider(color = onBg.copy(alpha = 0.08f))

        // Clean Apple-style form rows (no boxy Material outlines)
        CleanFormRow(label = "Nama", value = displayName, onValueChange = { displayName = it.take(48) }, placeholder = "Nama kamu")
        HorizontalDivider(color = onBg.copy(alpha = 0.08f), modifier = Modifier.padding(start = 20.dp))
        CleanFormRow(
            label = "Username",
            value = username,
            onValueChange = { username = WavlySocialRepository.normalizeUsername(it) },
            placeholder = "username",
            prefix = "@",
        )
        HorizontalDivider(color = onBg.copy(alpha = 0.08f), modifier = Modifier.padding(start = 20.dp))
        CleanFormRow(label = "Bio", value = bio, onValueChange = { bio = it.take(220) }, placeholder = "Tulis bio singkat…", singleLine = false)
        HorizontalDivider(color = onBg.copy(alpha = 0.08f))

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Profil Publik", style = MaterialTheme.typography.bodyLarge, color = onBg)
                Text("Bisa dicari & di-follow via @${username.ifBlank { "username" }}", style = MaterialTheme.typography.bodySmall, color = secondaryInk)
            }
            Switch(checked = isPublic, onCheckedChange = { isPublic = it })
        }
    }
}

@Composable
private fun CleanFormRow(
    label: String,
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    prefix: String = "",
    singleLine: Boolean = true,
) {
    val onBg = MaterialTheme.colorScheme.onBackground
    val secondaryInk = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 15.dp),
        verticalAlignment = if (singleLine) Alignment.CenterVertically else Alignment.Top,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = secondaryInk,
            modifier = Modifier.width(88.dp),
        )
        if (prefix.isNotEmpty()) {
            Text(text = prefix, style = MaterialTheme.typography.bodyLarge, color = secondaryInk)
        }
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = singleLine,
            textStyle = TextStyle(color = onBg, fontSize = 16.sp),
            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
            modifier = Modifier.weight(1f),
            decorationBox = { inner ->
                if (value.isEmpty()) {
                    Text(placeholder, style = MaterialTheme.typography.bodyLarge, color = secondaryInk.copy(alpha = 0.55f))
                }
                inner()
            },
        )
    }
}

@Composable
private fun PeopleSearchScreen(
    myUserId: String?,
    onSelectUser: (WavlyUserProfile) -> Unit,
    onBack: () -> Unit,
) {
    val onBg = MaterialTheme.colorScheme.onBackground
    val secondaryInk = MaterialTheme.colorScheme.onSurfaceVariant
    var query by remember { mutableStateOf("") }
    var results by remember { mutableStateOf<List<WavlyUserProfile>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }

    LaunchedEffect(query, myUserId) {
        loading = true
        if (query.isNotBlank()) delay(220)
        results = WavlySocialRepository.searchProfiles(query, 16).filter { it.userId != myUserId }
        loading = false
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlassCircleButton(icon = Icons.Rounded.ArrowBack, contentDescription = "Back", onClick = onBack)
            Spacer(Modifier.width(10.dp))
            Row(
                modifier = Modifier
                    .weight(1f)
                    .height(42.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(onBg.copy(alpha = 0.08f))
                    .padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Rounded.Search, null, tint = secondaryInk, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                BasicTextField(
                    value = query,
                    onValueChange = { query = it },
                    singleLine = true,
                    textStyle = TextStyle(color = onBg, fontSize = 15.sp),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    modifier = Modifier.weight(1f),
                    decorationBox = { inner ->
                        if (query.isEmpty()) Text("Cari @username atau nama…", color = secondaryInk, fontSize = 15.sp)
                        inner()
                    },
                )
                if (query.isNotEmpty()) {
                    Icon(
                        Icons.Rounded.Close,
                        contentDescription = "Clear",
                        tint = secondaryInk,
                        modifier = Modifier.size(17.dp).clickable { query = "" },
                    )
                }
            }
        }

        if (loading) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = MaterialTheme.colorScheme.primary)
            }
        } else if (results.isEmpty()) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(
                    if (query.isBlank()) "Belum ada pengguna publik lain." else "Pengguna tidak ditemukan.",
                    color = secondaryInk,
                )
            }
        } else {
            LazyColumn(contentPadding = PaddingValues(vertical = 8.dp)) {
                items(results, key = { it.userId }) { user ->
                    UserListRow(user = user, onClick = { onSelectUser(user) })
                }
            }
        }
    }
}

@Composable
private fun FollowListScreen(
    title: String,
    users: List<WavlyUserProfile>,
    onSelectUser: (WavlyUserProfile) -> Unit,
    onBack: () -> Unit,
) {
    val onBg = MaterialTheme.colorScheme.onBackground
    val secondaryInk = MaterialTheme.colorScheme.onSurfaceVariant
    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlassCircleButton(icon = Icons.Rounded.ArrowBack, contentDescription = "Back", onClick = onBack)
            Spacer(Modifier.width(14.dp))
            Text(title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, color = onBg)
        }
        if (users.isEmpty()) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text("Belum ada pengguna.", color = secondaryInk)
            }
        } else {
            LazyColumn(contentPadding = PaddingValues(vertical = 6.dp)) {
                items(users, key = { it.userId }) { u ->
                    UserListRow(user = u, onClick = { onSelectUser(u) })
                }
            }
        }
    }
}

@Composable
private fun UserListRow(user: WavlyUserProfile, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(46.dp)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.surfaceVariant),
            contentAlignment = Alignment.Center,
        ) {
            ProfileAvatarContent(user.avatarUrl, user.displayName, 46.dp)
        }
        Spacer(Modifier.width(14.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = user.displayName,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onBackground,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = "@${user.username}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

private suspend fun encodeUriToDataUrl(
    context: Context,
    uri: Uri,
    maxW: Int,
    maxH: Int,
    quality: Int,
): String? = withContext(Dispatchers.IO) {
    runCatching {
        val raw = context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it) } ?: return@runCatching null
        val scale = min(maxW.toFloat() / raw.width.coerceAtLeast(1), maxH.toFloat() / raw.height.coerceAtLeast(1)).coerceAtMost(1f)
        val w = (raw.width * scale).toInt().coerceAtLeast(1)
        val h = (raw.height * scale).toInt().coerceAtLeast(1)
        val resized = if (w != raw.width || h != raw.height) Bitmap.createScaledBitmap(raw, w, h, true) else raw
        val baos = ByteArrayOutputStream()
        resized.compress(Bitmap.CompressFormat.JPEG, quality, baos)
        if (resized != raw) resized.recycle()
        raw.recycle()
        "data:image/jpeg;base64," + Base64.encodeToString(baos.toByteArray(), Base64.NO_WRAP)
    }.getOrNull()
}

/**
 * Shared Playlist preview sheet for incoming `wavly://playlist/<shareId>` or `https://wavly-web.vercel.app/p/<shareId>` links.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SharedPlaylistImportSheet(
    shareId: String,
    onPlaySongs: (List<Song>, Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var playlist by remember { mutableStateOf<WavlySharedPlaylist?>(null) }
    var loading by remember { mutableStateOf(true) }

    LaunchedEffect(shareId) {
        loading = true
        playlist = WavlySocialRepository.fetchSharedPlaylist(shareId)
        loading = false
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 22.dp, vertical = 10.dp),
        ) {
            if (loading) {
                Box(modifier = Modifier.fillMaxWidth().padding(36.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = MaterialTheme.colorScheme.primary)
                }
            } else if (playlist == null) {
                Text("Playlist tidak ditemukan", style = MaterialTheme.typography.titleMedium)
                Text("Link share mungkin sudah dihapus atau privat.", color = MaterialTheme.colorScheme.onSurfaceVariant)
            } else {
                val pl = playlist!!
                val cover = pl.coverImage ?: pl.tracks.firstOrNull { !it.thumbnailUrl.isNullOrBlank() }?.thumbnailUrl
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        modifier = Modifier
                            .size(80.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(MaterialTheme.colorScheme.surfaceVariant),
                    ) {
                        if (!cover.isNullOrBlank()) {
                            WavlyRemoteOrDataImage(src = cover, contentDescription = pl.name, modifier = Modifier.fillMaxSize())
                        }
                    }
                    Spacer(Modifier.width(14.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(pl.name, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (pl.owner != null) {
                            Text("${pl.owner.displayName} · @${pl.owner.username}", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                        }
                        Text("${pl.tracks.size} songs", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                    }
                }
                if (pl.description.isNotBlank()) {
                    Spacer(Modifier.height(10.dp))
                    Text(pl.description, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
                Spacer(Modifier.height(18.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        onClick = {
                            if (pl.tracks.isNotEmpty()) onPlaySongs(pl.tracks, 0)
                            onDismiss()
                        },
                        shape = RoundedCornerShape(999.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Rounded.PlayArrow, null)
                        Spacer(Modifier.width(4.dp))
                        Text("Play", fontWeight = FontWeight.SemiBold)
                    }
                    OutlinedButton(
                        onClick = {
                            LocalPlaylistStore.savePlaylist(pl.name, pl.tracks, pl.description, pl.coverImage)
                            Toast.makeText(context, "Disimpan ke Library", Toast.LENGTH_SHORT).show()
                            onDismiss()
                        },
                        shape = RoundedCornerShape(999.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Rounded.BookmarkAdd, null)
                        Spacer(Modifier.width(6.dp))
                        Text("Save")
                    }
                }
            }
            Spacer(Modifier.height(18.dp))
        }
    }
}
