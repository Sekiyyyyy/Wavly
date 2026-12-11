import { Menu, Search, User } from 'lucide-react';
import { PrefetchLink } from '@/components/PrefetchLink';
import { LogoMark } from '@/components/icons/LogoMark';
import { useSocialStore } from '@/state/social';
import { useSupabaseAuth } from '@/state/supabaseSync';
import { useUi } from '@/state/ui';

/**
 * Clean Mobile / Narrow Top Bar:
 * Left: Drawer trigger | Center: Wavly mark | Right: Search + Profile avatar only.
 * Download App & Settings live inside the slide-over Drawer so the top bar never crowds.
 */
export function MobileTopBar() {
  const setDrawerOpen = useUi((s) => s.setDrawerOpen);
  const session = useSupabaseAuth((s) => s.session);
  const myProfile = useSocialStore((s) => s.myProfile);
  const avatarUrl = myProfile?.avatarUrl ?? session?.avatarUrl ?? null;
  const displayName = myProfile?.displayName || session?.name || '';

  return (
    <header className="hidden max-sm:absolute max-sm:inset-x-0 max-sm:top-0 max-sm:z-[calc(var(--z-web-chrome)-2)] max-sm:flex max-sm:h-(--mobile-top-bar-height) max-sm:items-center max-sm:justify-between max-sm:px-3 max-sm:glass-material">
      <button
        type="button"
        className="grid size-10 cursor-pointer place-items-center rounded-full text-primary transition-colors hover:bg-white/[0.07]"
        aria-label="Open menu"
        onClick={() => setDrawerOpen(true)}
      >
        <Menu size={20} strokeWidth={2} />
      </button>

      <PrefetchLink
        to="/home"
        className="pointer-events-auto absolute left-1/2 inline-flex -translate-x-1/2 items-center gap-2 font-[800] text-[18px] leading-none tracking-[-0.025em] text-primary"
        style={{ fontFamily: 'var(--font-display)' }}
        aria-label="Wavly, Home"
      >
        <LogoMark size={22} variant="accent" />
        <span>Wavly</span>
      </PrefetchLink>

      <div className="flex items-center gap-1.5">
        <PrefetchLink
          to="/search"
          className="grid size-9 place-items-center rounded-full text-secondary transition-colors hover:bg-white/[0.07] hover:text-primary"
          aria-label="Search"
          title="Search"
        >
          <Search size={18} strokeWidth={2} />
        </PrefetchLink>
        <PrefetchLink
          to="/profile"
          className="grid size-9 place-items-center rounded-full text-secondary transition-colors hover:text-primary"
          aria-label="Profile"
          title="Profile"
        >
          {session ? (
            avatarUrl ? (
              <img
                src={avatarUrl}
                alt={displayName || 'Profile'}
                className="size-7 rounded-full object-cover ring-1 ring-white/[0.14]"
                referrerPolicy="no-referrer"
              />
            ) : (
              <span className="grid size-7 place-items-center rounded-full bg-white/[0.12] text-[11px] font-semibold text-primary ring-1 ring-white/[0.14]">
                {(displayName[0] || 'W').toUpperCase()}
              </span>
            )
          ) : (
            <User size={18} strokeWidth={2} />
          )}
        </PrefetchLink>
      </div>
    </header>
  );
}
