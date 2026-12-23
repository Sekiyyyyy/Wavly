import { LogOut, User } from 'lucide-react';
import { useCallback, useState } from 'react';
import { useNavigate } from 'react-router';
import { Menu, MenuItem, MenuSeparator } from '@/components/Menu';
import { useSocialStore } from '@/state/social';
import { useSupabaseAuth } from '@/state/supabaseSync';

/** The Wavly account at the foot of the sidebar: the way in, or who is signed in and their menu. */
export function SidebarAccount({ collapsed, onNavigate }: { collapsed: boolean; onNavigate: () => void }) {
  const navigate = useNavigate();
  const session = useSupabaseAuth((s) => s.session);
  const signOut = useSupabaseAuth((s) => s.signOut);
  const myProfile = useSocialStore((s) => s.myProfile);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const close = useCallback(() => setAnchor(null), []);

  const name = session ? myProfile?.displayName || session.name || 'Wavly User' : 'Sign in';
  const avatarUrl = session ? (myProfile?.avatarUrl ?? session.avatarUrl ?? null) : null;
  const openProfile = () => {
    close();
    onNavigate();
    navigate('/profile');
  };

  return (
    <>
      <button
        type="button"
        onClick={(event) => (session ? setAnchor(event.currentTarget) : openProfile())}
        className={`flex cursor-pointer items-center text-secondary transition-colors hover:bg-quinary hover:text-primary aria-expanded:bg-quinary ${
          collapsed ? 'size-9 justify-center rounded-full' : 'h-9 min-w-0 flex-1 gap-2.5 rounded-[9px] px-1.5'
        }`}
        aria-haspopup={session ? 'menu' : undefined}
        aria-expanded={session ? anchor !== null : undefined}
        aria-label={collapsed ? name : undefined}
        title={collapsed ? name : undefined}
      >
        <span className="grid size-[26px] flex-none place-items-center overflow-hidden rounded-full bg-quaternary">
          {avatarUrl ? (
            <img src={avatarUrl} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
          ) : session ? (
            <span className="type-callout-emphasized text-primary">{name.slice(0, 1).toUpperCase()}</span>
          ) : (
            <User size={15} strokeWidth={2} />
          )}
        </span>
        {!collapsed && <span className="truncate type-callout-medium">{name}</span>}
      </button>
      {anchor && (
        <Menu anchor={anchor} placement="above-start" onClose={close} label="Account">
          <MenuItem icon={<User size={15} />} onSelect={openProfile}>
            Profile
          </MenuItem>
          <MenuSeparator />
          <MenuItem
            icon={<LogOut size={15} />}
            destructive
            onSelect={() => {
              close();
              signOut();
              useSocialStore.getState().setMyProfile(null);
            }}
          >
            Sign Out
          </MenuItem>
        </Menu>
      )}
    </>
  );
}
