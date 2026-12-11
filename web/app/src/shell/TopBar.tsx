import { ChevronLeft, ChevronRight, LogOut, PanelRight, Settings, User } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useLocation, useNavigate, useSearchParams } from 'react-router';
import { PrefetchLink } from '@/components/PrefetchLink';
import { SearchField } from '@/components/music/SearchField';
import { useSocialStore } from '@/state/social';
import { useSupabaseAuth } from '@/state/supabaseSync';
import { useUi } from '@/state/ui';

const ghostBtn =
  'grid size-8 flex-none cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary';

/**
 * Calm, zero-duplication top bar:
 * - Left: Back / Forward history chevrons
 * - Center: Focused global search bar
 * - Right: Now-Playing dock toggle + clean circular avatar with Account popover menu
 */
export function TopBar() {
  const navigate = useNavigate();
  const location = useLocation();
  const [params] = useSearchParams();
  const rightDockOpen = useUi((s) => s.rightDockOpen);
  const toggleRightDock = useUi((s) => s.toggleRightDock);
  const session = useSupabaseAuth((s) => s.session);
  const signOut = useSupabaseAuth((s) => s.signOut);
  const myProfile = useSocialStore((s) => s.myProfile);

  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  const displayName = myProfile?.displayName || session?.name || '';
  const handle = myProfile?.username ? `@${myProfile.username}` : session?.email || '';
  const avatarUrl = myProfile?.avatarUrl ?? session?.avatarUrl ?? null;

  const initialQuery = location.pathname === '/search' ? (params.get('q') ?? '') : '';

  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [menuOpen]);

  const handleSearch = (query: string) => {
    const trimmed = query.trim();
    if (trimmed) {
      navigate(`/search?q=${encodeURIComponent(trimmed)}`);
    } else if (location.pathname === '/search') {
      navigate('/search');
    }
  };

  return (
    <header
      className="sticky top-0 z-[calc(var(--z-default)+8)] flex h-[56px] items-center justify-between gap-4 px-(--body-gutter) max-sm:hidden before:pointer-events-none before:absolute before:inset-0 before:-z-1 before:border-b before:border-divider/60 before:bg-header-material before:[backdrop-filter:saturate(180%)_blur(20px)]"
      aria-label="Top navigation"
    >
      <div className="flex items-center gap-0.5">
        <button type="button" className={ghostBtn} onClick={() => navigate(-1)} aria-label="Back" title="Back">
          <ChevronLeft size={18} strokeWidth={2} />
        </button>
        <button type="button" className={ghostBtn} onClick={() => navigate(1)} aria-label="Forward" title="Forward">
          <ChevronRight size={18} strokeWidth={2} />
        </button>
      </div>

      <div className="flex min-w-0 flex-1 justify-center">
        <SearchField
          initial={initialQuery}
          onSearch={handleSearch}
          className="w-[min(420px,100%)]"
          placeholder="Search songs, artists, albums…"
        />
      </div>

      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={toggleRightDock}
          className={`${ghostBtn} ${rightDockOpen ? 'bg-white/[0.08] text-primary' : ''}`}
          aria-label={rightDockOpen ? 'Hide Now Playing panel' : 'Show Now Playing panel'}
          aria-pressed={rightDockOpen}
          title={rightDockOpen ? 'Hide Now Playing panel' : 'Show Now Playing panel'}
        >
          <PanelRight size={16} strokeWidth={1.9} />
        </button>

        {session ? (
          <div className="relative" ref={menuRef}>
            <button
              type="button"
              onClick={() => setMenuOpen((v) => !v)}
              className="grid size-8 cursor-pointer place-items-center overflow-hidden rounded-full ring-1 ring-white/[0.14] transition-opacity hover:opacity-90"
              aria-label="Account menu"
              aria-expanded={menuOpen}
              title={displayName || 'Wavly Account'}
            >
              {avatarUrl ? (
                <img
                  src={avatarUrl}
                  alt={displayName}
                  className="size-full object-cover"
                  referrerPolicy="no-referrer"
                />
              ) : (
                <span className="grid size-full place-items-center bg-white/[0.12] text-[12px] font-semibold text-primary">
                  {(displayName[0] || 'W').toUpperCase()}
                </span>
              )}
            </button>

            {menuOpen && (
              <div className="absolute right-0 mt-2 w-[224px] overflow-hidden rounded-[14px] border border-white/[0.1] bg-[#16161c]/95 p-1.5 shadow-[0_20px_56px_rgba(0,0,0,0.65)] backdrop-blur-2xl">
                <div className="px-2.5 py-2">
                  <div className="truncate type-callout-emphasized text-primary">{displayName || 'Wavly User'}</div>
                  {handle && <div className="truncate type-caption-2 text-tertiary">{handle}</div>}
                </div>
                <div className="my-1 h-px bg-white/[0.07]" />
                <PrefetchLink
                  to="/profile"
                  onClick={() => setMenuOpen(false)}
                  className="flex items-center gap-2.5 rounded-[9px] px-2.5 py-2 type-callout text-secondary transition-colors hover:bg-white/[0.07] hover:text-primary"
                >
                  <User size={15} />
                  <span>Profile</span>
                </PrefetchLink>
                <PrefetchLink
                  to="/settings"
                  onClick={() => setMenuOpen(false)}
                  className="flex items-center gap-2.5 rounded-[9px] px-2.5 py-2 type-callout text-secondary transition-colors hover:bg-white/[0.07] hover:text-primary"
                >
                  <Settings size={15} />
                  <span>Settings</span>
                </PrefetchLink>
                <div className="my-1 h-px bg-white/[0.07]" />
                <button
                  type="button"
                  onClick={() => {
                    setMenuOpen(false);
                    signOut();
                    useSocialStore.getState().setMyProfile(null);
                  }}
                  className="flex w-full cursor-pointer items-center gap-2.5 rounded-[9px] px-2.5 py-2 type-callout text-secondary transition-colors hover:bg-red/12 hover:text-red"
                >
                  <LogOut size={15} />
                  <span>Sign Out</span>
                </button>
              </div>
            )}
          </div>
        ) : (
          <PrefetchLink
            to="/profile"
            className="inline-flex h-8 flex-none items-center rounded-pill bg-white/[0.1] px-3.5 type-callout-medium text-primary transition-colors hover:bg-white/[0.16]"
          >
            Sign In
          </PrefetchLink>
        )}
      </div>
    </header>
  );
}
