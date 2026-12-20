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
  'group relative flex h-9 items-center gap-2.5 mb-0.5 px-2.5 rounded-[9px] type-body-reduced text-secondary transition-colors duration-150 hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary aria-[current=page]:font-semibold';

const itemCollapsed =
  'group relative mx-auto mb-1 grid size-10 place-items-center rounded-[9px] text-secondary transition-colors duration-150 hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary';

const icon =
  'inline-grid size-5 flex-none place-items-center text-secondary transition-colors group-hover:text-primary group-aria-[current=page]:text-key';
const navLabel = 'min-w-0 truncate';
const sectionHeader = 'mt-5 mb-1 px-2.5 type-[600_10.5px/14px] text-tertiary uppercase tracking-[0.07em]';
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
  const activePlaylistId = usePlayer((s) => {
    const src = s.queue[s.index]?.source;
    return src?.type === 'playlist' ? src.id ?? null : null;
  });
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
          className={`flex items-center ${
            collapsed ? 'flex-col justify-center gap-2 py-3' : 'h-[56px] justify-between px-4'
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

        <div className={`min-h-0 flex-1 overflow-y-auto overscroll-none [scrollbar-width:none] ${collapsed ? 'px-2' : 'px-3.5'}`}>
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
              playlists.map((pl) => {
                const isPlPlaying = playing && activePlaylistId === pl.id;
                return (
                  <li key={pl.id}>
                    <PrefetchNavLink
                      to={`/library/playlist/${encodeURIComponent(pl.id)}`}
                      className="group relative mb-0.5 flex items-center gap-2.5 rounded-[9px] px-2 py-1.5 text-secondary transition-colors duration-150 hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary"
                      onClick={close}
                    >
                      <PlaylistCover
                        coverImage={pl.coverImage}
                        tracks={pl.tracks}
                        iconSize={15}
                        className="size-9 flex-none rounded-[6px]"
                      />
                      <div className="min-w-0 flex-1">
                        <p className={`truncate type-body font-medium leading-tight ${isPlPlaying ? 'text-key' : 'text-primary'}`}>
                          {pl.name}
                        </p>
                        <p className="mt-0.5 truncate type-caption-2 text-tertiary">
                          Playlist · {pl.tracks.length}
                        </p>
                      </div>
                      {isPlPlaying && <SonicEqualizerBars active />}
                    </PrefetchNavLink>
                  </li>
                );
              })}
          </ul>
        </div>

        <div className={`flex flex-none border-t border-divider/60 ${collapsed ? 'flex-col items-center gap-1 py-2.5 px-2' : 'h-[50px] items-center justify-between px-3.5'}`}>
          {!nativeApp ? (
            <PrefetchNavLink
              className={
                collapsed
                  ? 'grid size-9 place-items-center rounded-[9px] text-secondary transition-colors hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary'
                  : 'inline-flex items-center gap-1.5 rounded-[8px] px-2 py-1 type-callout text-secondary transition-colors hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:font-semibold aria-[current=page]:text-primary'
              }
              to="/download"
              title={collapsed ? 'Download App' : undefined}
              aria-label={collapsed ? 'Download App' : undefined}
              onClick={close}
            >
              <Download size={14} strokeWidth={2.1} />
              {!collapsed && <span>Download App</span>}
            </PrefetchNavLink>
          ) : !collapsed ? (
            <span className="ps-1 type-caption-2 text-tertiary">{iosApp ? 'Wavly iOS' : 'Wavly Desktop'}</span>
          ) : null}
          <PrefetchNavLink
            to="/settings"
            className={
              collapsed
                ? 'grid size-9 place-items-center rounded-[9px] text-secondary transition-colors hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary'
                : 'grid size-7 place-items-center rounded-[8px] text-secondary transition-colors hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary'
            }
            aria-label="Settings"
            title="Settings"
            onClick={close}
          >
              <Settings size={17} strokeWidth={1.9} />
            </PrefetchNavLink>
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
