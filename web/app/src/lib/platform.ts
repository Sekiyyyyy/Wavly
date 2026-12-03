declare global {
  interface Window {
    wavlyDesktop?: {
      platform: string;
      isDesktopApp: boolean;
      sendPlayerState?: (state: {
        hasTrack: boolean;
        playing: boolean;
        liked: boolean;
        title: string;
        artist: string;
      }) => void;
      onMediaCommand?: (listener: (cmd: 'play-pause' | 'next' | 'previous' | 'toggle-like') => void) => () => void;
    };
  }
}

/** Mobile browsers get a simplified chrome layout. */
export function isMobileBrowser(): boolean {
  const uaData = (navigator as Navigator & { userAgentData?: { mobile?: boolean } }).userAgentData;
  if (typeof uaData?.mobile === 'boolean') return uaData.mobile;
  return /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent);
}

/** True when running inside the packaged Wavly Windows/Desktop Electron app (already installed). */
export function isDesktopApp(): boolean {
  if (typeof window === 'undefined') return false;
  if (window.wavlyDesktop?.isDesktopApp) return true;
  return typeof navigator !== 'undefined' && /Electron/i.test(navigator.userAgent);
}
