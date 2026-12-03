import { contextBridge, ipcRenderer } from 'electron';

contextBridge.exposeInMainWorld('wavlyDesktop', {
  platform: process.platform,
  isDesktopApp: true,
  sendPlayerState: (state) => {
    ipcRenderer.send('wavly:player-state', state);
  },
  onMediaCommand: (listener) => {
    const handler = (_event, cmd) => listener(cmd);
    ipcRenderer.on('wavly:media-command', handler);
    return () => ipcRenderer.removeListener('wavly:media-command', handler);
  },
});
