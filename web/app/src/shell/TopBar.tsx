import { ChevronLeft, ChevronRight, Home, PanelRight, Radio, User } from 'lucide-react';
import { useLocation, useNavigate, useSearchParams } from 'react-router';
import { PrefetchNavLink } from '@/components/PrefetchLink';
import { SearchField } from '@/components/music/SearchField';
import { useSocialStore } from '@/state/social';
import { useSupabaseAuth } from '@/state/supabaseSync';
import { useUi } from '@/state/ui';

const navBtn =
  'grid size-8 flex-none place-items-center rounded-full border border-divider bg-quinary text-secondary transition-colors hover:bg-quaternary hover:text-primary';

/**
 * Sticky global top bar (Spotify-inspired obsidian glass):
 * Back/Forward navigation, Home shortcut, live Search field, Listen Together,
 * and Right Now-Playing Dock toggle.
 */
export function TopBar() {
  const navigate = useNavigate();
  const location = useLocation();
  const [params] = useSearchParams();
  const rightDockOpen = useUi((s) => s.rightDockOpen);
  const toggleRightDock = useUi((s) => s.toggleRightDock);
  const session = useSupabaseAuth((s) => s.session);
  const myProfile = useSocialStore((s) => s.myProfile);
  const displayName = myProfile?.displayName || session?.name || '';
  const avatarUrl = myProfile?.avatarUrl ?? session?.avatarUrl ?? null;

  const initialQuery = location.pathname === '/search' ? (params.get('q') ?? '') : '';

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
      className="sticky top-0 z-[calc(var(--z-default)+8)] flex h-[60px] items-center justify-between gap-3 px-(--body-gutter) max-sm:hidden before:pointer-events-none before:absolute before:inset-0 before:-z-1 before:border-b before:border-divider/70 before:bg-header-material before:[backdrop-filter:saturate(190%)_blur(22px)]"
      aria-label="Top navigation"
    >
      <div className="flex items-center gap-1.5">
        <button type="button" className={navBtn} onClick={() => navigate(-1)} aria-label="Back" title="Back">
          <ChevronLeft size={17} strokeWidth={2.2} />
        </button>
        <button type="button" className={navBtn} onClick={() => navigate(1)} aria-label="Forward" title="Forward">
          <ChevronRight size={17} strokeWidth={2.2} />
        </button>
        <PrefetchNavLink
          to="/home"
          className={`${navBtn} ml-1 aria-[current=page]:border-key/40 aria-[current=page]:bg-nav-selected aria-[current=page]:text-key`}
          aria-label="Home"
          title="Home"
        >
          <Home size={16} strokeWidth={2.1} />
        </PrefetchNavLink>
      </div>

      <div className="flex min-w-0 flex-1 justify-center px-2">
        <SearchField
          initial={initialQuery}
          onSearch={handleSearch}
          className="w-[min(460px,100%)]"
          placeholder="What do you want to play?"
        />
      </div>

      <div className="flex items-center gap-1.5">
        <PrefetchNavLink
          to="/listen-together"
          className="inline-flex h-8 flex-none items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3 type-callout-medium text-secondary transition-colors hover:bg-quaternary hover:text-primary aria-[current=page]:border-key/40 aria-[current=page]:bg-nav-selected aria-[current=page]:text-key"
          title="Listen Together"
        >
          <Radio size={14} strokeWidth={2.1} />
          <span className="max-lg:hidden">Listen Together</span>
        </PrefetchNavLink>
        <button
          type="button"
          onClick={toggleRightDock}
          className={`${navBtn} ${
            rightDockOpen ? 'border-key/40 bg-nav-selected text-key' : ''
          }`}
          aria-label={rightDockOpen ? 'Hide Now Playing panel' : 'Show Now Playing panel'}
          aria-pressed={rightDockOpen}
          title={rightDockOpen ? 'Hide Now Playing panel' : 'Show Now Playing panel'}
        >
          <PanelRight size={16} strokeWidth={2} />
        </button>
        <PrefetchNavLink
          to="/profile"
          className="inline-flex h-8 flex-none items-center gap-2 rounded-pill border border-divider bg-quinary pr-3 pl-1 type-callout-medium text-secondary transition-colors hover:bg-quaternary hover:text-primary aria-[current=page]:border-key/40 aria-[current=page]:bg-nav-selected aria-[current=page]:text-primary"
          title={session ? `${displayName} · Wavly Profile` : 'Sign in to Wavly Profile'}
        >
          {session ? (
            avatarUrl ? (
              <img
                src={avatarUrl}
                alt={displayName}
                className="size-6 rounded-full object-cover"
                referrerPolicy="no-referrer"
              />
            ) : (
              <span className="grid size-6 place-items-center rounded-full wavly-gradient-bg text-[11px] font-bold text-white">
                {(displayName[0] || 'W').toUpperCase()}
              </span>
            )
          ) : (
            <span className="grid size-6 place-items-center rounded-full bg-white/10 text-secondary">
              <User size={13} />
            </span>
          )}
          <span className="max-w-[110px] truncate max-md:hidden">
            {session ? myProfile?.username ? `@${myProfile.username}` : displayName : 'Sign In'}
          </span>
        </PrefetchNavLink>
      </div>
    </header>
  );
}
