(function () {
  if (window.wavlyDesktop) return;

  const TOKEN = '__WAVLY_TOKEN__';

  async function rpc(cmd, body, { keepalive = false } = {}) {
    const res = await fetch('/__wavly_rpc/' + encodeURIComponent(cmd), {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Wavly-Token': TOKEN,
      },
      body: JSON.stringify(body || {}),
      keepalive,
    });
    if (!res.ok) {
      throw new Error('Wavly Desktop RPC error (' + res.status + ')');
    }
    return await res.json();
  }

  const mediaListeners = new Set();

  window.__wavlyDesktopMediaCommand = function (cmd) {
    for (const listener of mediaListeners) {
      try {
        listener(cmd);
      } catch {
        // Ignore single listener errors
      }
    }
  };

  window.wavlyDesktop = {
    platform: 'win32',
    isDesktopApp: true,
    version: '__WAVLY_VERSION__',
    openExternal: (url) => rpc('open_external', { url: String(url) }),
    checkUpdate: () => rpc('check_update'),
    sendPlayerState: (state) => {
      void rpc('update_player_state', { state }).catch(() => {});
    },
    onMediaCommand: (listener) => {
      mediaListeners.add(listener);
      return () => {
        mediaListeners.delete(listener);
      };
    },
    loadLibrary: () => rpc('load_library'),
    saveLibrary: (data) => rpc('save_library', { data: String(data) }, { keepalive: true }),
    getAccounts: () => rpc('get_accounts'),
    signInYoutubeMusic: () => rpc('sign_in_youtube_music'),
    signOutYoutubeMusic: () => rpc('sign_out_youtube_music'),
    fetchYoutubePlaylists: () => rpc('fetch_youtube_playlists'),
    signInSpotify: () => rpc('sign_in_spotify'),
    signOutSpotify: () => rpc('sign_out_spotify'),
    fetchSpotifyPlaylists: () => rpc('fetch_spotify_playlists'),
    fetchSpotifyPlaylistTracks: (playlistId) =>
      rpc('fetch_spotify_playlist_tracks', { playlistId: String(playlistId) }),
  };
})();
