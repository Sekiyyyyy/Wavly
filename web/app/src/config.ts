/** Build-time configuration, from Vite's `VITE_*` environment variables. */
export const config = {
  chromiumExtensionId: '',
  extensionChromeUrl: '',
  extensionFirefoxUrl: '',
  extensionManifestUrl: '',
  /**
   * Direct download URLs served inside Wavly's built-in Download Portal (`/download`).
   * Configure these in Vercel Environment Variables (e.g. Cloudflare R2, Google Drive direct link,
   * or your own file host) so users download directly without leaving the portal for GitHub.
   */
  windowsSetupUrl: (import.meta.env.VITE_WINDOWS_SETUP_URL ?? '').trim(),
  windowsPortableUrl: (import.meta.env.VITE_WINDOWS_PORTABLE_URL ?? '').trim(),
  androidApkUrl: (import.meta.env.VITE_ANDROID_APK_URL ?? '').trim(),
  iosIpaUrl: (import.meta.env.VITE_IOS_IPA_URL ?? '').trim(),
  appVersion: {
    windows: (import.meta.env.VITE_WINDOWS_VERSION ?? '').trim() || '1.17.3',
    android: (import.meta.env.VITE_ANDROID_VERSION ?? '').trim() || '1.16.8',
    ios: (import.meta.env.VITE_IOS_VERSION ?? '').trim() || '1.16.3',
  },
  /** Public Wavly Download Portal URL used by in-app update notifications. */
  downloadPortalUrl: 'https://wavly-web.vercel.app/download',
  downloadInfoApiUrl: 'https://wavly-web.vercel.app/api/download?info=1',
  /** Wavly's Listen Together party server: `backend/cloudflare`. */
  partyServerUrl: import.meta.env.VITE_PARTY_SERVER_URL || 'https://wavly-party.webpreview-id.workers.dev',
} as const;
