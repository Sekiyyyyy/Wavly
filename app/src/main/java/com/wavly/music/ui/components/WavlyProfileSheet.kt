package com.wavly.music.ui.components

import android.content.Intent
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowBack
import androidx.compose.material.icons.rounded.BookmarkAdd
import androidx.compose.material.icons.rounded.CloudDone
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.IosShare
import androidx.compose.material.icons.rounded.PersonAdd
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Sync
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.AsyncImage
import com.wavly.music.auth.SupabaseAuthManager
import com.wavly.music.data.WavlyAccountLibrary
import com.wavly.music.data.model.Song
import com.wavly.music.data.spotify.LocalPlaylistStore
import com.wavly.music.social.WavlyFollowStats
import com.wavly.music.social.WavlySharedPlaylist
import com.wavly.music.social.WavlySocialRepository
import com.wavly.music.social.WavlyUserProfile
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Native Android Wavly Profile, Cloud Sync, Custom Bio/@username Editor,
 * User Search & Follow Sheet (Obsidian & Sonic Glass).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WavlyProfileSheet(
    initialUsername: String? = null,
    onSignInWithGoogle: () -> Unit,
    onSyncNow: () -> Unit,
    onPlaySongs: (List<Song>, Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    val session by SupabaseAuthManager.session.collectAsStateWithLifecycle()
    val syncing by SupabaseAuthManager.syncing.collectAsStateWithLifecycle()
    val lastSyncedAt by SupabaseAuthManager.lastSyncedAt.collectAsStateWithLifecycle()
    val myProfile by WavlySocialRepository.myProfile.collectAsStateWithLifecycle()
    val schemaMissing by WavlySocialRepository.schemaMissing.collectAsStateWithLifecycle()
    val likedSongs by WavlyAccountLibrary.likedSongs.collectAsStateWithLifecycle()
    val localPlaylists by LocalPlaylistStore.playlists.collectAsStateWithLifecycle()

    var inspectedUser by remember { mutableStateOf<WavlyUserProfile?>(null) }
    var followStats by remember { mutableStateOf(WavlyFollowStats()) }
    var publicPlaylists by remember { mutableStateOf<List<WavlySharedPlaylist>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var followBusy by remember { mutableStateOf(false) }

    var editing by remember { mutableStateOf(false) }
    var editName by remember { mutableStateOf("") }
    var editHandle by remember { mutableStateOf("") }
    var editBio by remember { mutableStateOf("") }
    var editPublic by remember { mutableStateOf(true) }
    var savingProfile by remember { mutableStateOf(false) }

    var searchQuery by remember { mutableStateOf("") }
    var searchResults by remember { mutableStateOf<List<WavlyUserProfile>>(emptyList()) }
    var searching by remember { mutableStateOf(false) }

    LaunchedEffect(initialUsername, session?.userId) {
        loading = true
        val target = if (!initialUsername.isNullOrBlank()) {
            WavlySocialRepository.fetchProfileByUsername(initialUsername)
        } else {
            WavlySocialRepository.ensureMyProfile()
        }
        inspectedUser = target
        if (target != null) {
            followStats = WavlySocialRepository.fetchFollowStats(target.userId)
            publicPlaylists = WavlySocialRepository.fetchPublicPlaylistsByOwner(target.userId)
        }
        loading = false
    }

    LaunchedEffect(inspectedUser?.userId) {
        val u = inspectedUser ?: return@LaunchedEffect
        followStats = WavlySocialRepository.fetchFollowStats(u.userId)
        publicPlaylists = WavlySocialRepository.fetchPublicPlaylistsByOwner(u.userId)
    }

    LaunchedEffect(searchQuery, session?.userId) {
        searching = true
        if (searchQuery.isNotBlank()) delay(260)
        val rows = WavlySocialRepository.searchProfiles(searchQuery, 10)
        searchResults = rows.filter { it.userId != session?.userId }
        searching = false
    }

    val activeProfile = inspectedUser ?: myProfile
    val isOwnProfile = activeProfile == null || activeProfile.userId == session?.userId

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = Color(0xFF111117),
        contentColor = Color.White,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 6.dp),
        ) {
            // Top Header
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (!isOwnProfile && session != null) {
                        IconButton(
                            onClick = {
                                inspectedUser = myProfile
                                editing = false
                            },
                        ) {
                            Icon(Icons.Rounded.ArrowBack, contentDescription = "Back", tint = Color.White)
                        }
                    }
                    Text(
                        text = if (isOwnProfile) "Wavly Profile" else "@${activeProfile?.username.orEmpty()}",
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.Bold,
                        color = Color.White,
                    )
                }
                if (activeProfile != null) {
                    IconButton(
                        onClick = {
                            val url = "${WavlySocialRepository.PUBLIC_WEB_ORIGIN}/u/${activeProfile.username}"
                            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                                type = "text/plain"
                                putExtra(Intent.EXTRA_TEXT, "Follow ${activeProfile.displayName} di Wavly:\n$url")
                            }
                            context.startActivity(Intent.createChooser(sendIntent, "Share Profile"))
                        },
                    ) {
                        Icon(Icons.Rounded.IosShare, contentDescription = "Share Profile", tint = Color.White)
                    }
                }
            }

            if (session == null && isOwnProfile) {
                Spacer(Modifier.height(14.dp))
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(20.dp))
                        .background(Color.White.copy(alpha = 0.05f))
                        .border(1.dp, Color.White.copy(alpha = 0.10f), RoundedCornerShape(20.dp))
                        .padding(20.dp),
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth()) {
                        Text(
                            "Sync Laptop ↔ HP & Custom Profile",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                            color = Color.White,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            "Login dengan akun Google untuk sinkronisasi Liked Songs, Playlist, History, custom bio, dan follow teman.",
                            style = MaterialTheme.typography.bodySmall,
                            color = Color(0xFF9A9AB2),
                        )
                        Spacer(Modifier.height(14.dp))
                        Button(
                            onClick = {
                                onDismiss()
                                onSignInWithGoogle()
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                            shape = RoundedCornerShape(999.dp),
                        ) {
                            Text("Masuk dengan Google", fontWeight = FontWeight.Bold)
                        }
                    }
                }
            } else if (loading) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 40.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator(color = Color(0xFFFA2D48))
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

                if (schemaMissing && isOwnProfile) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        text = "Catatan: Jalankan supabase/social_schema.sql sekali di Supabase SQL Editor untuk mengaktifkan simpan profil & follow.",
                        style = MaterialTheme.typography.bodySmall,
                        color = Color(0xFFFCD34D),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(Color(0x22F59E0B))
                            .padding(12.dp),
                    )
                }

                if (displayProfile != null) {
                    Spacer(Modifier.height(10.dp))
                    // Obsidian Banner + Avatar Hero
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(22.dp))
                            .background(
                                Brush.linearGradient(
                                    listOf(Color(0xFF2B1435), Color(0xFF14182D), Color(0xFF0E1F28)),
                                ),
                            )
                            .border(1.dp, Color.White.copy(alpha = 0.12f), RoundedCornerShape(22.dp))
                            .padding(18.dp),
                    ) {
                        Column {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (!displayProfile.avatarUrl.isNullOrBlank()) {
                                    AsyncImage(
                                        model = displayProfile.avatarUrl,
                                        contentDescription = displayProfile.displayName,
                                        contentScale = ContentScale.Crop,
                                        modifier = Modifier
                                            .size(64.dp)
                                            .clip(CircleShape)
                                            .border(2.dp, Color.White.copy(alpha = 0.25f), CircleShape),
                                    )
                                } else {
                                    Box(
                                        modifier = Modifier
                                            .size(64.dp)
                                            .clip(CircleShape)
                                            .background(Color(0xFFFA2D48)),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Text(
                                            displayProfile.displayName.take(1).uppercase(),
                                            style = MaterialTheme.typography.headlineSmall,
                                            fontWeight = FontWeight.Bold,
                                            color = Color.White,
                                        )
                                    }
                                }
                                Spacer(Modifier.width(14.dp))
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = displayProfile.displayName,
                                        style = MaterialTheme.typography.titleMedium,
                                        fontWeight = FontWeight.Bold,
                                        color = Color.White,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        text = "@${displayProfile.username}",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = Color(0xFFB6B6C9),
                                    )
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        text = "${followStats.followersCount} Followers · ${followStats.followingCount} Following",
                                        style = MaterialTheme.typography.labelMedium,
                                        color = Color.White.copy(alpha = 0.85f),
                                    )
                                }
                            }

                            if (displayProfile.bio.isNotBlank()) {
                                Spacer(Modifier.height(10.dp))
                                Text(
                                    text = displayProfile.bio,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = Color(0xFFD5D5E4),
                                )
                            }

                            Spacer(Modifier.height(14.dp))
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                if (isOwnProfile) {
                                    OutlinedButton(
                                        onClick = {
                                            editing = !editing
                                            if (editing) {
                                                editName = displayProfile.displayName
                                                editHandle = displayProfile.username
                                                editBio = displayProfile.bio
                                                editPublic = displayProfile.isPublic
                                            }
                                        },
                                        shape = RoundedCornerShape(999.dp),
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        Icon(Icons.Rounded.Edit, null, modifier = Modifier.size(16.dp), tint = Color.White)
                                        Spacer(Modifier.width(6.dp))
                                        Text(if (editing) "Tutup Edit" else "Edit Profile", color = Color.White)
                                    }
                                    Button(
                                        onClick = {
                                            onSyncNow()
                                            Toast.makeText(context, "Menyinkronkan library…", Toast.LENGTH_SHORT).show()
                                        },
                                        enabled = !syncing,
                                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                                        shape = RoundedCornerShape(999.dp),
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        Icon(Icons.Rounded.Sync, null, modifier = Modifier.size(16.dp))
                                        Spacer(Modifier.width(6.dp))
                                        Text(if (syncing) "Syncing…" else "Sync Now", fontWeight = FontWeight.Bold)
                                    }
                                } else {
                                    Button(
                                        onClick = {
                                            if (followBusy) return@Button
                                            followBusy = true
                                            val prev = followStats
                                            val nextFollow = !prev.isFollowing
                                            followStats = prev.copy(
                                                isFollowing = nextFollow,
                                                followersCount = maxOf(0, prev.followersCount + if (nextFollow) 1 else -1),
                                            )
                                            scope.launch {
                                                val res = WavlySocialRepository.toggleFollow(displayProfile.userId, prev.isFollowing)
                                                followBusy = false
                                                res.onFailure {
                                                    followStats = prev
                                                    Toast.makeText(context, it.message ?: "Gagal follow", Toast.LENGTH_SHORT).show()
                                                }
                                            }
                                        },
                                        colors = ButtonDefaults.buttonColors(
                                            containerColor = if (followStats.isFollowing) Color(0xFF282834) else Color(0xFFFA2D48),
                                        ),
                                        shape = RoundedCornerShape(999.dp),
                                        modifier = Modifier.fillMaxWidth(),
                                    ) {
                                        Icon(Icons.Rounded.PersonAdd, null, modifier = Modifier.size(16.dp))
                                        Spacer(Modifier.width(6.dp))
                                        Text(
                                            if (followStats.isFollowing) "Following" else "Follow",
                                            fontWeight = FontWeight.Bold,
                                        )
                                    }
                                }
                            }
                        }
                    }

                    // Cloud sync status strip on own profile
                    if (isOwnProfile) {
                        Spacer(Modifier.height(10.dp))
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(14.dp))
                                .background(Color.White.copy(alpha = 0.05f))
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                Icons.Rounded.CloudDone,
                                contentDescription = null,
                                tint = Color(0xFF34D399),
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(Modifier.width(10.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "Wavly Cloud Sync Aktif",
                                    style = MaterialTheme.typography.labelLarge,
                                    color = Color.White,
                                )
                                val syncedLabel = if (lastSyncedAt != null) {
                                    "Tersinkron · ${likedSongs.size} Liked · ${localPlaylists.size} Playlist"
                                } else {
                                    "${likedSongs.size} Liked · ${localPlaylists.size} Playlist"
                                }
                                Text(
                                    text = syncedLabel,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = Color(0xFF9A9AB2),
                                )
                            }
                        }
                    }

                    // Edit profile inline form
                    if (editing && isOwnProfile) {
                        Spacer(Modifier.height(12.dp))
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(18.dp))
                                .background(Color.White.copy(alpha = 0.05f))
                                .border(1.dp, Color.White.copy(alpha = 0.10f), RoundedCornerShape(18.dp))
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            val fieldColors = OutlinedTextFieldDefaults.colors(
                                focusedTextColor = Color.White,
                                unfocusedTextColor = Color.White,
                                focusedBorderColor = Color(0xFFFA2D48),
                                unfocusedBorderColor = Color.White.copy(alpha = 0.2f),
                                focusedLabelColor = Color(0xFFFA2D48),
                                unfocusedLabelColor = Color(0xFF9A9AB2),
                            )
                            OutlinedTextField(
                                value = editName,
                                onValueChange = { editName = it.take(48) },
                                label = { Text("Display Name") },
                                singleLine = true,
                                colors = fieldColors,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                value = editHandle,
                                onValueChange = { editHandle = WavlySocialRepository.normalizeUsername(it) },
                                label = { Text("Username (@handle)") },
                                singleLine = true,
                                colors = fieldColors,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            OutlinedTextField(
                                value = editBio,
                                onValueChange = { editBio = it.take(220) },
                                label = { Text("Bio") },
                                maxLines = 3,
                                colors = fieldColors,
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text("Profil Publik", color = Color.White, style = MaterialTheme.typography.bodyMedium)
                                Switch(checked = editPublic, onCheckedChange = { editPublic = it })
                            }
                            Button(
                                onClick = {
                                    savingProfile = true
                                    scope.launch {
                                        val res = WavlySocialRepository.updateMyProfile(
                                            displayName = editName,
                                            username = editHandle,
                                            bio = editBio,
                                            isPublic = editPublic,
                                        )
                                        savingProfile = false
                                        res.onSuccess { updated ->
                                            inspectedUser = updated
                                            editing = false
                                            Toast.makeText(context, "Profil tersimpan!", Toast.LENGTH_SHORT).show()
                                        }.onFailure { err ->
                                            Toast.makeText(context, err.message ?: "Gagal menyimpan", Toast.LENGTH_LONG).show()
                                        }
                                    }
                                },
                                enabled = !savingProfile,
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                                shape = RoundedCornerShape(999.dp),
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Text(if (savingProfile) "Menyimpan…" else "Simpan Perubahan", fontWeight = FontWeight.Bold)
                            }
                        }
                    }

                    // Public playlists of inspected user
                    if (!isOwnProfile && publicPlaylists.isNotEmpty()) {
                        Spacer(Modifier.height(16.dp))
                        Text(
                            text = "Public Playlists",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                            color = Color.White,
                        )
                        Spacer(Modifier.height(8.dp))
                        publicPlaylists.forEach { pl ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(vertical = 4.dp)
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(Color.White.copy(alpha = 0.05f))
                                    .padding(12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(pl.name, color = Color.White, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    Text("${pl.tracks.size} lagu", color = Color(0xFF9A9AB2), style = MaterialTheme.typography.bodySmall)
                                }
                                if (pl.tracks.isNotEmpty()) {
                                    IconButton(onClick = { onPlaySongs(pl.tracks, 0); onDismiss() }) {
                                        Icon(Icons.Rounded.PlayArrow, contentDescription = "Play", tint = Color(0xFFFA2D48))
                                    }
                                }
                                IconButton(
                                    onClick = {
                                        LocalPlaylistStore.savePlaylist(pl.name, pl.tracks, pl.description, pl.coverImage)
                                        Toast.makeText(context, "Disimpan ke Library!", Toast.LENGTH_SHORT).show()
                                    },
                                ) {
                                    Icon(Icons.Rounded.BookmarkAdd, contentDescription = "Save", tint = Color.White)
                                }
                            }
                        }
                    }
                }

                // Discover & Follow Users Section
                Spacer(Modifier.height(18.dp))
                Text(
                    text = "Cari & Follow Pengguna Wavly",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    color = Color.White,
                )
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = { Text("Cari @username atau nama…", color = Color(0xFF8C8CA3)) },
                    leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null, tint = Color(0xFF8C8CA3)) },
                    singleLine = true,
                    shape = RoundedCornerShape(999.dp),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedTextColor = Color.White,
                        unfocusedTextColor = Color.White,
                        focusedBorderColor = Color(0xFFFA2D48),
                        unfocusedBorderColor = Color.White.copy(alpha = 0.16f),
                    ),
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(10.dp))
                if (searching) {
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(8.dp)) {
                        CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp, color = Color(0xFFFA2D48))
                        Spacer(Modifier.width(8.dp))
                        Text("Mencari…", color = Color(0xFF9A9AB2), style = MaterialTheme.typography.bodySmall)
                    }
                } else if (searchResults.isEmpty()) {
                    Text(
                        text = if (searchQuery.isBlank()) "Belum ada pengguna publik lain." else "Pengguna tidak ditemukan.",
                        color = Color(0xFF9A9AB2),
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(vertical = 8.dp),
                    )
                } else {
                    searchResults.forEach { user ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 4.dp)
                                .clip(RoundedCornerShape(14.dp))
                                .background(Color.White.copy(alpha = 0.05f))
                                .clickable {
                                    inspectedUser = user
                                    editing = false
                                }
                                .padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (!user.avatarUrl.isNullOrBlank()) {
                                AsyncImage(
                                    model = user.avatarUrl,
                                    contentDescription = user.displayName,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier
                                        .size(40.dp)
                                        .clip(CircleShape),
                                )
                            } else {
                                Box(
                                    modifier = Modifier
                                        .size(40.dp)
                                        .clip(CircleShape)
                                        .background(Color(0xFFFA2D48)),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(user.displayName.take(1).uppercase(), color = Color.White, fontWeight = FontWeight.Bold)
                                }
                            }
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(user.displayName, color = Color.White, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text("@${user.username}", color = Color(0xFF9A9AB2), style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
            }

            Spacer(Modifier.height(20.dp))
        }
    }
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
        containerColor = Color(0xFF111117),
        contentColor = Color.White,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp, vertical = 10.dp),
        ) {
            if (loading) {
                Box(modifier = Modifier.fillMaxWidth().padding(36.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = Color(0xFFFA2D48))
                }
            } else if (playlist == null) {
                Text("Playlist tidak ditemukan", style = MaterialTheme.typography.titleMedium, color = Color.White)
                Text("Link share mungkin sudah dihapus atau privat.", color = Color(0xFF9A9AB2))
            } else {
                val pl = playlist!!
                Text("SHARED PLAYLIST", style = MaterialTheme.typography.labelSmall, color = Color(0xFFFA2D48), fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(4.dp))
                Text(pl.name, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = Color.White)
                if (pl.owner != null) {
                    Text("oleh ${pl.owner.displayName} (@${pl.owner.username})", color = Color(0xFFB6B6C9), style = MaterialTheme.typography.bodySmall)
                }
                if (pl.description.isNotBlank()) {
                    Spacer(Modifier.height(6.dp))
                    Text(pl.description, color = Color(0xFFD0D0DE), style = MaterialTheme.typography.bodyMedium)
                }
                Spacer(Modifier.height(6.dp))
                Text("${pl.tracks.size} lagu", color = Color(0xFF9A9AB2), style = MaterialTheme.typography.bodySmall)
                Spacer(Modifier.height(14.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
                    Button(
                        onClick = {
                            if (pl.tracks.isNotEmpty()) onPlaySongs(pl.tracks, 0)
                            onDismiss()
                        },
                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                        shape = RoundedCornerShape(999.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Rounded.PlayArrow, null)
                        Spacer(Modifier.width(4.dp))
                        Text("Play", fontWeight = FontWeight.Bold)
                    }
                    OutlinedButton(
                        onClick = {
                            LocalPlaylistStore.savePlaylist(pl.name, pl.tracks, pl.description, pl.coverImage)
                            Toast.makeText(context, "Playlist disimpan ke Library!", Toast.LENGTH_SHORT).show()
                            onDismiss()
                        },
                        shape = RoundedCornerShape(999.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Rounded.BookmarkAdd, null, tint = Color.White)
                        Spacer(Modifier.width(6.dp))
                        Text("Save", color = Color.White)
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}
