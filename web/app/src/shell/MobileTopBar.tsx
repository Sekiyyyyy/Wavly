import { Download, Menu, Search, User } from 'lucide-react';
import { PrefetchLink } from '@/components/PrefetchLink';
import { LogoMark } from '@/components/icons/LogoMark';
import { isInstalledNativeApp } from '@/lib/platform';
import { useSocialStore } from '@/state/social';
import { useSupabaseAuth } from '@/state/supabaseSync';
import { useUi } from '@/state/ui';

/** Below 484px the sidebar folds into this sticky top bar and a slide-over drawer. */
export function MobileTopBar() {
  const setDrawerOpen = useUi((s) => s.setDrawerOpen);
  const nativeApp = isInstalledNativeApp();
  const session = useSupabaseAuth((s) => s.session);
  const myProfile = useSocialStore((s) => s.myProfile);
  const avatarUrl = myProfile?.avatarUrl ?? session?.avatarUrl ?? null;
  return (
    <header className="hidden max-sm:absolute max-sm:inset-x-0 max-sm:top-0 max-sm:z-[calc(var(--z-web-chrome)-2)] max-sm:grid max-sm:h-(--mobile-top-bar-height) max-sm:grid-cols-[72px_1fr_72px] max-sm:items-center max-sm:px-2.5 max-sm:glass-material">
      <button className="grid size-10 place-items-center rounded-full text-primary" aria-label="Open menu" onClick={() => setDrawerOpen(true)}>
        <Menu size={21} strokeWidth={2} />
      </button>
      <PrefetchLink
        to="/home"
        className="inline-flex items-center gap-2 justify-self-center font-[800] text-[18px] leading-none tracking-[-0.025em]"
        style={{ fontFamily: 'var(--font-display)' }}
        aria-label="Wavly, Home"
      >
        <LogoMark size={23} variant="accent" />
        <span>Wavly</span>
      </PrefetchLink>
      <div className="flex items-center justify-end gap-0.5">
        <PrefetchLink
          to="/search"
          className="grid size-9 place-items-center rounded-full text-secondary transition-colors hover:text-primary"
          aria-label="Search"
          title="Search"
        >
          <Search size={18} strokeWidth={2.1} />
        </PrefetchLink>
        {!nativeApp && (
          <PrefetchLink
            to="/download"
            className="grid size-9 place-items-center rounded-full text-secondary transition-colors hover:text-primary"
            aria-label="Download Wavly App"
            title="Download Portal"
          >
            <Download size={18} strokeWidth={2.1} />
          </PrefetchLink>
        )}
        <PrefetchLink
          to="/profile"
          className="grid size-9 place-items-center rounded-full text-secondary transition-colors hover:text-primary"
          aria-label="Profile"
          title="Profile"
        >
          {avatarUrl ? (
            <img src={avatarUrl} alt="Profile" className="size-6 rounded-full object-cover" referrerPolicy="no-referrer" />
          ) : (
            <User size={18} strokeWidth={2.1} />
          )}
        </PrefetchLink>
      </div>
    </header>
  );
}
