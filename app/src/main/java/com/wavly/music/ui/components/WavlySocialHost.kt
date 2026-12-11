package com.wavly.music.ui.components

import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.session.MediaController
import com.wavly.music.R
import com.wavly.music.auth.SupabaseAuthManager
import com.wavly.music.data.model.BrowseType
import com.wavly.music.data.model.Song
import com.wavly.music.data.spotify.LocalPlaylistStore
import com.wavly.music.playback.playSongs
import com.wavly.music.social.WavlySocialRepository
import com.wavly.music.ui.MainViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/**
 * Holds state for Wavly Google OAuth fallback dialog, Profile/Follow sheet,
 * Aesthetic Share Card studio, and Shared Playlist deep-link sheet — kept
 * outside `MainActivityKt.WavlyApp` so `WavlyApp` stays well under JVM's
 * 64 KB method bytecode limit.
 */
@Stable
class WavlySocialHostState {
    var showLocalGoogleEmailDialog by mutableStateOf(false)
    var localGoogleEmailInput by mutableStateOf("")
    var shareCardSong by mutableStateOf<Song?>(null)
    var showWavlyProfileSheet by mutableStateOf(false)
    var profileSheetHandle by mutableStateOf<String?>(null)
    var sharedPlaylistSheetId by mutableStateOf<String?>(null)

    private val shareScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    fun launchGoogleSignIn(context: Context) {
        val launched = SupabaseAuthManager.launchGoogleOAuth(context)
        if (!launched) {
            localGoogleEmailInput = ""
            showLocalGoogleEmailDialog = true
        }
    }

    fun openOwnProfile() {
        profileSheetHandle = null
        showWavlyProfileSheet = true
    }

    fun openShareCard(song: Song) {
        shareCardSong = song
    }

    fun syncNow(context: Context, viewModel: MainViewModel) {
        viewModel.syncWavlyCloudNow(force = true) { ok ->
            Toast.makeText(
                context,
                if (ok) "Library tersinkron dengan Wavly Cloud!" else "Login akun Google untuk sinkronisasi cloud.",
                Toast.LENGTH_SHORT,
            ).show()
        }
    }

    fun shareBrowseTarget(
        context: Context,
        browseId: String,
        title: String,
        type: BrowseType,
    ) {
        if (browseId.startsWith("local:playlist:")) {
            val localPl = LocalPlaylistStore.getPlaylist(browseId) ?: return
            Toast.makeText(context, "Membuat link share playlist…", Toast.LENGTH_SHORT).show()
            shareScope.launch {
                WavlySocialRepository.publishSharedPlaylist(localPl).fold(
                    onSuccess = { shareUrl ->
                        val sendIntent = Intent(Intent.ACTION_SEND).apply {
                            this.type = "text/plain"
                            putExtra(Intent.EXTRA_TEXT, "${localPl.title} — Playlist di Wavly\n$shareUrl")
                        }
                        context.startActivity(Intent.createChooser(sendIntent, localPl.title))
                    },
                    onFailure = { err ->
                        Toast.makeText(context, err.message ?: "Gagal share playlist", Toast.LENGTH_LONG).show()
                    },
                )
            }
        } else {
            val url = if (type == BrowseType.PLAYLIST) {
                "https://music.youtube.com/playlist?list=${browseId.removePrefix("VL")}"
            } else {
                "https://music.youtube.com/browse/$browseId"
            }
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                this.type = "text/plain"
                putExtra(Intent.EXTRA_TEXT, url)
            }
            context.startActivity(Intent.createChooser(sendIntent, title))
        }
    }
}

@Composable
fun WavlyAccountAndSocialHost(
    state: WavlySocialHostState,
    viewModel: MainViewModel,
    controller: MediaController?,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    val pendingOAuthCode by SupabaseAuthManager.pendingAuthCode.collectAsStateWithLifecycle()
    val pendingOAuthError by SupabaseAuthManager.authError.collectAsStateWithLifecycle()
    val pendingSharedPlaylistId by WavlySocialRepository.pendingSharedPlaylistId.collectAsStateWithLifecycle()
    val pendingProfileHandle by WavlySocialRepository.pendingProfileHandle.collectAsStateWithLifecycle()

    LaunchedEffect(pendingOAuthCode) {
        val code = pendingOAuthCode ?: return@LaunchedEffect
        SupabaseAuthManager.clearPendingAuthCode()
        viewModel.completeSupabaseGoogleSignIn(code) { err ->
            Toast.makeText(context, err, Toast.LENGTH_LONG).show()
        }
    }
    LaunchedEffect(pendingOAuthError) {
        val err = pendingOAuthError ?: return@LaunchedEffect
        SupabaseAuthManager.clearAuthError()
        Toast.makeText(context, err, Toast.LENGTH_LONG).show()
    }
    LaunchedEffect(pendingSharedPlaylistId) {
        val sid = pendingSharedPlaylistId ?: return@LaunchedEffect
        WavlySocialRepository.clearPendingSharedPlaylist()
        state.sharedPlaylistSheetId = sid
    }
    LaunchedEffect(pendingProfileHandle) {
        val handle = pendingProfileHandle ?: return@LaunchedEffect
        WavlySocialRepository.clearPendingProfileHandle()
        state.profileSheetHandle = handle
        state.showWavlyProfileSheet = true
    }

    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                viewModel.syncWavlyCloudNow(force = false)
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    if (state.showLocalGoogleEmailDialog) {
        AlertDialog(
            onDismissRequest = { state.showLocalGoogleEmailDialog = false },
            title = { Text(stringResource(R.string.onboarding_sign_in_google)) },
            text = {
                OutlinedTextField(
                    value = state.localGoogleEmailInput,
                    onValueChange = { state.localGoogleEmailInput = it },
                    singleLine = true,
                    placeholder = { Text("name@gmail.com") },
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                TextButton(
                    enabled = state.localGoogleEmailInput.trim().contains("@"),
                    onClick = {
                        val email = state.localGoogleEmailInput.trim()
                        state.showLocalGoogleEmailDialog = false
                        viewModel.signInWithNativeGoogle(email)
                    },
                ) {
                    Text(stringResource(R.string.sign_in))
                }
            },
            dismissButton = {
                TextButton(onClick = { state.showLocalGoogleEmailDialog = false }) {
                    Text(stringResource(R.string.cancel))
                }
            },
        )
    }

    if (state.showWavlyProfileSheet) {
        WavlyProfileSheet(
            initialUsername = state.profileSheetHandle,
            onSignInWithGoogle = { state.launchGoogleSignIn(context) },
            onSyncNow = { viewModel.syncWavlyCloudNow(force = true) },
            onPlaySongs = { songs, startIdx ->
                if (songs.isNotEmpty()) {
                    scope.launch { controller?.playSongs(songs, startIdx) }
                }
            },
            onDismiss = {
                state.showWavlyProfileSheet = false
                state.profileSheetHandle = null
            },
        )
    }

    state.shareCardSong?.let { targetSong ->
        AestheticShareCardSheet(
            song = targetSong,
            onDismiss = { state.shareCardSong = null },
        )
    }

    state.sharedPlaylistSheetId?.let { shareId ->
        SharedPlaylistImportSheet(
            shareId = shareId,
            onPlaySongs = { songs, startIdx ->
                if (songs.isNotEmpty()) {
                    scope.launch { controller?.playSongs(songs, startIdx) }
                }
            },
            onDismiss = { state.sharedPlaylistSheetId = null },
        )
    }
}
