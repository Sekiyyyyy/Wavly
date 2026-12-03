'use strict';

const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('wavlyDesktop', {
  platform: process.platform,
  isDesktopApp: true,
  version: process.env.WAVLY_APP_VERSION || '1.12.2',
  openExternal: (url) => ipcRenderer.invoke('wavly:open-external', url),
  checkUpdate: () => ipcRenderer.invoke('wavly:check-update'),
  sendPlayerState: (state) => {
    ipcRenderer.send('wavly:player-state', state);
  },
  onMediaCommand: (listener) => {
    const handler = (_event, cmd) => listener(cmd);
    ipcRenderer.on('wavly:media-command', handler);
    return () => ipcRenderer.removeListener('wavly:media-command', handler);
  },
  getAccounts: () => ipcRenderer.invoke('wavly:accounts:get'),
  signInYoutubeMusic: () => ipcRenderer.invoke('wavly:auth:ytm-signin'),
  signOutYoutubeMusic: () => ipcRenderer.invoke('wavly:auth:ytm-signout'),
  fetchYoutubePlaylists: () => ipcRenderer.invoke('wavly:ytm:playlists'),
  signInSpotify: () => ipcRenderer.invoke('wavly:auth:spotify-signin'),
  signOutSpotify: () => ipcRenderer.invoke('wavly:auth:spotify-signout'),
  fetchSpotifyPlaylists: () => ipcRenderer.invoke('wavly:spotify:playlists'),
  fetchSpotifyPlaylistTracks: (playlistId) => ipcRenderer.invoke('wavly:spotify:playlist-tracks', playlistId),
});
