import { lazy, Suspense, useEffect } from 'react';
import { resumeSession } from '@/party/listenTogether';
import { startPartySync } from '@/party/partySync';
import { startLivePresence } from '@/playback/livePresence';
import { Outlet } from 'react-router';
import { startLocalHistoryTracking } from '@/state/localLibrary';
import { useUi } from '@/state/ui';
import { useKeyboardShortcuts } from './useKeyboardShortcuts';
import { MobileTopBar } from './MobileTopBar';
import { PlayerBar } from './PlayerBar';
import { SidePanel } from './SidePanel';
import { Sidebar } from './Sidebar';

const FullScreenPlayer = lazy(() => import('./FullScreenPlayer').then((m) => ({ default: m.FullScreenPlayer })));

/**
 * Wavly Obsidian & Sonic Glass App Shell:
 * Standalone zero-extension experience with glass sidebar, ambient stage,
 * floating Sonic Glass player capsule, side panel, and full-screen cinema view.
 */
export function AppShell() {
  useKeyboardShortcuts();
  useEffect(() => {
    resumeSession();
    return startPartySync();
  }, []);
  useEffect(() => startLivePresence(), []);
  useEffect(() => startLocalHistoryTracking(), []);
  const fullScreen = useUi((s) => s.fullScreen);

  return (
    <div className="grid h-full grid-rows-[minmax(0,1fr)]">
      <div className="relative min-h-0 overflow-hidden">
        <Sidebar />
        <MobileTopBar />
        <main
          id="scrollable-page"
          className="wavly-ambient-stage absolute inset-0 overflow-x-hidden overflow-y-auto pl-(--web-navigation-width) [scrollbar-gutter:stable] data-tint:bg-(--page-tint) data-tint:bg-none data-tint:transition-[background-color] data-tint:duration-300 data-tint:ease-in max-sm:pt-(--mobile-top-bar-height) max-sm:pl-0"
        >
          <div className="min-h-full pb-[calc(var(--player-pill-height)+var(--player-bottom-offset)+40px)]">
            <Outlet />
          </div>
        </main>
        <PlayerBar />
        <SidePanel />
      </div>
      {fullScreen && (
        <Suspense fallback={null}>
          <FullScreenPlayer />
        </Suspense>
      )}
    </div>
  );
}
