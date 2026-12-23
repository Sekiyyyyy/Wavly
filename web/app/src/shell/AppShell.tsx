import { lazy, Suspense, useEffect } from 'react';
import { Outlet } from 'react-router';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { CreatePlaylistModal } from '@/components/CreatePlaylistModal';
import { EditPlaylistModal } from '@/components/EditPlaylistModal';
import { ShareMusicModal } from '@/components/ShareMusicModal';
import type { Track } from '@/data/music/types';
import { resumeSession } from '@/party/listenTogether';
import { startPartySync } from '@/party/partySync';
import { startLivePresence } from '@/playback/livePresence';
import { startAppUpdatePolling } from '@/state/appUpdate';
import { startConnectedScrobbling } from '@/state/connectedAccounts';
import {
  hydrateNativeLibrary,
  pushListeningStatsToCloud,
  repairLibraryMissingArtists,
  startLocalHistoryTracking,
  syncWithWavlyCloud,
  useLocalLibrary,
} from '@/state/localLibrary';
import { startDesktopListeningTracker } from '@/state/listeningStats';
import { startOfflineLibraryInit } from '@/state/offlineLibrary';
import { usePlayer } from '@/state/player';
import { ensureMyProfile } from '@/state/social';
import { completeSupabasePkceCode } from '@/state/supabaseSync';
import { useArtworkColor } from '@/lib/artworkColor';
import { applyDynamicCoverRgb, applyThemeToDom, useTheme } from '@/state/theme';
import { useUi } from '@/state/ui';
import { CoverWall, useAmbientCover } from './CoverWall';
import { MobileTopBar } from './MobileTopBar';
import { NowPlayingDock } from './NowPlayingDock';
import { PlayerBar } from './PlayerBar';
import { SidePanel } from './SidePanel';
import { Sidebar } from './Sidebar';
import { TopBar } from './TopBar';
import { UpdateBanner } from './UpdateBanner';
import { useKeyboardShortcuts } from './useKeyboardShortcuts';

/** Applies the persisted user theme and syncs dynamic cover-art RGB tokens on <html>. */
function useDynamicCoverTheme() {
  const theme = useTheme((s) => s.theme);
  const surface = useTheme((s) => s.surface);
  const color = useArtworkColor(useAmbientCover());

  useEffect(() => {
    applyThemeToDom(theme, surface);
  }, [theme, surface]);

  useEffect(() => {
    applyDynamicCoverRgb(color?.rgb ?? null);
  }, [color?.rgb]);
}

const FullScreenPlayer = lazy(() => import('./FullScreenPlayer').then((m) => ({ default: m.FullScreenPlayer })));

/** Syncs player playback/like state to Electron Taskbar (Windows) & MPNowPlayingInfoCenter (iOS .ipa). */
function useDesktopMediaBridge() {
  useEffect(() => {
    const desktopBridge = window.wavlyDesktop;
    const iosBridge = window.wavlyNative;
    if (!desktopBridge?.isDesktopApp && !iosBridge?.isNativeApp) return;

    let lastSignature = '';
    const pushState = () => {
      const p = usePlayer.getState();
      const np = p.nowPlaying;
      const hasTrack = np !== null;
      const playing = p.status === 'playing' || p.status === 'buffering';
      const videoId = np?.videoId ?? '';
      const liked = videoId ? useLocalLibrary.getState().liked.some((t) => t.videoId === videoId) : false;
      const title = np?.title ?? '';
      const artist = np?.artist ?? '';
      const durationSec = np?.durationSec ?? 0;
      const artworkUrl = np?.artworkUrl ?? null;
      const signature = `${hasTrack ? 1 : 0}|${playing ? 1 : 0}|${liked ? 1 : 0}|${title}|${artist}|${durationSec}`;
      if (signature === lastSignature) return;
      lastSignature = signature;

      desktopBridge?.sendPlayerState?.({
        hasTrack,
        playing,
        liked,
        title,
        artist,
      });

      iosBridge?.sendPlayerState?.({
        hasTrack,
        playing,
        title,
        artist,
        durationSec,
        artworkUrl,
      });
    };

    pushState();
    const unsubPlayer = usePlayer.subscribe(pushState);
    const unsubLib = useLocalLibrary.subscribe(pushState);

    const handleCmd = (cmd: 'play' | 'pause' | 'play-pause' | 'next' | 'previous' | 'toggle-like') => {
      const p = usePlayer.getState();
      if (cmd === 'play') {
        if (p.status !== 'playing' && p.status !== 'buffering') p.togglePlay();
      } else if (cmd === 'pause') {
        if (p.status === 'playing' || p.status === 'buffering') p.togglePlay();
      } else if (cmd === 'play-pause') {
        p.togglePlay();
      } else if (cmd === 'next') {
        p.next();
      } else if (cmd === 'previous') {
        p.previous();
      } else if (cmd === 'toggle-like') {
        const np = p.nowPlaying;
        const entry = p.queue[p.index]?.track;
        const target: Track | null =
          entry && (!np || entry.videoId === np.videoId)
            ? entry
            : np
              ? {
                  videoId: np.videoId,
                  title: np.title,
                  artists: np.artist ? [{ name: np.artist, id: null }] : [],
                  album: null,
                  durationSec: np.durationSec || null,
                  explicit: false,
                  thumbnail: np.artworkUrl,
                  index: null,
                  plays: null,
                }
              : null;
        if (target) useLocalLibrary.getState().toggleLike(target);
      }
    };

    const unsubCmd = desktopBridge?.onMediaCommand?.(handleCmd);
    if (iosBridge?.isNativeApp) {
      window.__wavlyNativeMediaCommand = handleCmd;
    }

    return () => {
      unsubPlayer();
      unsubLib();
      unsubCmd?.();
      if (iosBridge?.isNativeApp) {
        delete window.__wavlyNativeMediaCommand;
      }
    };
  }, []);
}

/**
 * Wavly Obsidian & Sonic Glass App Shell:
 * Collapsible sidebar, sticky TopBar search, ambient stage, Spotify-inspired right Now-Playing dock,
 * floating glass player capsule, offline library, and full-screen liquid-wave cinema view.
 */
export function AppShell() {
  useKeyboardShortcuts();
  useDesktopMediaBridge();
  useDynamicCoverTheme();

  useEffect(() => {
    resumeSession();
    return startPartySync();
  }, []);
  useEffect(() => startLivePresence(), []);
  useEffect(() => {
    void hydrateNativeLibrary().then(() =>
      syncWithWavlyCloud({ force: true })
        .then(() => {
          void ensureMyProfile();
        })
        .finally(() => {
          void repairLibraryMissingArtists();
        }),
    );
    const win = window as unknown as {
      __wavlyOAuthCallback?: (code: string) => void;
    };
    win.__wavlyOAuthCallback = (code: string) => {
      void completeSupabasePkceCode(code).then((ok) => {
        if (ok) {
          void syncWithWavlyCloud({ force: true }).finally(() => {
            void repairLibraryMissingArtists();
          });
          void ensureMyProfile();
        }
      });
    };
    const onFocusOrVisible = () => {
      if (document.visibilityState === 'visible') {
        void syncWithWavlyCloud();
      }
    };
    window.addEventListener('focus', onFocusOrVisible);
    document.addEventListener('visibilitychange', onFocusOrVisible);
    // Smart 2-minute conditional `updated_at` check (~60 bytes when idle -> >95% less Supabase egress!)
    const interval = window.setInterval(() => {
      if (document.visibilityState === 'visible') {
        void syncWithWavlyCloud();
      }
    }, 120_000);
    return () => {
      delete win.__wavlyOAuthCallback;
      window.removeEventListener('focus', onFocusOrVisible);
      document.removeEventListener('visibilitychange', onFocusOrVisible);
      window.clearInterval(interval);
    };
  }, []);
  useEffect(() => startLocalHistoryTracking(), []);
  useEffect(() => startDesktopListeningTracker(pushListeningStatsToCloud), []);
  useEffect(() => startOfflineLibraryInit(), []);
  useEffect(() => startAppUpdatePolling(), []);
  useEffect(() => startConnectedScrobbling(), []);

  const fullScreen = useUi((s) => s.fullScreen);
  const sidebarCollapsed = useUi((s) => s.sidebarCollapsed);
  const rightDockOpen = useUi((s) => s.rightDockOpen);
  const sidePanel = useUi((s) => s.sidePanel);
  // The page keeps its room beside whatever column is open on the right.
  const columnOpen = (rightDockOpen || sidePanel !== null) && !fullScreen;

  return (
    <div
      className="grid h-full grid-rows-[minmax(0,1fr)] bg-(--frame-bg)"
      data-sidebar-collapsed={sidebarCollapsed ? 'true' : undefined}
    >
      <div className="relative min-h-0 overflow-hidden sm:p-(--shell-gap)">
        <CoverWall />
        <Sidebar />
        <MobileTopBar />
        <main
          id="scrollable-page"
          data-dock-open={columnOpen ? 'true' : undefined}
          className="wavly-ambient-stage absolute inset-0 overflow-x-hidden overflow-y-auto overscroll-none transition-[left,right,background-color] duration-250 ease-panel sm:inset-y-(--shell-gap) sm:left-[calc(var(--web-navigation-width)+var(--shell-gap)*2)] sm:right-(--shell-gap) sm:rounded-(--panel-radius) sm:border sm:border-(--panel-stroke) lg:data-[dock-open=true]:right-[calc(var(--right-dock-width)+var(--shell-gap)*2)] data-tint:bg-(--page-tint) data-tint:bg-none max-sm:pt-(--mobile-top-bar-height)"
        >
          <TopBar />
          <div className="min-h-full pb-[calc(var(--player-pill-height)+var(--player-bottom-offset)+44px)]">
            <Outlet />
          </div>
        </main>
        {/* Subtle bottom fade scrim so colorful shelves melt gracefully behind PlayerBar */}
        <div
          data-dock-open={columnOpen ? 'true' : undefined}
          className="pointer-events-none absolute right-[calc(var(--shell-gap)+1px)] bottom-[calc(var(--shell-gap)+1px)] left-[calc(var(--web-navigation-width)+var(--shell-gap)*2+1px)] z-[calc(var(--z-web-chrome)-3)] h-[108px] rounded-b-[calc(var(--panel-radius)-1px)] transition-[left,right] duration-250 ease-panel lg:data-[dock-open=true]:right-[calc(var(--right-dock-width)+var(--shell-gap)*2+1px)] max-sm:hidden"
          style={{
            background:
              'linear-gradient(to top, var(--scrim) 28%, color-mix(in srgb, var(--scrim) 74%, transparent) 64%, transparent 100%)',
          }}
          aria-hidden="true"
        />
        <NowPlayingDock />
        <UpdateBanner />
        <PlayerBar />
        <SidePanel />
        <CreatePlaylistModal />
        <EditPlaylistModal />
        <ShareMusicModal />
        <ConfirmDialog />
      </div>
      {fullScreen && (
        <Suspense fallback={null}>
          <FullScreenPlayer />
        </Suspense>
      )}
    </div>
  );
}
