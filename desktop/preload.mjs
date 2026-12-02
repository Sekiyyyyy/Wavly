import { contextBridge } from 'electron';

contextBridge.exposeInMainWorld('wavlyDesktop', {
  platform: process.platform,
  isDesktopApp: true,
});
