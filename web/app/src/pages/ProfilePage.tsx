import {
  Camera,
  Check,
  Cloud,
  Copy,
  Edit3,
  Heart,
  ListMusic,
  Loader2,
  LogOut,
  Play,
  RefreshCw,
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
import { Artwork } from '@/components/music/Artwork';
import { syncWithWavlyCloud, useLocalLibrary, type LocalPlaylist } from '@/state/localLibrary';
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

function AvatarCircle({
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
        className={`${sizeClass} rounded-full object-cover ring-2 ring-white/15`}
        referrerPolicy="no-referrer"
      />
    );
  }
  return (
    <div
      className={`${sizeClass} grid place-items-center rounded-full wavly-gradient-bg font-bold text-white ring-2 ring-white/15 ${textClass}`}
    >
      {initial}
    </div>
  );
}

function formatLastSynced(ts: number | null): string {
  if (!ts) return 'Belum disinkronkan';
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 15) return 'Baru saja disinkronkan';
  if (diffSec < 60) return `${diffSec} detik lalu`;
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins} menit lalu`;
  return new Date(ts).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function EditProfileModal({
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
      const dataUrl = await compressProfileImageFile(file, 320, 320, 0.85);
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
      const dataUrl = await compressProfileImageFile(file, 1280, 420, 0.82);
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
      className="fixed inset-0 z-(--z-modal) grid place-items-center bg-black/70 p-4 backdrop-blur-md"
      onClick={onClose}
    >
      <div
        className="w-full max-w-[520px] overflow-hidden rounded-[22px] border border-white/12 bg-[#121218]/95 shadow-[0_24px_80px_rgba(0,0,0,0.65)] backdrop-blur-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-divider px-5 py-4">
          <h2 className="type-title-3-emphasized text-primary">Edit Profile</h2>
          <button
            type="button"
            onClick={onClose}
            className="grid size-8 place-items-center rounded-full text-secondary hover:bg-quinary hover:text-primary"
            aria-label="Close"
          >
            <X size={17} />
          </button>
        </div>

        <form onSubmit={handleSave} className="max-h-[82vh] overflow-y-auto p-5">
          {/* Banner preview & uploader */}
          <div className="relative h-32 w-full overflow-hidden rounded-[16px] border border-white/10 bg-gradient-to-br from-[#2a1638] via-[#13182b] to-[#0f1f24]">
            {bannerUrl && <img src={bannerUrl} alt="Banner" className="size-full object-cover" />}
            <div className="absolute inset-0 bg-gradient-to-t from-black/55 via-transparent to-black/15" />
            <div className="absolute right-3 bottom-3 flex items-center gap-2">
              {bannerUrl && (
                <button
                  type="button"
                  onClick={() => setBannerUrl(null)}
                  className="rounded-pill bg-black/60 px-2.5 py-1 type-caption-1 text-white/85 backdrop-blur-md hover:bg-black/80"
                >
                  Hapus Banner
                </button>
              )}
              <button
                type="button"
                onClick={() => bannerInputRef.current?.click()}
                className="inline-flex items-center gap-1.5 rounded-pill border border-white/15 bg-black/60 px-3 py-1.5 type-caption-1 font-medium text-white backdrop-blur-md hover:bg-black/80"
              >
                <Camera size={13} />
                <span>Ganti Banner</span>
              </button>
            </div>
            <input ref={bannerInputRef} type="file" accept="image/*" className="hidden" onChange={handleBannerFile} />
          </div>

          {/* Avatar preview & uploader */}
          <div className="-mt-10 ml-4 flex items-end gap-3.5">
            <div className="relative">
              <AvatarCircle src={avatarUrl} name={displayName || username} sizeClass="size-20" textClass="text-[26px]" />
              <button
                type="button"
                onClick={() => avatarInputRef.current?.click()}
                className="absolute right-0 bottom-0 grid size-7 place-items-center rounded-full border border-white/20 bg-black/80 text-white shadow-md hover:bg-black"
                aria-label="Ganti foto profil"
                title="Ganti foto profil"
              >
                <Camera size={13} />
              </button>
              <input ref={avatarInputRef} type="file" accept="image/*" className="hidden" onChange={handleAvatarFile} />
            </div>
            {avatarUrl && (
              <button
                type="button"
                onClick={() => setAvatarUrl(null)}
                className="mb-1 type-caption-1 text-tertiary hover:text-primary"
              >
                Reset avatar
              </button>
            )}
          </div>

          <div className="mt-5 flex flex-col gap-4">
            <label className="flex flex-col gap-1.5">
              <span className="type-caption-1 font-semibold text-secondary">Display Name</span>
              <input
                type="text"
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                maxLength={48}
                required
                className="h-10 rounded-[11px] border border-divider bg-quinary px-3.5 type-body-reduced text-primary outline-none focus:border-key"
                placeholder="Nama kamu di Wavly"
              />
            </label>

            <label className="flex flex-col gap-1.5">
              <span className="type-caption-1 font-semibold text-secondary">Username</span>
              <div className="flex h-10 items-center rounded-[11px] border border-divider bg-quinary px-3 focus-within:border-key">
                <span className="mr-1 text-tertiary">@</span>
                <input
                  type="text"
                  value={username}
                  onChange={(e) => setUsername(normalizeUsername(e.target.value))}
                  maxLength={24}
                  required
                  className="w-full bg-transparent type-body-reduced text-primary outline-none"
                  placeholder="username_kamu"
                />
              </div>
              <span className="type-caption-2 text-tertiary">
                Link profil: {PUBLIC_WEB_ORIGIN}/u/{username || 'username'}
              </span>
            </label>

            <label className="flex flex-col gap-1.5">
              <span className="type-caption-1 font-semibold text-secondary">Bio</span>
              <textarea
                value={bio}
                onChange={(e) => setBio(e.target.value)}
                maxLength={220}
                rows={3}
                className="resize-none rounded-[11px] border border-divider bg-quinary p-3 type-body-reduced text-primary outline-none focus:border-key"
                placeholder="Ceritain vibe musik kamu..."
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between rounded-[12px] border border-divider bg-quinary/70 px-3.5 py-2.5">
              <div>
                <div className="type-callout-emphasized text-primary">Profil Publik</div>
                <div className="type-caption-1 text-tertiary">
                  Bisa ditemukan pengguna lain & di-follow via @{username || 'username'}
                </div>
              </div>
              <input
                type="checkbox"
                checked={isPublic}
                onChange={(e) => setIsPublic(e.target.checked)}
                className="size-4 accent-(--color-key)"
              />
            </label>

            {error && (
              <div className="rounded-[10px] border border-red-500/30 bg-red-500/12 px-3.5 py-2 type-caption-1 text-red-300">
                {error}
              </div>
            )}

            <div className="mt-1 flex items-center justify-end gap-2">
              <button
                type="button"
                onClick={onClose}
                className="h-9 rounded-pill px-4 type-callout-medium text-secondary hover:bg-quinary hover:text-primary"
              >
                Batal
              </button>
              <button
                type="submit"
                disabled={saving}
                className="inline-flex h-9 items-center gap-1.5 rounded-pill wavly-gradient-bg px-5 type-callout-emphasized text-white shadow-sm disabled:opacity-60"
              >
                {saving && <Loader2 size={14} className="animate-spin" />}
                <span>Simpan Profil</span>
              </button>
            </div>
          </div>
        </form>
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
      className="fixed inset-0 z-(--z-modal) grid place-items-center bg-black/70 p-4 backdrop-blur-md"
      onClick={onClose}
    >
      <div
        className="w-full max-w-[420px] overflow-hidden rounded-[20px] border border-white/12 bg-[#121218]/95 shadow-2xl backdrop-blur-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-divider px-5 py-3.5">
          <h3 className="type-title-3-emphasized text-primary">{title}</h3>
          <button
            type="button"
            onClick={onClose}
            className="grid size-8 place-items-center rounded-full text-secondary hover:bg-quinary hover:text-primary"
          >
            <X size={16} />
          </button>
        </div>
        <div className="max-h-[60vh] overflow-y-auto p-3">
          {loading ? (
            <div className="grid place-items-center py-10 text-secondary">
              <Loader2 size={20} className="animate-spin" />
            </div>
          ) : users.length === 0 ? (
            <div className="py-10 text-center type-callout text-tertiary">Belum ada pengguna di daftar ini.</div>
          ) : (
            <ul className="flex flex-col gap-1">
              {users.map((u) => (
                <li key={u.userId}>
                  <PrefetchLink
                    to={`/u/${encodeURIComponent(u.username)}`}
                    onClick={onClose}
                    className="flex items-center gap-3 rounded-[12px] px-3 py-2.5 transition-colors hover:bg-quinary"
                  >
                    <AvatarCircle src={u.avatarUrl} name={u.displayName} sizeClass="size-10" />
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

export default function ProfilePage() {
  const { username: routeUsername } = useParams<{ username?: string }>();
  const navigate = useNavigate();

  const session = useSupabaseAuth((s) => s.session);
  const authBusy = useSupabaseAuth((s) => s.busy);
  const authError = useSupabaseAuth((s) => s.error);
  const syncing = useSupabaseAuth((s) => s.syncing);
  const lastSyncedAt = useSupabaseAuth((s) => s.lastSyncedAt);
  const signInWithGoogle = useSupabaseAuth((s) => s.signInWithGoogle);
  const signOut = useSupabaseAuth((s) => s.signOut);

  const myProfile = useSocialStore((s) => s.myProfile);
  const schemaMissing = useSocialStore((s) => s.schemaMissing);

  const liked = useLocalLibrary((s) => s.liked);
  const history = useLocalLibrary((s) => s.history);
  const localPlaylists = useLocalLibrary((s) => s.playlists);

  const [viewedProfile, setViewedProfile] = useState<UserProfile | null>(null);
  const [loadingProfile, setLoadingProfile] = useState(true);
  const [stats, setStats] = useState<FollowStats>({ followersCount: 0, followingCount: 0, isFollowing: false });
  const [followBusy, setFollowBusy] = useState(false);
  const [publicPlaylists, setPublicPlaylists] = useState<SharedPlaylistRecord[]>([]);
  const [editOpen, setEditOpen] = useState(false);
  const [followModal, setFollowModal] = useState<'followers' | 'following' | null>(null);
  const [copiedNotice, setCopiedNotice] = useState<string | null>(null);
  const [sharingPlId, setSharingPlId] = useState<string | null>(null);

  // People finder state
  const [peopleQuery, setPeopleQuery] = useState('');
  const [peopleResults, setPeopleResults] = useState<UserProfile[]>([]);
  const [searchingPeople, setSearchingPeople] = useState(false);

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
        const [fStats, playlists] = await Promise.all([
          fetchFollowStats(target.userId),
          fetchPublicPlaylistsByOwner(target.userId),
        ]);
        setStats(fStats);
        setPublicPlaylists(playlists);
      } else {
        setPublicPlaylists([]);
      }
    } finally {
      setLoadingProfile(false);
    }
  }, [routeUsername, session]);

  useEffect(() => {
    void loadTargetProfile();
  }, [loadTargetProfile]);

  // Debounced user discovery search
  useEffect(() => {
    let active = true;
    const q = peopleQuery.trim();
    const timer = window.setTimeout(() => {
      setSearchingPeople(true);
      const req = q ? searchProfiles(q, 10) : fetchSuggestedProfiles(6);
      void req.then((rows) => {
        if (!active) return;
        setPeopleResults(rows.filter((p) => p.userId !== session?.userId));
        setSearchingPeople(false);
      });
    }, q ? 260 : 50);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [peopleQuery, session?.userId]);

  const showToast = (msg: string) => {
    setCopiedNotice(msg);
    window.setTimeout(() => setCopiedNotice((cur) => (cur === msg ? null : cur)), 2400);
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
    if (!viewedProfile) return;
    const url = `${PUBLIC_WEB_ORIGIN}/u/${encodeURIComponent(viewedProfile.username)}`;
    await navigator.clipboard?.writeText(url).catch(() => {});
    showToast('Link profil disalin!');
  };

  const handleManualSync = async () => {
    const ok = await syncWithWavlyCloud({ force: true });
    showToast(ok ? 'Library tersinkron dengan Cloud!' : 'Gagal sinkronisasi — cek koneksi.');
  };

  const handleQuickSharePlaylist = async (pl: LocalPlaylist) => {
    setSharingPlId(pl.id);
    const res = await publishSharedPlaylist(pl);
    setSharingPlId(null);
    if (res.ok && res.shareUrl) {
      await navigator.clipboard?.writeText(res.shareUrl).catch(() => {});
      showToast(`Link playlist "${pl.name}" disalin!`);
      if (viewedProfile) {
        void fetchPublicPlaylistsByOwner(viewedProfile.userId).then(setPublicPlaylists);
      }
    } else if (res.error) {
      showToast(res.error);
    }
  };

  // Signed-out hero when visiting /profile
  if (!routeUsername && !session) {
    return (
      <div className="mx-auto max-w-[760px] px-(--body-gutter) py-12">
        <div className="relative overflow-hidden rounded-[26px] border border-white/10 bg-[#121219]/90 p-8 text-center shadow-[0_20px_60px_rgba(0,0,0,0.45)] backdrop-blur-2xl">
          <div className="pointer-events-none absolute -top-24 left-1/2 h-56 w-[420px] -translate-x-1/2 rounded-full bg-key/20 blur-[90px]" />
          <div className="relative mx-auto grid size-16 place-items-center rounded-full wavly-gradient-bg shadow-lg">
            <Users size={28} className="text-white" />
          </div>
          <h1 className="relative mt-5 type-large-title text-primary">Wavly Profile & Cloud Sync</h1>
          <p className="relative mx-auto mt-2.5 max-w-[460px] type-body-reduced text-secondary">
            Masuk dengan akun Google untuk sinkronisasi otomatis Laptop ↔ HP, custom profil &amp; banner, follow teman, dan share playlist ala Spotify.
          </p>
          {authError && (
            <p className="relative mt-3 type-caption-1 text-red-400">{authError}</p>
          )}
          <button
            type="button"
            disabled={authBusy}
            onClick={() => void signInWithGoogle()}
            className="relative mt-6 inline-flex h-11 items-center gap-2.5 rounded-pill wavly-gradient-bg px-7 type-body-reduced-emphasized text-white shadow-lg transition-transform hover:scale-[1.02] active:scale-[0.98] disabled:opacity-60"
          >
            {authBusy ? <Loader2 size={16} className="animate-spin" /> : <Cloud size={17} />}
            <span>Masuk dengan Google</span>
          </button>
        </div>
      </div>
    );
  }

  if (loadingProfile) {
    return (
      <div className="grid min-h-[55vh] place-items-center text-secondary">
        <Loader2 size={24} className="animate-spin" />
      </div>
    );
  }

  // Graceful fallback if social_schema.sql hasn't been executed yet in Supabase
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
      <div className="mx-auto max-w-[680px] px-(--body-gutter) py-16 text-center">
        <h1 className="type-title-1-emphasized text-primary">Profil tidak ditemukan</h1>
        <p className="mt-2 type-body-reduced text-secondary">
          Pengguna <span className="font-semibold text-primary">@{routeUsername}</span> belum terdaftar atau profilnya bersifat privat.
        </p>
        <button
          type="button"
          onClick={() => navigate('/profile')}
          className="mt-6 rounded-pill border border-divider bg-quinary px-5 py-2 type-callout-emphasized text-primary hover:bg-quaternary"
        >
          Kembali ke Profil Saya
        </button>
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-[1060px] px-(--body-gutter) pt-5 pb-16">
      {copiedNotice && (
        <div className="fixed right-6 bottom-28 z-50 flex items-center gap-2 rounded-pill border border-white/15 bg-black/85 px-4 py-2 type-callout-medium text-white shadow-xl backdrop-blur-xl">
          <Check size={14} className="text-emerald-400" />
          <span>{copiedNotice}</span>
        </div>
      )}

      {schemaMissing && isOwnProfile && (
        <div className="mb-4 rounded-[16px] border border-amber-400/25 bg-amber-500/10 px-4 py-3 type-callout text-amber-200">
          <strong>Setup 1x di Supabase:</strong> Jalankan file <code>supabase/social_schema.sql</code> di Supabase SQL Editor agar custom profil, follow, dan share playlist langsung aktif untuk semua device.
        </div>
      )}

      {/* Hero Profile Card — Obsidian & Sonic Glass */}
      <section className="overflow-hidden rounded-[26px] border border-white/10 bg-[#121218]/80 shadow-[0_20px_60px_rgba(0,0,0,0.4)] backdrop-blur-2xl">
        <div className="relative h-44 w-full overflow-hidden bg-gradient-to-br from-[#351740] via-[#15182e] to-[#0e222a] sm:h-52">
          {fallbackProfile.bannerUrl ? (
            <img src={fallbackProfile.bannerUrl} alt="Profile banner" className="size-full object-cover" />
          ) : (
            <div
              className="size-full opacity-90"
              style={{
                background:
                  'radial-gradient(circle at 18% 25%, rgba(250,45,72,0.42), transparent 52%), radial-gradient(circle at 82% 20%, rgba(99,102,241,0.34), transparent 50%), linear-gradient(135deg, #12121a 0%, #1d1527 55%, #0d1924 100%)',
              }}
            />
          )}
          <div className="absolute inset-0 bg-gradient-to-t from-[#121218] via-black/25 to-transparent" />
        </div>

        <div className="relative px-6 pb-6 sm:px-8">
          <div className="-mt-14 flex flex-wrap items-end justify-between gap-4">
            <div className="flex items-end gap-4">
              <div className="rounded-full bg-[#121218] p-1.5 shadow-xl">
                <AvatarCircle
                  src={fallbackProfile.avatarUrl}
                  name={fallbackProfile.displayName}
                  sizeClass="size-24 sm:size-28"
                  textClass="text-[36px]"
                />
              </div>
              <div className="pb-1">
                <h1
                  className="text-[26px] font-[800] leading-tight tracking-[-0.025em] text-primary sm:text-[32px]"
                  style={{ fontFamily: 'var(--font-display)' }}
                >
                  {fallbackProfile.displayName}
                </h1>
                <div className="mt-0.5 flex flex-wrap items-center gap-2 type-callout text-secondary">
                  <span>@{fallbackProfile.username}</span>
                  <span className="text-tertiary">•</span>
                  <button
                    type="button"
                    onClick={() => setFollowModal('followers')}
                    className="transition-colors hover:text-primary"
                  >
                    <strong className="font-semibold text-primary">{stats.followersCount}</strong> Followers
                  </button>
                  <span className="text-tertiary">•</span>
                  <button
                    type="button"
                    onClick={() => setFollowModal('following')}
                    className="transition-colors hover:text-primary"
                  >
                    <strong className="font-semibold text-primary">{stats.followingCount}</strong> Following
                  </button>
                </div>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {isOwnProfile ? (
                <>
                  <button
                    type="button"
                    onClick={() => setEditOpen(true)}
                    className="inline-flex h-9 items-center gap-1.5 rounded-pill border border-white/15 bg-white/8 px-4 type-callout-emphasized text-primary transition-colors hover:bg-white/15"
                  >
                    <Edit3 size={14} />
                    <span>Edit Profile</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleCopyProfileLink()}
                    className="inline-flex h-9 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3.5 type-callout-medium text-secondary transition-colors hover:bg-quaternary hover:text-primary"
                    title="Salin link profil"
                  >
                    <Share2 size={14} />
                    <span>Share</span>
                  </button>
                  <button
                    type="button"
                    disabled={syncing}
                    onClick={() => void handleManualSync()}
                    className="inline-flex h-9 items-center gap-1.5 rounded-pill border border-key/35 bg-nav-selected px-3.5 type-callout-medium text-key transition-colors hover:bg-key/20 disabled:opacity-60"
                    title="Sinkronkan Liked Songs, History & Playlist dengan HP"
                  >
                    <RefreshCw size={14} className={syncing ? 'animate-spin' : ''} />
                    <span>{syncing ? 'Syncing…' : 'Sync Now'}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      signOut();
                      useSocialStore.getState().setMyProfile(null);
                    }}
                    className="grid size-9 place-items-center rounded-full border border-divider bg-quinary text-secondary transition-colors hover:border-red-500/40 hover:bg-red-500/15 hover:text-red-300"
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
                        ? 'border border-white/20 bg-white/10 text-primary hover:bg-white/15'
                        : 'wavly-gradient-bg text-white shadow-md hover:brightness-110'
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
                    className="inline-flex h-9 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3.5 type-callout-medium text-secondary hover:bg-quaternary hover:text-primary"
                  >
                    <Copy size={14} />
                    <span>Share Profile</span>
                  </button>
                </>
              )}
            </div>
          </div>

          {fallbackProfile.bio && (
            <p className="mt-4 max-w-[680px] whitespace-pre-line type-body-reduced text-secondary">
              {fallbackProfile.bio}
            </p>
          )}

          {isOwnProfile && (
            <div className="mt-5 flex flex-wrap items-center gap-3 border-t border-divider/70 pt-4 type-caption-1 text-tertiary">
              <span className="inline-flex items-center gap-1.5 rounded-pill bg-quinary px-3 py-1 text-secondary">
                <Cloud size={13} className="text-emerald-400" />
                <span>Wavly Cloud · {formatLastSynced(lastSyncedAt)}</span>
              </span>
              <span className="inline-flex items-center gap-1.5 rounded-pill bg-quinary px-3 py-1">
                <Heart size={12} className="text-key" />
                <span>{liked.length} Liked</span>
              </span>
              <span className="inline-flex items-center gap-1.5 rounded-pill bg-quinary px-3 py-1">
                <ListMusic size={12} className="text-secondary" />
                <span>{localPlaylists.length} Playlists</span>
              </span>
            </div>
          )}
        </div>
      </section>

      {/* Discover & Follow Listeners */}
      <section className="mt-7 rounded-[22px] border border-divider bg-quinary/45 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="type-title-3-emphasized text-primary">Temukan &amp; Follow Pengguna Wavly</h2>
            <p className="type-caption-1 text-tertiary">Cari berdasarkan @username atau nama tampilan</p>
          </div>
          <div className="relative w-full sm:w-72">
            <Search size={15} className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-tertiary" />
            <input
              type="text"
              value={peopleQuery}
              onChange={(e) => setPeopleQuery(e.target.value)}
              placeholder="Cari @username..."
              className="h-9 w-full rounded-pill border border-divider bg-quinary pr-3 pl-9 type-callout text-primary outline-none focus:border-key"
            />
          </div>
        </div>

        <div className="mt-4">
          {searchingPeople ? (
            <div className="flex items-center gap-2 py-4 type-caption-1 text-tertiary">
              <Loader2 size={14} className="animate-spin" />
              <span>Mencari pengguna…</span>
            </div>
          ) : peopleResults.length === 0 ? (
            <p className="py-3 type-caption-1 text-tertiary">
              {peopleQuery.trim()
                ? `Belum ada profil publik dengan kata kunci "${peopleQuery}".`
                : 'Belum ada pengguna publik lain. Ajak temanmu login di Wavly!'}
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
              {peopleResults.map((u) => (
                <PrefetchLink
                  key={u.userId}
                  to={`/u/${encodeURIComponent(u.username)}`}
                  className="flex items-center gap-3 rounded-[14px] border border-divider/70 bg-[#14141c]/70 p-3 transition-colors hover:border-white/15 hover:bg-quinary"
                >
                  <AvatarCircle src={u.avatarUrl} name={u.displayName} sizeClass="size-11" />
                  <div className="min-w-0 flex-1">
                    <div className="truncate type-callout-emphasized text-primary">{u.displayName}</div>
                    <div className="truncate type-caption-1 text-tertiary">@{u.username}</div>
                  </div>
                </PrefetchLink>
              ))}
            </div>
          )}
        </div>
      </section>

      {/* Public Playlists */}
      <section className="mt-8">
        <div className="flex items-center justify-between">
          <h2 className="type-title-2-emphasized text-primary">
            {isOwnProfile ? 'Playlist Kamu' : `Public Playlists`}
          </h2>
          {isOwnProfile && (
            <PrefetchLink to="/library/playlists" className="type-callout-medium text-key hover:underline">
              Kelola Semua
            </PrefetchLink>
          )}
        </div>

        {isOwnProfile ? (
          localPlaylists.length === 0 ? (
            <p className="mt-3 type-callout text-tertiary">Belum ada playlist. Buat playlist pertamamu dari sidebar!</p>
          ) : (
            <div className="mt-4 grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4">
              {localPlaylists.map((pl) => (
                <div
                  key={pl.id}
                  className="group relative flex flex-col overflow-hidden rounded-[16px] border border-divider/80 bg-quinary/60 p-3 transition-colors hover:bg-quaternary/70"
                >
                  <PrefetchLink to={`/library/playlist/${encodeURIComponent(pl.id)}`} className="block">
                    <PlaylistCover
                      coverImage={pl.coverImage}
                      tracks={pl.tracks}
                      className="aspect-square w-full rounded-[11px]"
                      iconSize={34}
                    />
                    <div className="mt-3 truncate type-body-reduced-emphasized text-primary">{pl.name}</div>
                    <div className="mt-0.5 truncate type-caption-1 text-tertiary">
                      {pl.tracks.length} lagu {pl.shareId ? '• Public Link' : ''}
                    </div>
                  </PrefetchLink>
                  <button
                    type="button"
                    disabled={sharingPlId === pl.id}
                    onClick={() => void handleQuickSharePlaylist(pl)}
                    className="mt-2.5 inline-flex h-8 w-full items-center justify-center gap-1.5 rounded-[10px] border border-divider bg-black/30 type-caption-1 font-medium text-secondary transition-colors hover:border-white/20 hover:text-primary"
                  >
                    {sharingPlId === pl.id ? <Loader2 size={12} className="animate-spin" /> : <Share2 size={12} />}
                    <span>{pl.shareId ? 'Copy Share Link' : 'Share Playlist'}</span>
                  </button>
                </div>
              ))}
            </div>
          )
        ) : publicPlaylists.length === 0 ? (
          <p className="mt-3 type-callout text-tertiary">Pengguna ini belum membagikan playlist publik.</p>
        ) : (
          <div className="mt-4 grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4">
            {publicPlaylists.map((pl) => (
              <PrefetchLink
                key={pl.id}
                to={`/p/${encodeURIComponent(pl.id)}`}
                className="group flex flex-col overflow-hidden rounded-[16px] border border-divider/80 bg-quinary/60 p-3 transition-colors hover:bg-quaternary/70"
              >
                <PlaylistCover
                  coverImage={pl.coverImage}
                  tracks={pl.tracks}
                  className="aspect-square w-full rounded-[11px]"
                  iconSize={34}
                />
                <div className="mt-3 truncate type-body-reduced-emphasized text-primary">{pl.name}</div>
                <div className="mt-0.5 truncate type-caption-1 text-tertiary">{pl.tracks.length} lagu</div>
              </PrefetchLink>
            ))}
          </div>
        )}
      </section>

      {/* Recently Played (own profile) */}
      {isOwnProfile && history.length > 0 && (
        <section className="mt-9">
          <div className="flex items-center justify-between">
            <h2 className="type-title-2-emphasized text-primary">Recently Played</h2>
            <PrefetchLink to="/library/recent" className="type-callout-medium text-key hover:underline">
              Lihat Semua
            </PrefetchLink>
          </div>
          <div className="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-2">
            {history.slice(0, 6).map((t) => (
              <button
                key={t.videoId}
                type="button"
                onClick={() =>
                  usePlayer.getState().playTracks(
                    history,
                    history.findIndex((x) => x.videoId === t.videoId),
                    { title: 'Recently Played', type: 'playlist', id: 'recent' },
                  )
                }
                className="group flex items-center gap-3 rounded-[13px] border border-transparent bg-quinary/50 p-2.5 text-left transition-colors hover:border-divider hover:bg-quinary"
              >
                <div className="relative size-11 flex-none overflow-hidden rounded-[8px]">
                  <Artwork src={t.thumbnail} displayWidth={44} />
                  <div className="absolute inset-0 grid place-items-center bg-black/45 opacity-0 transition-opacity group-hover:opacity-100">
                    <Play size={14} className="fill-white text-white" />
                  </div>
                </div>
                <div className="min-w-0 flex-1">
                  <div className="truncate type-callout-emphasized text-primary">{t.title}</div>
                  <div className="truncate type-caption-1 text-secondary">
                    {t.artists.map((a) => a.name).join(', ') || 'Unknown Artist'}
                  </div>
                </div>
              </button>
            ))}
          </div>
        </section>
      )}

      {editOpen && (
        <EditProfileModal
          profile={fallbackProfile}
          onClose={() => setEditOpen(false)}
          onSaved={(updated) => {
            setViewedProfile(updated);
            showToast('Profil berhasil diperbarui!');
            if (routeUsername && normalizeUsername(routeUsername) !== updated.username) {
              navigate(`/u/${encodeURIComponent(updated.username)}`, { replace: true });
            }
          }}
        />
      )}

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
