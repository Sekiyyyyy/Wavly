/** Build-time configuration, from Vite's `VITE_*` environment variables. */
export const config = {
  chromiumExtensionId: '',
  extensionChromeUrl: '',
  extensionFirefoxUrl: '',
  extensionManifestUrl: '',
  androidAppUrl: import.meta.env.VITE_ANDROID_APP_URL || 'https://github.com/Sekiyyyyy/Wavly/releases/latest',
  desktopAppUrl: import.meta.env.VITE_DESKTOP_APP_URL || 'https://github.com/Sekiyyyyy/Wavly/releases/latest',
  repoUrl: 'https://github.com/Sekiyyyyy/Wavly',
  /** Wavly's Listen Together party server (optional; works without it for solo playback). */
  partyServerUrl: import.meta.env.VITE_PARTY_SERVER_URL ?? '',
} as const;
