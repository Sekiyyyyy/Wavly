import {
  BarChart3,
  Clock,
  Download,
  HardDriveDownload,
  Heart,
  ListMusic,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Radio,
  Settings,
  Upload,
} from 'lucide-react';
import { useState } from 'react';
import { ImportPlaylistModal } from '@/components/ImportPlaylistModal';
import { PlaylistCover } from '@/components/PlaylistCover';
import { PrefetchLink, PrefetchNavLink } from '@/components/PrefetchLink';
import { LogoMark } from '@/components/icons/LogoMark';
import { SonicEqualizerBars } from '@/components/SonicWaveVisualizer';
import { HomeIcon, NewIcon, type NavIconProps } from '@/components/icons/NavIcons';
import { isInstalledNativeApp, isIosNativeApp } from '@/lib/platform';
import { useLocalLibrary } from '@/state/localLibrary';
import { useOfflineLibrary } from '@/state/offlineLibrary';
import { usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';

interface NavItem {
  to: string;
  label: string;
  Icon: (props: NavIconProps) => React.ReactNode;
}

const PRIMARY: NavItem[] = [
  { to: '/home', label: 'Home', Icon: HomeIcon },
  { to: '/new', label: 'Explore', Icon: NewIcon },
];

const itemExpanded =
  'group relative flex h-9 items-center gap-2.5 mb-0.5 px-2.5 py-1 rounded-[9px] type-body-reduced text-secondary transition-colors duration-150 hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary aria-[current=page]:font-semibold before:pointer-events-none before:absolute before:left-0 before:top-2 before:bottom-2 before:w-[2.5px] before:rounded-full before:bg-key before:opacity-0 before:transition-opacity aria-[current=page]:before:opacity-100';

const itemCollapsed =
  'group relative mx-auto mb-1 grid size-10 place-items-center rounded-[9px] text-secondary transition-colors duration-150 hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary before:pointer-events-none before:absolute before:-left-1.5 before:top-2 before:bottom-2 before:w-[2.5px] before:rounded-full before:bg-key before:opacity-0 before:transition-opacity aria-[current=page]:before:opacity-100';

const icon =
  'inline-grid size-6 flex-none place-items-center text-secondary transition-colors group-hover:text-primary group-aria-[current=page]:text-key';
const navLabel = 'min-w-0 truncate';
const sectionHeader = 'mt-4 px-2.5 py-1 type-callout-emphasized text-tertiary uppercase tracking-[0.06em]';
const list = 'flex flex-col';

function NavList({
  items,
  collapsed,
  onNavigate,
}: {
  items: NavItem[];
  collapsed: boolean;
  onNavigate: () => void;
}) {
  return (
    <ul className={list}>
      {items.map(({ to, label, Icon }) => (
        <li key={to}>
          <PrefetchNavLink
            to={to}
            className={collapsed ? itemCollapsed : itemExpanded}
            title={collapsed ? label : undefined}
            aria-label={collapsed ? label : undefined}
            onClick={onNavigate}
          >
            <Icon size={24} className={icon} />
            {!collapsed && <span className={navLabel}>{label}</span>}
          </PrefetchNavLink>
        </li>
      ))}
    </ul>
  );
}

/** Wavly Obsidian & Sonic Glass Sidebar — collapsible to a sleek 72px icon rail on desktop. */
export function Sidebar() {
  const drawerOpen = useUi((s) => s.drawerOpen);
  const setDrawerOpen = useUi((s) => s.setDrawerOpen);
  const sidebarCollapsed = useUi((s) => s.sidebarCollapsed);
  const toggleSidebar = useUi((s) => s.toggleSidebar);
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const nowPlayingTitle = usePlayer((s) => s.nowPlaying?.title ?? null);
  const likedCount = useLocalLibrary((s) => s.liked.length);
  const offlineCount = useOfflineLibrary((s) => s.items.length);
  const playlists = useLocalLibrary((s) => s.playlists);
  const openCreatePlaylistModal = useUi((s) => s.openCreatePlaylistModal);
  const close = () => setDrawerOpen(false);
  const nativeApp = isInstalledNativeApp();
  const iosApp = isIosNativeApp();
  const [importOpen, setImportOpen] = useState(false);

  // Mobile drawer always renders expanded labels when open.
  const collapsed = sidebarCollapsed && !drawerOpen;
  const navItemClass = collapsed ? itemCollapsed : itemExpanded;

  const handleCreatePlaylist = () => {
    close();
    openCreatePlaylistModal({ navigateAfter: true });
  };

  return (
    <>
      <nav
        className="absolute inset-y-0 left-0 z-(--z-web-chrome) flex w-(--web-navigation-width) flex-col transition-[width,background-color,border-color] duration-250 ease-panel sm:inset-y-(--shell-gap) sm:left-(--shell-gap) sm:rounded-(--panel-radius) sm:border sm:border-(--panel-stroke) sm:bg-(--panel-bg) max-sm:glass-material max-sm:w-[min(300px,82vw)] max-sm:-translate-x-full max-sm:shadow-glass max-sm:transition-transform max-sm:duration-(--duration-panel) max-sm:ease-panel max-sm:data-[open=true]:translate-none"
        data-open={drawerOpen}
        data-collapsed={collapsed ? 'true' : undefined}
        aria-label="Main"
      >
        <div
          className={`mt-2 flex items-center ${
            collapsed ? 'flex-col justify-center gap-2 py-3' : 'h-16 justify-between px-4'
          }`}
        >
          <PrefetchLink
            to="/home"
            className="inline-flex items-center gap-2.5 rounded-[8px]"
            aria-label="Wavly, Home"
            title={collapsed ? 'Wavly' : undefined}
            onClick={close}
          >
            <LogoMark size={26} variant="shaded" className="text-primary" />
            {!collapsed && (
              <span
                className="font-[800] text-[20px] leading-none tracking-[-0.03em] text-primary"
                style={{ fontFamily: 'var(--font-display)' }}
              >
                Wavly
              </span>
            )}
          </PrefetchLink>

          <button
            type="button"
            onClick={toggleSidebar}
            className="grid size-8 place-items-center rounded-nav text-tertiary transition-colors hover:bg-quinary hover:text-primary max-sm:hidden"
            aria-label={collapsed ? 'Expand sidebar' : 'Minimize sidebar'}
            title={collapsed ? 'Expand sidebar' : 'Minimize sidebar'}
          >
            {collapsed ? <PanelLeftOpen size={17} strokeWidth={1.9} /> : <PanelLeftClose size={17} strokeWidth={1.9} />}
          </button>
        </div>

        <div className={`min-h-0 flex-1 overflow-y-auto [scrollbar-width:none] ${collapsed ? 'px-2' : 'px-3.5'}`}>
          <NavList items={PRIMARY} collapsed={collapsed} onNavigate={close} />
          <div className="mt-0.5">
            <PrefetchNavLink
              to="/replay"
              className={navItemClass}
              title={collapsed ? 'Replay' : undefined}
              aria-label={collapsed ? 'Replay' : undefined}
              onClick={close}
            >
              <span className={icon}>
                <BarChart3 size={18} strokeWidth={2} />
              </span>
              {!collapsed && <span className={navLabel}>Replay</span>}
            </PrefetchNavLink>
          </div>
          <div className="mt-0.5">
            <PrefetchNavLink
              to="/listen-together"
              className={navItemClass}
              title={collapsed ? 'Listen Together' : undefined}
              aria-label={collapsed ? 'Listen Together' : undefined}
              onClick={close}
            >
              <span className={icon}>
                <Radio size={18} strokeWidth={2} />
              </span>
              {!collapsed && <span className={navLabel}>Listen Together</span>}
            </PrefetchNavLink>
          </div>

          {collapsed ? (
            <div className="mx-auto my-2.5 h-px w-6 bg-divider" aria-hidden="true" />
          ) : (
            <h2 className={sectionHeader}>Your Library</h2>
          )}
          <ul className={list}>
            <li>
              <PrefetchNavLink
                to="/library/recent"
                className={navItemClass}
                title={collapsed ? 'Recently Played' : undefined}
                aria-label={collapsed ? 'Recently Played' : undefined}
                onClick={close}
              >
                <span className={icon}>
                  <Clock size={17} strokeWidth={2} />
                </span>
                {!collapsed && <span className={navLabel}>Recently Played</span>}
              </PrefetchNavLink>
            </li>
            <li>
              <PrefetchNavLink
                to="/library/songs"
                className={navItemClass}
                title={collapsed ? `Liked Songs${likedCount > 0 ? ` (${likedCount})` : ''}` : undefined}
                aria-label={collapsed ? 'Liked Songs' : undefined}
                onClick={close}
              >
                <span className={icon}>
                  <Heart size={17} strokeWidth={2} />
                </span>
                {!collapsed && (
                  <>
                    <span className={navLabel}>Liked Songs</span>
                    {likedCount > 0 && (
                      <span className="ml-auto rounded-pill bg-quinary px-2 py-0.5 type-caption-2 text-secondary">
                        {likedCount}
                      </span>
                    )}
                  </>
                )}
              </PrefetchNavLink>
            </li>
            <li>
              <PrefetchNavLink
                to="/library/downloads"
                className={navItemClass}
                title={collapsed ? `Offline Downloads${offlineCount > 0 ? ` (${offlineCount})` : ''}` : undefined}
                aria-label={collapsed ? 'Offline Downloads' : undefined}
                onClick={close}
              >
                <span className={icon}>
                  <HardDriveDownload size={17} strokeWidth={2} />
                </span>
                {!collapsed && (
                  <>
                    <span className={navLabel}>Downloads</span>
                    {offlineCount > 0 && (
                      <span className="ml-auto rounded-pill bg-quinary px-2 py-0.5 type-caption-2 text-green">
                        {offlineCount}
                      </span>
                    )}
                  </>
                )}
              </PrefetchNavLink>
            </li>
          </ul>

          {collapsed ? (
            <div className="mx-auto my-2.5 h-px w-6 bg-divider" aria-hidden="true" />
          ) : (
            <div className="mt-4 flex items-center justify-between px-2.5 py-1">
              <h2 className="type-callout-emphasized text-tertiary uppercase tracking-[0.06em]">Playlists</h2>
              <div className="flex items-center gap-0.5">
                <button
                  type="button"
                  onClick={() => {
                    close();
                    setImportOpen(true);
                  }}
                  className="grid size-6 cursor-pointer place-items-center rounded-[6px] text-secondary transition-colors hover:bg-quinary hover:text-primary"
                  title="Import Playlist (Spotify, Apple, Deezer, YTM, CSV)"
                  aria-label="Import Playlist"
                >
                  <Upload size={14} strokeWidth={2.2} />
                </button>
                <button
                  type="button"
                  onClick={handleCreatePlaylist}
                  className="grid size-6 cursor-pointer place-items-center rounded-[6px] text-secondary transition-colors hover:bg-quinary hover:text-primary"
                  title="Create Playlist"
                  aria-label="Create Playlist"
                >
                  <Plus size={15} strokeWidth={2.2} />
                </button>
              </div>
            </div>
          )}

          <ul className={list}>
            <li>
              <PrefetchNavLink
                to="/library/playlists"
                className={navItemClass}
                title={collapsed ? 'All Playlists' : undefined}
                aria-label={collapsed ? 'All Playlists' : undefined}
                onClick={close}
              >
                <span className={icon}>
                  <ListMusic size={17} strokeWidth={1.9} />
                </span>
                {!collapsed && <span className={navLabel}>All Playlists</span>}
              </PrefetchNavLink>
            </li>
            {collapsed && (
              <li>
                <button
                  type="button"
                  onClick={handleCreatePlaylist}
                  className={itemCollapsed}
                  title="Create Playlist"
                  aria-label="Create Playlist"
                >
                  <Plus size={17} strokeWidth={2} />
                </button>
              </li>
            )}
            {!collapsed &&
              playlists.map((pl) => (
                <li key={pl.id}>
                  <PrefetchNavLink to={`/library/playlist/${encodeURIComponent(pl.id)}`} className={itemExpanded} onClick={close}>
                    <PlaylistCover
                      coverImage={pl.coverImage}
                      tracks={pl.tracks}
                      iconSize={12}
                      className="size-5 flex-none rounded-[5px]"
                    />
                    <span className={navLabel}>{pl.name}</span>
                    <span className="ml-auto tabular-nums type-caption-2 text-tertiary">{pl.tracks.length}</span>
                  </PrefetchNavLink>
                </li>
              ))}
          </ul>
        </div>

        <div className={`flex flex-col gap-2 border-t border-divider pt-3 pb-4 ${collapsed ? 'items-center px-2' : 'px-3.5'}`}>
          {playing && nowPlayingTitle && !collapsed && (
            <div className="flex items-center gap-2 rounded-nav border border-key/20 bg-nav-selected px-2.5 py-1.5">
              <SonicEqualizerBars active />
              <span className="min-w-0 flex-1 truncate type-callout-medium text-primary">{nowPlayingTitle}</span>
            </div>
          )}
          <div className={collapsed ? 'flex flex-col items-center gap-1' : 'flex items-center justify-between pt-0.5'}>
            {!nativeApp ? (
              <PrefetchNavLink
                className={
                  collapsed
                    ? 'grid size-9 place-items-center rounded-nav text-secondary transition-colors hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-key'
                    : 'inline-flex items-center gap-1.5 rounded-nav px-2 py-1 type-callout text-secondary transition-colors hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:font-semibold aria-[current=page]:text-key'
                }
                to="/download"
                title={collapsed ? 'Download App' : undefined}
                aria-label={collapsed ? 'Download App' : undefined}
                onClick={close}
              >
                <Download size={15} strokeWidth={2.1} />
                {!collapsed && <span>Download App</span>}
              </PrefetchNavLink>
            ) : !collapsed ? (
              <span className="ps-1 type-caption-1 text-tertiary">{iosApp ? 'Wavly iOS' : 'Wavly Desktop'}</span>
            ) : null}
            <PrefetchNavLink
              to="/settings"
              className={
                collapsed
                  ? 'grid size-9 place-items-center rounded-nav text-secondary hover:bg-quinary hover:text-primary aria-[current=page]:bg-quinary aria-[current=page]:text-primary'
                  : 'grid size-7 place-items-center rounded-nav text-secondary hover:bg-quinary hover:text-primary aria-[current=page]:bg-quinary aria-[current=page]:text-primary'
              }
              aria-label="Settings"
              title="Settings"
              onClick={close}
            >
              <Settings size={17} strokeWidth={1.9} />
            </PrefetchNavLink>
          </div>
        </div>
      </nav>
      {drawerOpen && (
        <div
          className="absolute inset-0 z-[calc(var(--z-web-chrome)-1)] hidden bg-scrim max-sm:block"
          onClick={close}
          aria-hidden="true"
        />
      )}
      {importOpen && <ImportPlaylistModal onClose={() => setImportOpen(false)} />}
    </>
  );
}
