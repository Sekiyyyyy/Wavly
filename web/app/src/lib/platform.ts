export interface DesktopAccountProfile {
  connected: boolean;
  name?: string;
  handle?: string;
  avatar?: string | null;
}

export interface DesktopAccountsSummary {
  youtubeMusic: DesktopAccountProfile;
  spotify: DesktopAccountProfile;
}

export interface DesktopRemotePlaylist {
  id: string;
  title: string;
  subtitle?: string;
  trackCount?: number | null;
  thumbnail?: string | null;
  provider: 'youtube-music' | 'spotify';
}

export interface DesktopImportedTrackMeta {
  title: string;
  artist: string;
  album?: string | null;
  durationSec?: number | null;
}

declare global {
  interface Window {
    wavlyDesktop?: {
      platform: string;
      isDesktopApp: boolean;
      version?: string;
      openExternal?: (url: string) => Promise<boolean>;
      checkUpdate?: () => Promise<{ ok: boolean; version?: string; publishedAt?: string | null; error?: string }>;
      sendPlayerState?: (state: {
        hasTrack: boolean;
        playing: boolean;
        liked: boolean;
        title: string;
        artist: string;
      }) => void;
      onMediaCommand?: (listener: (cmd: 'play-pause' | 'next' | 'previous' | 'toggle-like') => void) => () => void;
      getAccounts?: () => Promise<DesktopAccountsSummary>;
      signInYoutubeMusic?: () => Promise<{ ok: boolean; profile?: DesktopAccountProfile; error?: string }>;
      signOutYoutubeMusic?: () => Promise<{ ok: boolean }>;
      fetchYoutubePlaylists?: () => Promise<{ ok: boolean; playlists?: DesktopRemotePlaylist[]; error?: string }>;
      signInSpotify?: () => Promise<{ ok: boolean; profile?: DesktopAccountProfile; error?: string }>;
      signOutSpotify?: () => Promise<{ ok: boolean }>;
      fetchSpotifyPlaylists?: () => Promise<{ ok: boolean; playlists?: DesktopRemotePlaylist[]; error?: string }>;
      fetchSpotifyPlaylistTracks?: (
        playlistId: string,
      ) => Promise<{
        ok: boolean;
        title?: string;
        description?: string;
        coverImage?: string | null;
        tracks?: DesktopImportedTrackMeta[];
        error?: string;
      }>;
      loadLibrary?: () => Promise<{ ok: boolean; data?: string | null }>;
      saveLibrary?: (json: string) => Promise<{ ok: boolean }>;
    };
    wavlyNative?: {
      platform: 'ios';
      isNativeApp: boolean;
      version?: string;
      openExternal?: (url: string) => void;
      sendPlayerState?: (state: {
        hasTrack: boolean;
        playing: boolean;
        title: string;
        artist: string;
        durationSec: number;
        artworkUrl: string | null;
      }) => void;
    };
    __wavlyNativeMediaCommand?: (cmd: 'play' | 'pause' | 'play-pause' | 'next' | 'previous') => void;
  }
}

/** Mobile browsers get a simplified chrome layout. */
export function isMobileBrowser(): boolean {
  const uaData = (navigator as Navigator & { userAgentData?: { mobile?: boolean } }).userAgentData;
  if (typeof uaData?.mobile === 'boolean') return uaData.mobile;
  return /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent);
}

/** True when running inside the packaged Wavly Windows/Desktop app (Tauri/Rust or Electron). */
export function isDesktopApp(): boolean {
  if (typeof window === 'undefined') return false;
  if (window.wavlyDesktop?.isDesktopApp) return true;
  if ('__TAURI_INTERNALS__' in window) return true;
  return typeof navigator !== 'undefined' && /Electron/i.test(navigator.userAgent);
}

/** True when running inside the packaged Wavly iOS (.ipa) app. */
export function isIosNativeApp(): boolean {
  return typeof window !== 'undefined' && Boolean(window.wavlyNative?.isNativeApp);
}

/** True when running inside any installed native Wavly app (.exe or .ipa). */
export function isInstalledNativeApp(): boolean {
  return isDesktopApp() || isIosNativeApp();
}
