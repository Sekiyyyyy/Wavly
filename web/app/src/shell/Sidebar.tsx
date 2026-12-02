import { Clock, Download, Heart, ListMusic, Plus, Radio, Settings } from 'lucide-react';
import { PrefetchLink, PrefetchNavLink } from '@/components/PrefetchLink';
import { LogoMark } from '@/components/icons/LogoMark';
import { SonicEqualizerBars } from '@/components/SonicWaveVisualizer';
import { HomeIcon, NewIcon, SearchIcon, type NavIconProps } from '@/components/icons/NavIcons';
import { useLocalLibrary } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';

interface NavItem {
  to: string;
  label: string;
  Icon: (props: NavIconProps) => React.ReactNode;
}

const PRIMARY: NavItem[] = [
  { to: '/search', label: 'Search', Icon: SearchIcon },
  { to: '/home', label: 'Home', Icon: HomeIcon },
  { to: '/new', label: 'New', Icon: NewIcon },
];

// Wavly Sonic Glass nav row: active item carries subtle sonic tint + left glow pill.
const item =
  'group relative flex h-9 items-center gap-2.5 mb-1 px-2.5 py-1 rounded-nav type-body-reduced text-secondary transition-colors duration-150 hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary aria-[current=page]:font-semibold before:pointer-events-none before:absolute before:left-0 before:top-2 before:bottom-2 before:w-[3px] before:rounded-full before:opacity-0 before:transition-opacity before:wavly-gradient-bg aria-[current=page]:before:opacity-100';
const icon =
  'inline-grid size-6 flex-none place-items-center text-secondary transition-colors group-hover:text-primary group-aria-[current=page]:text-key';
const navLabel = 'min-w-0 truncate';
const sectionHeader = 'mt-4 px-2.5 py-1 type-callout-emphasized text-tertiary uppercase tracking-[0.06em]';
const list = 'flex flex-col';

function NavList({ items, onNavigate }: { items: NavItem[]; onNavigate: () => void }) {
  return (
    <ul className={list}>
      {items.map(({ to, label, Icon }) => (
        <li key={to}>
          <PrefetchNavLink to={to} className={item} onClick={onNavigate}>
            <Icon size={24} className={icon} />
            <span className={navLabel}>{label}</span>
          </PrefetchNavLink>
        </li>
      ))}
    </ul>
  );
}

/** Wavly Obsidian & Sonic Glass Sidebar — standalone, zero extension required. */
export function Sidebar() {
  const drawerOpen = useUi((s) => s.drawerOpen);
  const setDrawerOpen = useUi((s) => s.setDrawerOpen);
  const playing = usePlayer((s) => s.status === 'playing' || s.status === 'buffering');
  const nowPlayingTitle = usePlayer((s) => s.nowPlaying?.title ?? null);
  const likedCount = useLocalLibrary((s) => s.liked.length);
  const playlists = useLocalLibrary((s) => s.playlists);
  const createPlaylist = useLocalLibrary((s) => s.createPlaylist);
  const close = () => setDrawerOpen(false);

  const handleCreatePlaylist = () => {
    const name = window.prompt('Create new playlist:', 'My Wavly Mix');
    if (name && name.trim()) {
      createPlaylist(name.trim());
    }
  };

  return (
    <>
      <nav
        className="absolute inset-y-0 left-0 z-(--z-web-chrome) flex w-(--web-navigation-width) flex-col glass-material max-sm:w-[min(300px,82vw)] max-sm:-translate-x-full max-sm:shadow-glass max-sm:transition-transform max-sm:duration-(--duration-panel) max-sm:ease-panel max-sm:data-[open=true]:translate-none"
        data-open={drawerOpen}
        aria-label="Main"
      >
        <div className="mt-2 flex h-18 items-center justify-between px-5">
          <PrefetchLink to="/home" className="inline-flex items-center gap-2.5 rounded-[8px]" aria-label="Wavly, Home" onClick={close}>
            <LogoMark size={28} variant="shaded" className="text-primary" />
            <span
              className="font-[800] text-[21px] leading-none tracking-[-0.03em] text-primary"
              style={{ fontFamily: 'var(--font-display)' }}
            >
              Wavly
            </span>
          </PrefetchLink>
          <span className="rounded-pill border border-key/30 bg-nav-selected px-2 py-0.5 type-caption-2 tracking-[0.1em] text-key uppercase">
            Sonic
          </span>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-3.5 [scrollbar-width:none]">
          <NavList items={PRIMARY} onNavigate={close} />
          <div className="mt-0.5">
            <PrefetchNavLink to="/listen-together" className={item} onClick={close}>
              <span className={icon}>
                <Radio size={18} strokeWidth={2} />
              </span>
              <span className={navLabel}>Listen Together</span>
            </PrefetchNavLink>
          </div>

          <h2 className={sectionHeader}>Your Library</h2>
          <ul className={list}>
            <li>
              <PrefetchNavLink to="/library/recent" className={item} onClick={close}>
                <span className={icon}>
                  <Clock size={17} strokeWidth={2} />
                </span>
                <span className={navLabel}>Recently Played</span>
              </PrefetchNavLink>
            </li>
            <li>
              <PrefetchNavLink to="/library/songs" className={item} onClick={close}>
                <span className={icon}>
                  <Heart size={17} strokeWidth={2} />
                </span>
                <span className={navLabel}>Liked Songs</span>
                {likedCount > 0 && (
                  <span className="ml-auto rounded-pill bg-quinary px-2 py-0.5 type-caption-2 text-secondary">{likedCount}</span>
                )}
              </PrefetchNavLink>
            </li>
          </ul>

          <div className="mt-4 flex items-center justify-between px-2.5 py-1">
            <h2 className="type-callout-emphasized text-tertiary uppercase tracking-[0.06em]">Playlists</h2>
            <button
              type="button"
              onClick={handleCreatePlaylist}
              className="grid size-6 place-items-center rounded-[6px] text-secondary transition-colors hover:bg-quinary hover:text-primary"
              title="Create Playlist"
              aria-label="Create Playlist"
            >
              <Plus size={15} strokeWidth={2.2} />
            </button>
          </div>
          <ul className={list}>
            <li>
              <PrefetchNavLink to="/library/playlists" className={item} onClick={close}>
                <span className={icon}>
                  <ListMusic size={17} strokeWidth={1.9} />
                </span>
                <span className={navLabel}>All Playlists</span>
              </PrefetchNavLink>
            </li>
            {playlists.map((pl) => (
              <li key={pl.id}>
                <PrefetchNavLink to={`/library/playlist/${encodeURIComponent(pl.id)}`} className={item} onClick={close}>
                  <span className={icon}>
                    <ListMusic size={16} strokeWidth={1.8} />
                  </span>
                  <span className={navLabel}>{pl.name}</span>
                  <span className="ml-auto type-caption-2 text-tertiary">{pl.tracks.length}</span>
                </PrefetchNavLink>
              </li>
            ))}
          </ul>
        </div>

        <div className="flex flex-col gap-2 border-t border-divider px-3.5 pt-3 pb-5">
          {playing && nowPlayingTitle && (
            <div className="flex items-center gap-2 rounded-nav border border-key/25 bg-nav-selected px-2.5 py-1.5">
              <SonicEqualizerBars active />
              <span className="min-w-0 flex-1 truncate type-callout-medium text-primary">{nowPlayingTitle}</span>
            </div>
          )}
          <div className="flex items-center justify-between pt-1">
            <PrefetchNavLink
              className="inline-flex items-center gap-1.5 rounded-nav px-2 py-1 type-callout text-secondary transition-colors hover:bg-quinary hover:text-primary aria-[current=page]:bg-nav-selected aria-[current=page]:font-semibold aria-[current=page]:text-key"
              to="/download"
              onClick={close}
            >
              <Download size={14} strokeWidth={2.2} />
              <span>Download APK / EXE</span>
            </PrefetchNavLink>
            <PrefetchNavLink
              to="/settings"
              className="grid size-7 place-items-center rounded-nav text-secondary hover:bg-quinary hover:text-primary aria-[current=page]:bg-quinary aria-[current=page]:text-primary"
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
    </>
  );
}
