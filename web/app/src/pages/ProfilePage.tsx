import {
  Camera,
  Check,
  Edit3,
  Loader2,
  LogOut,
  Play,
  Search,
  Share2,
  UserCheck,
  UserPlus,
  Users,
  X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useParams } from 'react-router';
import { PlaylistCover } from '@/components/PlaylistCover';
import { PrefetchLink } from '@/components/PrefetchLink';
import { LogoMark } from '@/components/icons/LogoMark';
import { TrackShelf } from '@/components/music/ShelfView';
import { useLocalLibrary, type LocalPlaylist } from '@/state/localLibrary';
import { usePlayer } from '@/state/player';
import {
  compressProfileImageFile,
  ensureMyProfile,
  fetchFollowStats,
  fetchProfileByUsername,
  fetchPublicPlaylistsByOwner,
  fetchSuggestedProfiles,
  listFollowProfiles,
  normalizeUsername,
  PUBLIC_WEB_ORIGIN,
  publishSharedPlaylist,
  searchProfiles,
  toggleFollowUser,
  updateMyProfile,
  useSocialStore,
  type FollowStats,
  type SharedPlaylistRecord,
  type UserProfile,
} from '@/state/social';
import { useSupabaseAuth } from '@/state/supabaseSync';

function Avatar({
  src,
  name,
  sizeClass = 'size-10',
  textClass = 'text-[14px]',
}: {
  src: string | null | undefined;
  name: string;
  sizeClass?: string;
  textClass?: string;
}) {
  const initial = (name.trim()[0] || 'W').toUpperCase();
  if (src) {
    return (
      <img
        src={src}
        alt={name}
        className={`${sizeClass} rounded-full object-cover bg-quinary`}
        referrerPolicy="no-referrer"
      />
    );
  }
  return (
    <div
      className={`${sizeClass} grid place-items-center rounded-full bg-white/[0.1] font-semibold text-primary ${textClass}`}
    >
      {initial}
    </div>
  );
}

function EditProfileSheet({
  profile,
  onClose,
  onSaved,
}: {
  profile: UserProfile;
  onClose: () => void;
  onSaved: (next: UserProfile) => void;
}) {
  const [displayName, setDisplayName] = useState(profile.displayName);
  const [username, setUsername] = useState(profile.username);
  const [bio, setBio] = useState(profile.bio);
  const [avatarUrl, setAvatarUrl] = useState<string | null>(profile.avatarUrl);
  const [bannerUrl, setBannerUrl] = useState<string | null>(profile.bannerUrl);
  const [isPublic, setIsPublic] = useState(profile.isPublic);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const avatarInputRef = useRef<HTMLInputElement>(null);
  const bannerInputRef = useRef<HTMLInputElement>(null);

  const handleAvatarFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const dataUrl = await compressProfileImageFile(file, 360, 360, 0.86);
      setAvatarUrl(dataUrl);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal memuat foto profil.');
    }
  };

  const handleBannerFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const dataUrl = await compressProfileImageFile(file, 1440, 480, 0.84);
      setBannerUrl(dataUrl);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal memuat banner.');
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setError(null);
    const res = await updateMyProfile({
      displayName,
      username,
      bio,
      avatarUrl,
      bannerUrl,
      isPublic,
    });
    setSaving(false);
    if (!res.ok || !res.profile) {
      setError(res.error ?? 'Gagal menyimpan profil.');
      return;
    }
    onSaved(res.profile);
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-(--z-modal) grid place-items-center bg-black/65 p-4 backdrop-blur-md"
      onClick={onClose}
    >
      <div
        className="w-full max-w-[480px] overflow-hidden rounded-[20px] border border-white/[0.1] bg-[#16161b]/95 shadow-[0_28px_80px_rgba(0,0,0,0.65)] backdrop-blur-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between px-5 pt-4 pb-3">
          <h2 className="type-title-3-emphasized text-primary">Edit Profile</h2>
          <button
            type="button"
            onClick={onClose}
            className="grid size-7 place-items-center rounded-full text-secondary hover:bg-white/[0.08] hover:text-primary"
            aria-label="Close"
          >
            <X size={16} />
          </button>
        </div>

        <form onSubmit={handleSave} className="max-h-[82vh] overflow-y-auto px-5 pb-5">
          {/* Header Banner picker */}
          <div className="relative h-28 w-full overflow-hidden rounded-[12px] bg-white/[0.05]">
            {bannerUrl ? (
              <img src={bannerUrl} alt="Banner" className="size-full object-cover" />
            ) : avatarUrl ? (
              <img
                src={avatarUrl}
                alt=""
                className="size-full scale-125 object-cover opacity-45 blur-[28px] saturate-150"
                referrerPolicy="no-referrer"
              />
            ) : null}
            <div className="absolute inset-0 bg-gradient-to-t from-black/50 via-transparent to-black/10" />
            <div className="absolute right-2.5 bottom-2.5 flex items-center gap-1.5">
              {bannerUrl && (
                <button
                  type="button"
                  onClick={() => setBannerUrl(null)}
                  className="rounded-pill bg-black/55 px-2.5 py-1 type-caption-2 text-white/85 backdrop-blur-md hover:bg-black/75"
                >
                  Hapus
                </button>
              )}
              <button
                type="button"
                onClick={() => bannerInputRef.current?.click()}
                className="inline-flex items-center gap-1.5 rounded-pill bg-black/55 px-3 py-1 type-caption-2 font-medium text-white backdrop-blur-md hover:bg-black/75"
              >
                <Camera size={12} />
                <span>Header</span>
              </button>
            </div>
            <input ref={bannerInputRef} type="file" accept="image/*" className="hidden" onChange={handleBannerFile} />
          </div>

          {/* Avatar picker */}
          <div className="-mt-9 ml-3.5 flex items-end gap-3">
            <button
              type="button"
              onClick={() => avatarInputRef.current?.click()}
              className="group relative rounded-full bg-[#16161b] p-1"
              title="Ubah foto profil"
            >
              <Avatar src={avatarUrl} name={displayName || username} sizeClass="size-[72px]" textClass="text-[24px]" />
              <span className="absolute inset-1 grid place-items-center rounded-full bg-black/50 opacity-0 transition-opacity group-hover:opacity-100">
                <Camera size={16} className="text-white" />
              </span>
            </button>
            <input ref={avatarInputRef} type="file" accept="image/*" className="hidden" onChange={handleAvatarFile} />
            <button
              type="button"
              onClick={() => avatarInputRef.current?.click()}
              className="mb-1.5 type-caption-1 font-medium text-secondary hover:text-primary"
            >
              Ubah foto
            </button>
            {avatarUrl && (
              <button
                type="button"
                onClick={() => setAvatarUrl(null)}
                className="mb-1.5 type-caption-1 text-tertiary hover:text-primary"
              >
                Reset
              </button>
            )}
          </div>

          <div className="mt-5 flex flex-col gap-3.5">
            <label className="flex flex-col gap-1">
              <span className="type-caption-1 font-medium text-secondary">Nama</span>
              <input
                type="text"
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                maxLength={48}
                required
                className="h-10 rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3 type-body-reduced text-primary outline-none focus:border-white/30"
                placeholder="Nama tampilan"
              />
            </label>

            <label className="flex flex-col gap-1">
              <span className="type-caption-1 font-medium text-secondary">Username</span>
              <div className="flex h-10 items-center rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-3 focus-within:border-white/30">
                <span className="mr-0.5 text-tertiary">@</span>
                <input
                  type="text"
                  value={username}
                  onChange={(e) => setUsername(normalizeUsername(e.target.value))}
                  maxLength={24}
                  required
                  className="w-full bg-transparent type-body-reduced text-primary outline-none"
                  placeholder="username"
                />
              </div>
            </label>

            <label className="flex flex-col gap-1">
              <span className="type-caption-1 font-medium text-secondary">Bio</span>
              <textarea
                value={bio}
                onChange={(e) => setBio(e.target.value)}
                maxLength={220}
                rows={3}
                className="resize-none rounded-[10px] border border-white/[0.1] bg-white/[0.04] p-3 type-body-reduced text-primary outline-none focus:border-white/30"
                placeholder="Tulis bio singkat…"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between py-1">
              <div>
                <div className="type-callout-medium text-primary">Profil Publik</div>
                <div className="type-caption-2 text-tertiary">Bisa ditemukan dan di-follow lewat @{username || 'username'}</div>
              </div>
              <input
                type="checkbox"
                checked={isPublic}
                onChange={(e) => setIsPublic(e.target.checked)}
                className="size-4 accent-(--color-key)"
              />
            </label>

            {error && <p className="type-caption-1 text-red">{error}</p>}

            <div className="mt-2 flex items-center justify-end gap-2">
              <button
                type="button"
                onClick={onClose}
                className="h-9 rounded-pill px-4 type-callout-medium text-secondary hover:bg-white/[0.06] hover:text-primary"
              >
                Batal
              </button>
              <button
                type="submit"
                disabled={saving}
                className="inline-flex h-9 items-center gap-1.5 rounded-pill bg-white px-5 type-callout-emphasized text-black transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                {saving && <Loader2 size={14} className="animate-spin" />}
                <span>Simpan</span>
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}

function PeopleSpotlightModal({
  myUserId,
  onClose,
}: {
  myUserId: string | null;
  onClose: () => void;
}) {
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<UserProfile[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    const q = query.trim();
    const timer = window.setTimeout(() => {
      setLoading(true);
      const req = q ? searchProfiles(q, 14) : fetchSuggestedProfiles(10);
      void req.then((rows) => {
        if (!active) return;
        setResults(rows.filter((u) => u.userId !== myUserId));
        setLoading(false);
      });
    }, q ? 220 : 20);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [query, myUserId]);

  return (
    <div
      className="fixed inset-0 z-(--z-modal) grid place-items-start justify-items-center bg-black/60 pt-[12vh] px-4 backdrop-blur-md"
      onClick={onClose}
    >
      <div
        className="w-full max-w-[460px] overflow-hidden rounded-[20px] border border-white/[0.1] bg-[#16161b]/95 shadow-[0_28px_80px_rgba(0,0,0,0.65)] backdrop-blur-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-2.5 border-b border-white/[0.08] px-4 py-3">
          <Search size={16} className="text-tertiary" />
          <input
            type="text"
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Cari @username atau nama…"
            className="w-full bg-transparent type-body-reduced text-primary outline-none placeholder:text-tertiary"
          />
          <button
            type="button"
            onClick={onClose}
            className="grid size-7 place-items-center rounded-full text-secondary hover:bg-white/[0.08] hover:text-primary"
          >
            <X size={15} />
          </button>
        </div>

        <div className="max-h-[52vh] overflow-y-auto p-2">
          {loading ? (
            <div className="grid place-items-center py-10 text-tertiary">
              <Loader2 size={18} className="animate-spin" />
            </div>
          ) : results.length === 0 ? (
            <div className="py-10 text-center type-callout text-tertiary">
              {query.trim() ? `Tidak ada profil untuk "${query}".` : 'Belum ada pengguna publik lain.'}
            </div>
          ) : (
            <ul className="flex flex-col">
              {results.map((u) => (
                <li key={u.userId}>
                  <PrefetchLink
                    to={`/u/${encodeURIComponent(u.username)}`}
                    onClick={onClose}
                    className="flex items-center gap-3 rounded-[11px] px-3 py-2.5 transition-colors hover:bg-white/[0.06]"
                  >
                    <Avatar src={u.avatarUrl} name={u.displayName} sizeClass="size-10" />
                    <div className="min-w-0 flex-1">
                      <div className="truncate type-body-reduced-emphasized text-primary">{u.displayName}</div>
                      <div className="truncate type-caption-1 text-tertiary">@{u.username}</div>
                    </div>
                  </PrefetchLink>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}

function FollowListModal({
  title,
  userId,
  kind,
  onClose,
}: {
  title: string;
  userId: string;
  kind: 'followers' | 'following';
  onClose: () => void;
}) {
  const [users, setUsers] = useState<UserProfile[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    setLoading(true);
    void listFollowProfiles(userId, kind).then((rows) => {
      if (!active) return;
      setUsers(rows);
      setLoading(false);
    });
    return () => {
      active = false;
    };
  }, [userId, kind]);

  return (
    <div
      className="fixed inset-0 z-(--z-modal) grid place-items-center bg-black/65 p-4 backdrop-blur-md"
      onClick={onClose}
    >
      <div
        className="w-full max-w-[400px] overflow-hidden rounded-[20px] border border-white/[0.1] bg-[#16161b]/95 shadow-2xl backdrop-blur-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-white/[0.08] px-5 py-3.5">
          <h3 className="type-title-3-emphasized text-primary">{title}</h3>
          <button
            type="button"
            onClick={onClose}
            className="grid size-7 place-items-center rounded-full text-secondary hover:bg-white/[0.08] hover:text-primary"
          >
            <X size={15} />
          </button>
        </div>
        <div className="max-h-[58vh] overflow-y-auto p-2">
          {loading ? (
            <div className="grid place-items-center py-10 text-tertiary">
              <Loader2 size={18} className="animate-spin" />
            </div>
          ) : users.length === 0 ? (
            <div className="py-10 text-center type-callout text-tertiary">Belum ada pengguna.</div>
          ) : (
            <ul className="flex flex-col">
              {users.map((u) => (
                <li key={u.userId}>
                  <PrefetchLink
                    to={`/u/${encodeURIComponent(u.username)}`}
                    onClick={onClose}
                    className="flex items-center gap-3 rounded-[11px] px-3 py-2.5 transition-colors hover:bg-white/[0.06]"
                  >
                    <Avatar src={u.avatarUrl} name={u.displayName} sizeClass="size-10" />
                    <div className="min-w-0 flex-1">
                      <div className="truncate type-body-reduced-emphasized text-primary">{u.displayName}</div>
                      <div className="truncate type-caption-1 text-tertiary">@{u.username}</div>
                    </div>
                  </PrefetchLink>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}

/**
 * Native Apple Music / Wavly Profile Page (`/profile` & `/u/:username`):
 * Full-bleed atmospheric header melting seamlessly into `--pageBG`, crisp editorial
 * typography, borderless native shelves (Playlists, Following, Recently Played),
 * Spotlight People Finder modal, and 100% silent background cloud sync (no Sync button).
 */
export default function ProfilePage() {
  const { username: routeUsername } = useParams<{ username?: string }>();
  const navigate = useNavigate();

  const session = useSupabaseAuth((s) => s.session);
  const authBusy = useSupabaseAuth((s) => s.busy);
  const authError = useSupabaseAuth((s) => s.error);
  const signInWithGoogle = useSupabaseAuth((s) => s.signInWithGoogle);
  const signOut = useSupabaseAuth((s) => s.signOut);

  const myProfile = useSocialStore((s) => s.myProfile);
  const history = useLocalLibrary((s) => s.history);
  const localPlaylists = useLocalLibrary((s) => s.playlists);

  const [viewedProfile, setViewedProfile] = useState<UserProfile | null>(null);
  const [loadingProfile, setLoadingProfile] = useState(true);
  const [stats, setStats] = useState<FollowStats>({ followersCount: 0, followingCount: 0, isFollowing: false });
  const [followingUsers, setFollowingUsers] = useState<UserProfile[]>([]);
  const [followBusy, setFollowBusy] = useState(false);
  const [publicPlaylists, setPublicPlaylists] = useState<SharedPlaylistRecord[]>([]);
  const [editOpen, setEditOpen] = useState(false);
  const [peopleOpen, setPeopleOpen] = useState(false);
  const [followModal, setFollowModal] = useState<'followers' | 'following' | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [sharingPlId, setSharingPlId] = useState<string | null>(null);

  const isOwnProfile = useMemo(() => {
    if (!routeUsername) return true;
    if (!session || !myProfile) return false;
    return normalizeUsername(routeUsername) === normalizeUsername(myProfile.username);
  }, [routeUsername, session, myProfile]);

  useEffect(() => {
    document.title = viewedProfile
      ? `${viewedProfile.displayName} (@${viewedProfile.username}) — Wavly`
      : 'Profile — Wavly';
  }, [viewedProfile]);

  const loadTargetProfile = useCallback(async () => {
    setLoadingProfile(true);
    try {
      let target: UserProfile | null = null;
      if (!routeUsername) {
        if (!session) {
          setViewedProfile(null);
          setPublicPlaylists([]);
          setFollowingUsers([]);
          setLoadingProfile(false);
          return;
        }
        target = await ensureMyProfile();
      } else {
        target = await fetchProfileByUsername(routeUsername);
        if (session && !useSocialStore.getState().myProfile) {
          void ensureMyProfile();
        }
      }
      setViewedProfile(target);
      if (target) {
        const [fStats, playlists, following] = await Promise.all([
          fetchFollowStats(target.userId),
          fetchPublicPlaylistsByOwner(target.userId),
          listFollowProfiles(target.userId, 'following'),
        ]);
        setStats(fStats);
        setPublicPlaylists(playlists);
        setFollowingUsers(following);
      } else {
        setPublicPlaylists([]);
        setFollowingUsers([]);
      }
    } finally {
      setLoadingProfile(false);
    }
  }, [routeUsername, session]);

  useEffect(() => {
    void loadTargetProfile();
  }, [loadTargetProfile]);

  const showToast = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 2400);
  };

  const handleToggleFollow = async () => {
    if (!viewedProfile || followBusy) return;
    if (!session) {
      await signInWithGoogle();
      return;
    }
    setFollowBusy(true);
    const prev = stats;
    const optimistic = !prev.isFollowing;
    setStats({
      ...prev,
      isFollowing: optimistic,
      followersCount: Math.max(0, prev.followersCount + (optimistic ? 1 : -1)),
    });
    const res = await toggleFollowUser(viewedProfile.userId, prev.isFollowing);
    setFollowBusy(false);
    if (!res.ok) {
      setStats(prev);
      if (res.error) showToast(res.error);
    }
  };

  const handleCopyProfileLink = async () => {
    if (!fallbackProfile) return;
    const url = `${PUBLIC_WEB_ORIGIN}/u/${encodeURIComponent(fallbackProfile.username)}`;
    await navigator.clipboard?.writeText(url).catch(() => {});
    showToast('Link profil disalin');
  };

  const handleSharePlaylist = async (pl: LocalPlaylist, e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setSharingPlId(pl.id);
    const res = await publishSharedPlaylist(pl);
    setSharingPlId(null);
    if (res.ok && res.shareUrl) {
      await navigator.clipboard?.writeText(res.shareUrl).catch(() => {});
      showToast(`Link "${pl.name}" disalin`);
      if (viewedProfile) {
        void fetchPublicPlaylistsByOwner(viewedProfile.userId).then(setPublicPlaylists);
      }
    } else if (res.error) {
      showToast(res.error);
    }
  };

  // Minimal signed-out view
  if (!routeUsername && !session) {
    return (
      <div className="mx-auto flex min-h-[65vh] max-w-[440px] flex-col items-center justify-center px-(--body-gutter) text-center">
        <LogoMark size={40} variant="shaded" className="text-primary" />
        <h1
          className="mt-5 text-[28px] font-[800] tracking-[-0.03em] text-primary"
          style={{ fontFamily: 'var(--font-display)' }}
        >
          Sign in to Wavly
        </h1>
        <p className="mt-2 type-body-reduced text-secondary">
          Library, playlist, dan histori kamu tersinkron otomatis antara laptop dan HP — plus profil publik &amp; follow teman.
        </p>
        {authError && <p className="mt-3 type-caption-1 text-red">{authError}</p>}
        <button
          type="button"
          disabled={authBusy}
          onClick={() => void signInWithGoogle()}
          className="mt-6 inline-flex h-10 items-center gap-2 rounded-pill bg-white px-6 type-callout-emphasized text-black transition-opacity hover:opacity-90 disabled:opacity-50"
        >
          {authBusy && <Loader2 size={14} className="animate-spin" />}
          <span>Continue with Google</span>
        </button>
      </div>
    );
  }

  if (loadingProfile) {
    return (
      <div className="grid min-h-[55vh] place-items-center text-tertiary">
        <Loader2 size={22} className="animate-spin" />
      </div>
    );
  }

  const fallbackProfile: UserProfile | null =
    viewedProfile ??
    (isOwnProfile && session
      ? {
          userId: session.userId,
          username: normalizeUsername(session.email.split('@')[0] || session.name || 'listener') || 'wavly_user',
          displayName: session.name,
          bio: '',
          avatarUrl: session.avatarUrl,
          bannerUrl: null,
          isPublic: true,
          updatedAt: new Date().toISOString(),
        }
      : null);

  if (!fallbackProfile) {
    return (
      <div className="mx-auto flex min-h-[55vh] max-w-[460px] flex-col items-center justify-center px-(--body-gutter) text-center">
        <h1 className="type-title-1-emphasized text-primary">Profil tidak ditemukan</h1>
        <p className="mt-2 type-body-reduced text-secondary">
          @{routeUsername} belum terdaftar atau profilnya diatur privat.
        </p>
        <button
          type="button"
          onClick={() => navigate('/profile')}
          className="mt-5 h-9 rounded-pill bg-white/[0.08] px-5 type-callout-medium text-primary hover:bg-white/[0.14]"
        >
          Kembali ke Profil
        </button>
      </div>
    );
  }

  const playlistCount = isOwnProfile ? localPlaylists.length : publicPlaylists.length;

  return (
    <div className="pb-16">
      {toast && (
        <div className="fixed right-6 bottom-28 z-50 flex items-center gap-2 rounded-pill border border-white/[0.12] bg-[#18181f]/90 px-4 py-2 type-callout-medium text-primary shadow-xl backdrop-blur-xl">
          <Check size={14} className="text-green" />
          <span>{toast}</span>
        </div>
      )}

      {/* Full-bleed Apple Music style atmospheric hero — zero boxy frame */}
      <header className="relative overflow-hidden">
        <div className="relative h-[220px] w-full sm:h-[260px]">
          {fallbackProfile.bannerUrl ? (
            <img src={fallbackProfile.bannerUrl} alt="" className="size-full object-cover" />
          ) : fallbackProfile.avatarUrl ? (
            <img
              src={fallbackProfile.avatarUrl}
              alt=""
              className="size-full scale-125 object-cover opacity-50 blur-[56px] saturate-150"
              referrerPolicy="no-referrer"
            />
          ) : (
            <div className="size-full bg-[linear-gradient(180deg,rgba(255,255,255,0.06)_0%,transparent_100%)]" />
          )}
          <div
            className="pointer-events-none absolute inset-0 bg-[linear-gradient(180deg,rgba(0,0,0,0.18)_0%,color-mix(in_srgb,var(--pageBG)_72%,transparent)_68%,var(--pageBG)_100%)]"
            aria-hidden="true"
          />
        </div>

        <div className="relative -mt-20 flex flex-wrap items-end justify-between gap-6 px-(--body-gutter) pb-6 max-sm:-mt-16">
          <div className="flex items-end gap-5 max-sm:flex-col max-sm:items-start max-sm:gap-3.5">
            {isOwnProfile ? (
              <button
                type="button"
                onClick={() => setEditOpen(true)}
                className="group relative flex-none rounded-full shadow-[0_14px_42px_rgba(0,0,0,0.55)]"
                title="Edit Profile"
              >
                <Avatar
                  src={fallbackProfile.avatarUrl}
                  name={fallbackProfile.displayName}
                  sizeClass="size-[128px] max-sm:size-[96px]"
                  textClass="text-[40px]"
                />
                <span className="absolute inset-0 grid place-items-center rounded-full bg-black/45 opacity-0 transition-opacity group-hover:opacity-100">
                  <Camera size={22} className="text-white" />
                </span>
              </button>
            ) : (
              <div className="flex-none rounded-full shadow-[0_14px_42px_rgba(0,0,0,0.55)]">
                <Avatar
                  src={fallbackProfile.avatarUrl}
                  name={fallbackProfile.displayName}
                  sizeClass="size-[128px] max-sm:size-[96px]"
                  textClass="text-[40px]"
                />
              </div>
            )}

            <div className="min-w-0 pb-1">
              <p className="type-caption-1 font-medium text-secondary">@{fallbackProfile.username}</p>
              <h1
                className="mt-0.5 text-[clamp(28px,3.6vw,44px)] font-[800] leading-[1.06] tracking-[-0.03em] text-primary"
                style={{ fontFamily: 'var(--font-display)' }}
              >
                {fallbackProfile.displayName}
              </h1>
              {fallbackProfile.bio && (
                <p className="mt-2 max-w-[540px] type-body-reduced text-secondary">{fallbackProfile.bio}</p>
              )}
              <div className="mt-2.5 flex flex-wrap items-center gap-x-2 gap-y-1 type-callout text-secondary">
                <button
                  type="button"
                  onClick={() => setFollowModal('followers')}
                  className="transition-colors hover:text-primary"
                >
                  <span className="font-semibold text-primary">{stats.followersCount}</span> Followers
                </button>
                <span className="text-tertiary">·</span>
                <button
                  type="button"
                  onClick={() => setFollowModal('following')}
                  className="transition-colors hover:text-primary"
                >
                  <span className="font-semibold text-primary">{stats.followingCount}</span> Following
                </button>
                <span className="text-tertiary">·</span>
                <span>
                  <span className="font-semibold text-primary">{playlistCount}</span> Playlists
                </span>
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2 pb-1">
            {isOwnProfile ? (
              <>
                <button
                  type="button"
                  onClick={() => setEditOpen(true)}
                  className="inline-flex h-9 items-center gap-1.5 rounded-pill bg-white/[0.09] px-4 type-callout-medium text-primary transition-colors hover:bg-white/[0.15]"
                >
                  <Edit3 size={14} />
                  <span>Edit Profile</span>
                </button>
                <button
                  type="button"
                  onClick={() => setPeopleOpen(true)}
                  className="inline-flex h-9 items-center gap-1.5 rounded-pill bg-white/[0.06] px-3.5 type-callout-medium text-secondary transition-colors hover:bg-white/[0.12] hover:text-primary"
                  title="Cari & follow pengguna lain"
                >
                  <Users size={14} />
                  <span>Find People</span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleCopyProfileLink()}
                  className="grid size-9 place-items-center rounded-full bg-white/[0.06] text-secondary transition-colors hover:bg-white/[0.12] hover:text-primary"
                  title="Share Profile"
                  aria-label="Share Profile"
                >
                  <Share2 size={15} />
                </button>
                <button
                  type="button"
                  onClick={() => {
                    signOut();
                    useSocialStore.getState().setMyProfile(null);
                  }}
                  className="grid size-9 place-items-center rounded-full bg-white/[0.06] text-tertiary transition-colors hover:bg-white/[0.12] hover:text-primary"
                  title="Sign Out"
                  aria-label="Sign Out"
                >
                  <LogOut size={15} />
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  disabled={followBusy}
                  onClick={() => void handleToggleFollow()}
                  className={`inline-flex h-9 items-center gap-1.5 rounded-pill px-5 type-callout-emphasized transition-all ${
                    stats.isFollowing
                      ? 'bg-white/[0.1] text-primary hover:bg-white/[0.16]'
                      : 'bg-key text-white hover:brightness-110'
                  }`}
                >
                  {followBusy ? (
                    <Loader2 size={14} className="animate-spin" />
                  ) : stats.isFollowing ? (
                    <UserCheck size={15} />
                  ) : (
                    <UserPlus size={15} />
                  )}
                  <span>{stats.isFollowing ? 'Following' : 'Follow'}</span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleCopyProfileLink()}
                  className="grid size-9 place-items-center rounded-full bg-white/[0.06] text-secondary transition-colors hover:bg-white/[0.12] hover:text-primary"
                  title="Share Profile"
                  aria-label="Share Profile"
                >
                  <Share2 size={15} />
                </button>
              </>
            )}
          </div>
        </div>
      </header>

      {/* Borderless Native Playlists Grid */}
      <section className="mx-(--body-gutter) mt-6">
        <div className="flex items-baseline justify-between">
          <h2 className="type-title-2-emphasized text-primary">
            {isOwnProfile ? 'Playlists' : 'Public Playlists'}
          </h2>
          {isOwnProfile && localPlaylists.length > 0 && (
            <PrefetchLink to="/library/playlists" className="type-callout text-secondary hover:text-primary">
              See All
            </PrefetchLink>
          )}
        </div>

        {isOwnProfile ? (
          localPlaylists.length === 0 ? (
            <p className="mt-3 type-callout text-tertiary">Belum ada playlist.</p>
          ) : (
            <div className="mt-4 grid grid-cols-2 gap-x-5 gap-y-6 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
              {localPlaylists.map((pl) => (
                <div key={pl.id} className="group flex flex-col">
                  <PrefetchLink to={`/library/playlist/${encodeURIComponent(pl.id)}`} className="relative block">
                    <div className="relative overflow-hidden rounded-(--radius-artwork-large) bg-quinary shadow-[0_6px_22px_rgba(0,0,0,0.28)]">
                      <PlaylistCover
                        coverImage={pl.coverImage}
                        tracks={pl.tracks}
                        className="aspect-square w-full transition-transform duration-300 group-hover:scale-[1.03]"
                        iconSize={36}
                      />
                      <div className="pointer-events-none absolute inset-0 bg-black/0 transition-colors group-hover:bg-black/25" />
                      {pl.tracks.length > 0 && (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            usePlayer.getState().playTracks(pl.tracks, 0, { title: pl.name, type: 'playlist', id: pl.id });
                          }}
                          className="absolute right-2.5 bottom-2.5 grid size-9 place-items-center rounded-full bg-key text-white opacity-0 shadow-lg transition-all group-hover:opacity-100 hover:scale-105"
                          aria-label={`Play ${pl.name}`}
                        >
                          <Play size={15} fill="currentColor" className="translate-x-[1px]" />
                        </button>
                      )}
                      <button
                        type="button"
                        disabled={sharingPlId === pl.id}
                        onClick={(e) => void handleSharePlaylist(pl, e)}
                        className="absolute top-2.5 right-2.5 grid size-8 place-items-center rounded-full bg-black/55 text-white opacity-0 backdrop-blur-md transition-opacity group-hover:opacity-100 hover:bg-black/80"
                        title="Share playlist link"
                        aria-label={`Share ${pl.name}`}
                      >
                        {sharingPlId === pl.id ? <Loader2 size={13} className="animate-spin" /> : <Share2 size={13} />}
                      </button>
                    </div>
                    <div className="mt-2 truncate type-body-reduced-emphasized text-primary">{pl.name}</div>
                    <div className="truncate type-caption-1 text-secondary">
                      {pl.tracks.length} {pl.tracks.length === 1 ? 'song' : 'songs'}
                    </div>
                  </PrefetchLink>
                </div>
              ))}
            </div>
          )
        ) : publicPlaylists.length === 0 ? (
          <p className="mt-3 type-callout text-tertiary">Belum ada playlist publik.</p>
        ) : (
          <div className="mt-4 grid grid-cols-2 gap-x-5 gap-y-6 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
            {publicPlaylists.map((pl) => (
              <PrefetchLink key={pl.id} to={`/p/${encodeURIComponent(pl.id)}`} className="group flex flex-col">
                <div className="relative overflow-hidden rounded-(--radius-artwork-large) bg-quinary shadow-[0_6px_22px_rgba(0,0,0,0.28)]">
                  <PlaylistCover
                    coverImage={pl.coverImage}
                    tracks={pl.tracks}
                    className="aspect-square w-full transition-transform duration-300 group-hover:scale-[1.03]"
                    iconSize={36}
                  />
                </div>
                <div className="mt-2 truncate type-body-reduced-emphasized text-primary">{pl.name}</div>
                <div className="truncate type-caption-1 text-secondary">{pl.tracks.length} songs</div>
              </PrefetchLink>
            ))}
          </div>
        )}
      </section>

      {/* Following — Native Apple Music Circle Row */}
      {followingUsers.length > 0 && (
        <section className="mx-(--body-gutter) mt-10">
          <h2 className="type-title-2-emphasized text-primary">Following</h2>
          <div className="mt-4 grid grid-cols-3 gap-5 sm:grid-cols-5 md:grid-cols-6 lg:grid-cols-7">
            {followingUsers.slice(0, 14).map((u) => (
              <PrefetchLink
                key={u.userId}
                to={`/u/${encodeURIComponent(u.username)}`}
                className="group flex flex-col items-center text-center"
              >
                <div className="overflow-hidden rounded-full shadow-[0_6px_18px_rgba(0,0,0,0.3)] transition-transform duration-200 group-hover:scale-[1.03]">
                  <Avatar src={u.avatarUrl} name={u.displayName} sizeClass="size-[104px] max-sm:size-[84px]" textClass="text-[28px]" />
                </div>
                <div className="mt-2 w-full truncate type-callout-medium text-primary">{u.displayName}</div>
                <div className="w-full truncate type-caption-2 text-tertiary">@{u.username}</div>
              </PrefetchLink>
            ))}
          </div>
        </section>
      )}

      {/* Recently Played — Wavly's REAL native TrackShelf */}
      {isOwnProfile && history.length > 0 && (
        <div className="mt-8">
          <TrackShelf
            title="Recently Played"
            to="/library/recent"
            tracks={history.slice(0, 16)}
            source={{ title: 'Recently Played', type: 'playlist', id: 'recent' }}
          />
        </div>
      )}

      {editOpen && (
        <EditProfileSheet
          profile={fallbackProfile}
          onClose={() => setEditOpen(false)}
          onSaved={(updated) => {
            setViewedProfile(updated);
            showToast('Profil diperbarui');
            if (routeUsername && normalizeUsername(routeUsername) !== updated.username) {
              navigate(`/u/${encodeURIComponent(updated.username)}`, { replace: true });
            }
          }}
        />
      )}

      {peopleOpen && <PeopleSpotlightModal myUserId={session?.userId ?? null} onClose={() => setPeopleOpen(false)} />}

      {followModal && (
        <FollowListModal
          title={followModal === 'followers' ? 'Followers' : 'Following'}
          userId={fallbackProfile.userId}
          kind={followModal}
          onClose={() => setFollowModal(null)}
        />
      )}
    </div>
  );
}
