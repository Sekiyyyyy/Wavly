import {
  ArrowUpRight,
  Check,
  ChevronRight,
  Download,
  FileDown,
  FileUp,
  HardDrive,
  HardDriveDownload,
  Loader2,
  LogOut,
  RefreshCw,
  Trash2,
  Upload,
  Users,
  Waves,
} from 'lucide-react';
import { lazy, Suspense, useEffect, useRef, useState, type ComponentType, type ReactNode } from 'react';
import { ImportPlaylistModal } from '@/components/ImportPlaylistModal';
import { AppearanceSection, EqualizerSection } from '@/components/SettingsAppearance';
import { PlatformMark } from '@/components/icons/PlatformIcons';
import { PageHeader } from '@/components/PageHeader';
import { PrefetchLink } from '@/components/PrefetchLink';
import { Select } from '@/components/Select';
import { useDirectProxy } from '@/lib/directProxy';
import { isDesktopApp } from '@/lib/platform';
import { useParty } from '@/party/useParty';
import { AUTOMIX_BARS } from '@/playback/automix/choices';
import { useAppUpdate } from '@/state/appUpdate';
import { useConnectedAccounts } from '@/state/connectedAccounts';
import { useLocalLibrary } from '@/state/localLibrary';
import { useSupabaseAuth } from '@/state/supabaseSync';
import { formatBytes, useOfflineLibrary } from '@/state/offlineLibrary';
import { CROSSFADE_CHOICES, usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';
import { AppleMusicToggles, Toggle } from './IntegrationSettings';
import { settingsUi } from './settingsStyles';

const LyricsSettings = lazy(() => import('@/shell/LyricsSettings').then((m) => ({ default: m.LyricsSettings })));

function Glyph({ Icon, color, ink }: { Icon: ComponentType<{ size?: number }>; color: string; ink?: string }) {
  return (
    <span className={settingsUi.integrationIcon} style={{ backgroundColor: color, ...(ink && { color: ink }) }}>
      <Icon size={15} />
    </span>
  );
}

function PlatformBadge({
  provider,
  avatar,
}: {
  provider: string;
  color?: string;
  avatar?: string | null;
}) {
  if (avatar) {
    return (
      <img
        src={avatar}
        alt=""
        className="size-8 flex-none rounded-full border border-divider object-cover"
        referrerPolicy="no-referrer"
      />
    );
  }
  return (
    <span className="grid size-8 flex-none place-items-center">
      <PlatformMark provider={provider} size={24} />
    </span>
  );
}

function LinkRow({ to, icon, title, value }: { to: string; icon?: ReactNode; title: string; value?: string | null }) {
  return (
    <PrefetchLink to={to} className={`${icon ? settingsUi.integration : settingsUi.integrationPlain} ${settingsUi.linkRow}`}>
      {icon}
      <span className={settingsUi.integrationName}>{title}</span>
      <span className={settingsUi.value}>
        {value}
        <ChevronRight size={16} />
      </span>
    </PrefetchLink>
  );
}

/** Wavly Settings — Multi-platform Accounts, Playlist Importer, Backup, Auto-Updates & Playback. */
export default function SettingsPage() {
  const directProxy = useDirectProxy();
  const party = useParty();
  const likedCount = useLocalLibrary((s) => s.liked.length);
  const historyCount = useLocalLibrary((s) => s.history.length);
  const playlistCount = useLocalLibrary((s) => s.playlists.length);
  const clearAll = useLocalLibrary((s) => s.clearAll);
  const exportBackupJson = useLocalLibrary((s) => s.exportBackupJson);
  const importBackupJson = useLocalLibrary((s) => s.importBackupJson);
  const offlineItems = useOfflineLibrary((s) => s.items);
  const offlineBytes = offlineItems.reduce((sum, i) => sum + i.sizeBytes, 0);
  const desktopApp = isDesktopApp();
  const backupInputRef = useRef<HTMLInputElement | null>(null);
  const [backupNotice, setBackupNotice] = useState<string | null>(null);

  // App Update state
  const currentVersion = useAppUpdate((s) => s.currentVersion);
  const latestVersion = useAppUpdate((s) => s.latestVersion);
  const updateAvailable = useAppUpdate((s) => s.updateAvailable);
  const checkingUpdate = useAppUpdate((s) => s.checking);
  const checkForUpdates = useAppUpdate((s) => s.checkForUpdates);
  const openDownloadPortal = useAppUpdate((s) => s.openDownloadPortal);

  // Wavly Cloud Account (Supabase Google OAuth)
  const cloudSession = useSupabaseAuth((s) => s.session);
  const cloudBusy = useSupabaseAuth((s) => s.busy);
  const cloudSyncStatus = useSupabaseAuth((s) => s.syncStatus);
  const cloudError = useSupabaseAuth((s) => s.error);
  const signInWavlyGoogle = useSupabaseAuth((s) => s.signInWithGoogle);
  const signOutWavlyGoogle = useSupabaseAuth((s) => s.signOut);

  // Connected Accounts state
  const desktopAccounts = useConnectedAccounts((s) => s.desktop);
  const deezer = useConnectedAccounts((s) => s.deezer);
  const listenBrainz = useConnectedAccounts((s) => s.listenBrainz);
  const lastFm = useConnectedAccounts((s) => s.lastFm);
  const busyProvider = useConnectedAccounts((s) => s.busyProvider);
  const {
    refreshDesktopAccounts,
    signInYoutubeMusic,
    signOutYoutubeMusic,
    signInSpotify,
    signOutSpotify,
    connectDeezer,
    disconnectDeezer,
    connectListenBrainz,
    setListenBrainzScrobble,
    disconnectListenBrainz,
    connectLastFm,
    disconnectLastFm,
  } = useConnectedAccounts.getState();

  useEffect(() => {
    void refreshDesktopAccounts();
  }, [refreshDesktopAccounts]);

  const [accountMessage, setAccountMessage] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);
  const [editingProvider, setEditingProvider] = useState<'deezer' | 'listenbrainz' | 'lastfm' | null>(null);
  const [deezerInput, setDeezerInput] = useState('');
  const [lbUser, setLbUser] = useState('');
  const [lbToken, setLbToken] = useState('');
  const [lastFmUser, setLastFmUser] = useState('');
  const [importModalTab, setImportModalTab] = useState<'link' | 'file' | 'accounts' | null>(null);

  const autoplay = usePlayer((s) => s.autoplay);
  const crossfadeSec = usePlayer((s) => s.crossfadeSec);
  const automix = usePlayer((s) => s.automix);
  const automixBars = usePlayer((s) => s.automixBars);
  const showNerdStats = usePlayer((s) => s.showNerdStats);
  const { setAutoplay, setCrossfade, setAutomix, setAutomixBars, setShowNerdStats } = usePlayer.getState();
  const [lyrics, setLyrics] = useState(false);

  const handleYtmSignIn = async () => {
    setAccountMessage(null);
    const res = await signInYoutubeMusic();
    if (res.ok) {
      setAccountMessage({ kind: 'ok', text: 'Berhasil masuk ke YouTube Music! Feed & playlist siap dipakai.' });
    } else if (res.error) {
      setAccountMessage({ kind: 'err', text: res.error });
    }
  };

  const handleSpotifySignIn = async () => {
    setAccountMessage(null);
    const res = await signInSpotify();
    if (res.ok) {
      setAccountMessage({ kind: 'ok', text: 'Berhasil masuk ke Spotify! Playlist publik & private siap diimpor.' });
    } else if (res.error) {
      setAccountMessage({ kind: 'err', text: res.error });
    }
  };

  const handleSaveDeezer = async (e: React.FormEvent) => {
    e.preventDefault();
    setAccountMessage(null);
    const res = await connectDeezer(deezerInput);
    if (res.ok) {
      setEditingProvider(null);
      setDeezerInput('');
      setAccountMessage({ kind: 'ok', text: 'Akun Deezer terhubung! Kamu bisa langsung impor playlist Deezer.' });
    } else if (res.error) {
      setAccountMessage({ kind: 'err', text: res.error });
    }
  };

  const handleSaveListenBrainz = async (e: React.FormEvent) => {
    e.preventDefault();
    setAccountMessage(null);
    const res = await connectListenBrainz(lbUser, lbToken);
    if (res.ok) {
      setEditingProvider(null);
      setLbUser('');
      setLbToken('');
      setAccountMessage({ kind: 'ok', text: 'ListenBrainz terhubung! Scrobbling otomatis aktif bila token diisi.' });
    } else if (res.error) {
      setAccountMessage({ kind: 'err', text: res.error });
    }
  };

  const handleSaveLastFm = async (e: React.FormEvent) => {
    e.preventDefault();
    setAccountMessage(null);
    const res = await connectLastFm(lastFmUser);
    if (res.ok) {
      setEditingProvider(null);
      setLastFmUser('');
      setAccountMessage({ kind: 'ok', text: 'Akun Last.fm terhubung! Loved Tracks siap diimpor.' });
    } else if (res.error) {
      setAccountMessage({ kind: 'err', text: res.error });
    }
  };

  const handleExportBackup = () => {
    const json = exportBackupJson();
    const blob = new Blob([json], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `wavly-library-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    URL.revokeObjectURL(url);
    setBackupNotice('Library backup exported.');
  };

  const handleImportBackupFile = async (file: File | null | undefined) => {
    if (!file) return;
    const text = await file.text();
    const res = importBackupJson(text);
    if (res.ok) {
      setBackupNotice(`Restored ${res.addedPlaylists} playlists and ${res.addedLiked} liked songs.`);
    } else {
      setBackupNotice(res.error || 'Could not read backup file.');
    }
    if (backupInputRef.current) backupInputRef.current.value = '';
  };

  return (
    <div className={settingsUi.centered}>
      <PageHeader title="Settings" />
      <div className={settingsUi.body}>
        {/* ---- Wavly Cloud Account (Google OAuth + Supabase Sync) ---- */}
        <h2 className={settingsUi.sectionHeader}>Wavly Account</h2>
        <section className={settingsUi.group}>
          <div className="flex min-h-[64px] items-center gap-3 px-4 py-3">
            {cloudSession?.avatarUrl ? (
              <img
                src={cloudSession.avatarUrl}
                alt=""
                className="size-9 flex-none rounded-full border border-divider object-cover"
                referrerPolicy="no-referrer"
              />
            ) : cloudSession?.name ? (
              <span className="grid size-9 flex-none place-items-center rounded-full border border-divider bg-quinary type-body-reduced font-semibold text-primary">
                {cloudSession.name.slice(0, 1).toUpperCase()}
              </span>
            ) : (
              <span className="grid size-9 flex-none place-items-center rounded-full border border-divider bg-white">
                <svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true">
                  <path fill="#4285F4" d="M23.745 12.27c0-.7-.06-1.4-.19-2.07H12v4.51h6.6c-.29 1.52-1.14 2.82-2.4 3.68v3.05h3.88c2.27-2.09 3.665-5.17 3.665-9.17z" />
                  <path fill="#34A853" d="M12 24c3.24 0 5.95-1.08 7.93-2.91l-3.88-3.05c-1.08.72-2.45 1.16-4.05 1.16-3.12 0-5.77-2.11-6.72-4.96H1.29v3.14C3.26 21.3 7.31 24 12 24z" />
                  <path fill="#FBBC05" d="M5.28 14.24c-.24-.72-.38-1.49-.38-2.24s.14-1.52.38-2.24V6.62H1.29C.47 8.24 0 10.06 0 12s.47 3.76 1.29 5.38l3.99-3.14z" />
                  <path fill="#EA4335" d="M12 4.75c1.77 0 3.35.61 4.6 1.8l3.42-3.42C17.95 1.19 15.24 0 12 0 7.31 0 3.26 2.7 1.29 6.62l3.99 3.14c.95-2.85 3.6-4.96 6.72-4.96z" />
                </svg>
              </span>
            )}
            <div className="min-w-0 flex-1">
              <p className="truncate type-body-reduced font-semibold text-primary">
                {cloudSession ? cloudSession.name : 'Sign in with Google'}
              </p>
              <p className="flex items-center gap-1.5 truncate type-caption-1 text-secondary">
                {cloudSession ? (
                  <>
                    <span className="inline-block size-1.5 flex-none rounded-full bg-green" />
                    <span className="truncate">
                      {cloudSession.email}
                      {cloudSyncStatus ? ` · ${cloudSyncStatus}` : ''}
                    </span>
                  </>
                ) : (
                  'Auto-sync playlists, liked songs & playtime across devices'
                )}
              </p>
            </div>
            <div className="flex flex-none items-center gap-1.5">
              {cloudSession ? (
                <>
                  <PrefetchLink
                    to="/profile"
                    className="inline-flex h-8 cursor-pointer items-center rounded-pill border border-divider bg-quinary px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                  >
                    Profile
                  </PrefetchLink>
                  <button
                    type="button"
                    onClick={signOutWavlyGoogle}
                    title="Sign out"
                    aria-label="Sign out of Wavly Account"
                    className="grid size-8 cursor-pointer place-items-center rounded-full text-tertiary transition-colors hover:bg-quinary hover:text-primary"
                  >
                    <LogOut size={14} />
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  disabled={cloudBusy}
                  onClick={() => void signInWavlyGoogle()}
                  className="flex h-8 cursor-pointer items-center gap-1.5 rounded-pill bg-pill-bg px-3.5 type-caption-1 font-semibold text-pill transition-opacity hover:opacity-90 disabled:opacity-50"
                >
                  {cloudBusy && <Loader2 size={12} className="animate-spin" />}
                  Continue with Google
                </button>
              )}
            </div>
          </div>
          {cloudError && (
            <p className="border-t border-divider px-4 py-2 type-caption-1 text-key">{cloudError}</p>
          )}
        </section>

        {/* ---- Appearance & Theme (exclusive to Settings — keeps Home & TopBar clean) ---- */}
        <AppearanceSection />

        {/* ---- Connected Accounts ---- */}
        <h2 className={settingsUi.sectionHeader}>Accounts</h2>
        <section className={settingsUi.group}>
          {/* YouTube Music */}
          <div className="flex min-h-[58px] items-center gap-3 px-4 py-2.5">
            <PlatformBadge provider="youtube-music" color="#FF3B30" avatar={desktopAccounts.youtubeMusic.avatar} />
            <div className="min-w-0 flex-1">
              <p className="truncate type-body-reduced font-medium text-primary">YouTube Music</p>
              <p className="flex items-center gap-1.5 truncate type-caption-1 text-secondary">
                {desktopAccounts.youtubeMusic.connected ? (
                  <>
                    <span className="inline-block size-1.5 flex-none rounded-full bg-green" />
                    <span className="truncate">{desktopAccounts.youtubeMusic.name}</span>
                  </>
                ) : desktopApp ? (
                  'Sync your library & personalized feed'
                ) : (
                  'Import public playlists via URL'
                )}
              </p>
            </div>
            <div className="flex flex-none items-center gap-1.5">
              {desktopAccounts.youtubeMusic.connected ? (
                <>
                  <button
                    type="button"
                    onClick={() => setImportModalTab('accounts')}
                    className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                  >
                    Playlists
                  </button>
                  <button
                    type="button"
                    onClick={() => void signOutYoutubeMusic()}
                    title="Sign out"
                    aria-label="Sign out of YouTube Music"
                    className="grid size-8 cursor-pointer place-items-center rounded-full text-tertiary transition-colors hover:bg-quinary hover:text-primary"
                  >
                    <LogOut size={14} />
                  </button>
                </>
              ) : desktopApp ? (
                <button
                  type="button"
                  disabled={busyProvider === 'youtube-music'}
                  onClick={() => void handleYtmSignIn()}
                  className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3.5 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary disabled:opacity-45"
                >
                  {busyProvider === 'youtube-music' ? <Loader2 size={13} className="animate-spin" /> : 'Sign in'}
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => setImportModalTab('link')}
                  className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                >
                  Import
                </button>
              )}
            </div>
          </div>

          {/* Spotify */}
          <div className="flex min-h-[58px] items-center gap-3 border-t border-divider px-4 py-2.5">
            <PlatformBadge provider="spotify" color="#1DB954" avatar={desktopAccounts.spotify.avatar} />
            <div className="min-w-0 flex-1">
              <p className="truncate type-body-reduced font-medium text-primary">Spotify</p>
              <p className="flex items-center gap-1.5 truncate type-caption-1 text-secondary">
                {desktopAccounts.spotify.connected ? (
                  <>
                    <span className="inline-block size-1.5 flex-none rounded-full bg-green" />
                    <span className="truncate">{desktopAccounts.spotify.name}</span>
                  </>
                ) : desktopApp ? (
                  'Public, private playlists & Liked Songs'
                ) : (
                  'Import public links or Exportify CSV'
                )}
              </p>
            </div>
            <div className="flex flex-none items-center gap-1.5">
              {desktopAccounts.spotify.connected ? (
                <>
                  <button
                    type="button"
                    onClick={() => setImportModalTab('accounts')}
                    className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                  >
                    Playlists
                  </button>
                  <button
                    type="button"
                    onClick={() => void signOutSpotify()}
                    title="Sign out"
                    aria-label="Sign out of Spotify"
                    className="grid size-8 cursor-pointer place-items-center rounded-full text-tertiary transition-colors hover:bg-quinary hover:text-primary"
                  >
                    <LogOut size={14} />
                  </button>
                </>
              ) : desktopApp ? (
                <button
                  type="button"
                  disabled={busyProvider === 'spotify'}
                  onClick={() => void handleSpotifySignIn()}
                  className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3.5 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary disabled:opacity-45"
                >
                  {busyProvider === 'spotify' ? <Loader2 size={13} className="animate-spin" /> : 'Sign in'}
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => setImportModalTab('link')}
                  className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                >
                  Import
                </button>
              )}
            </div>
          </div>

          {/* Deezer */}
          <div className="flex min-h-[58px] items-center gap-3 border-t border-divider px-4 py-2.5">
            <PlatformBadge provider="deezer" color="#A238FF" avatar={deezer?.avatar} />
            <div className="min-w-0 flex-1">
              <p className="truncate type-body-reduced font-medium text-primary">Deezer</p>
              <p className="flex items-center gap-1.5 truncate type-caption-1 text-secondary">
                {deezer ? (
                  <>
                    <span className="inline-block size-1.5 flex-none rounded-full bg-green" />
                    <span className="truncate">{deezer.name}</span>
                  </>
                ) : (
                  'Connect profile to browse & import playlists'
                )}
              </p>
            </div>
            <div className="flex flex-none items-center gap-1.5">
              {deezer ? (
                <>
                  <button
                    type="button"
                    onClick={() => setImportModalTab('accounts')}
                    className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                  >
                    Playlists
                  </button>
                  <button
                    type="button"
                    onClick={disconnectDeezer}
                    title="Disconnect"
                    aria-label="Disconnect Deezer"
                    className="grid size-8 cursor-pointer place-items-center rounded-full text-tertiary transition-colors hover:bg-quinary hover:text-primary"
                  >
                    <LogOut size={14} />
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  onClick={() => setEditingProvider(editingProvider === 'deezer' ? null : 'deezer')}
                  className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3.5 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                >
                  {editingProvider === 'deezer' ? 'Cancel' : 'Connect'}
                </button>
              )}
            </div>
          </div>
          {editingProvider === 'deezer' && (
            <form
              onSubmit={handleSaveDeezer}
              className="flex flex-wrap items-center gap-2 border-t border-divider bg-quinary px-4 py-3"
            >
              <input
                type="text"
                value={deezerInput}
                onChange={(e) => setDeezerInput(e.target.value)}
                placeholder="Deezer User ID or profile URL (deezer.com/profile/123456)"
                className="h-9 min-w-[200px] flex-1 rounded-[9px] border border-divider bg-page px-3 type-callout text-primary placeholder:text-tertiary outline-none focus:border-key/50"
              />
              <button
                type="submit"
                disabled={busyProvider === 'deezer' || !deezerInput.trim()}
                className="h-9 cursor-pointer rounded-[9px] bg-pill-bg px-4 type-caption-1 font-semibold text-pill transition-opacity hover:opacity-90 disabled:opacity-40"
              >
                {busyProvider === 'deezer' ? 'Connecting…' : 'Connect'}
              </button>
            </form>
          )}

          {/* ListenBrainz */}
          <div className="flex min-h-[58px] items-center gap-3 border-t border-divider px-4 py-2.5">
            <PlatformBadge provider="listenbrainz" color="#EB743B" />
            <div className="min-w-0 flex-1">
              <p className="truncate type-body-reduced font-medium text-primary">ListenBrainz</p>
              <p className="flex items-center gap-1.5 truncate type-caption-1 text-secondary">
                {listenBrainz ? (
                  <>
                    <span className="inline-block size-1.5 flex-none rounded-full bg-green" />
                    <span className="truncate">
                      @{listenBrainz.username}
                      {listenBrainz.listenCount != null ? ` · ${listenBrainz.listenCount.toLocaleString()} plays` : ''}
                    </span>
                  </>
                ) : (
                  'Cross-device listening history & scrobbling'
                )}
              </p>
            </div>
            <div className="flex flex-none items-center gap-1.5">
              {listenBrainz ? (
                <button
                  type="button"
                  onClick={disconnectListenBrainz}
                  title="Disconnect"
                  aria-label="Disconnect ListenBrainz"
                  className="grid size-8 cursor-pointer place-items-center rounded-full text-tertiary transition-colors hover:bg-quinary hover:text-primary"
                >
                  <LogOut size={14} />
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => setEditingProvider(editingProvider === 'listenbrainz' ? null : 'listenbrainz')}
                  className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3.5 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                >
                  {editingProvider === 'listenbrainz' ? 'Cancel' : 'Connect'}
                </button>
              )}
            </div>
          </div>
          {listenBrainz?.token && (
            <Toggle
              label="Auto-scrobble to ListenBrainz"
              detail="Automatically record played tracks to your ListenBrainz history."
              checked={listenBrainz.scrobbleEnabled}
              onChange={setListenBrainzScrobble}
            />
          )}
          {editingProvider === 'listenbrainz' && (
            <form
              onSubmit={handleSaveListenBrainz}
              className="flex flex-wrap items-center gap-2 border-t border-divider bg-quinary px-4 py-3"
            >
              <input
                type="text"
                value={lbUser}
                onChange={(e) => setLbUser(e.target.value)}
                placeholder="Username"
                className="h-9 min-w-[140px] flex-1 rounded-[9px] border border-divider bg-page px-3 type-callout text-primary placeholder:text-tertiary outline-none focus:border-key/50"
              />
              <input
                type="password"
                value={lbToken}
                onChange={(e) => setLbToken(e.target.value)}
                placeholder="User Token (optional, enables scrobbling)"
                className="h-9 min-w-[180px] flex-1 rounded-[9px] border border-divider bg-page px-3 type-callout text-primary placeholder:text-tertiary outline-none focus:border-key/50"
              />
              <button
                type="submit"
                disabled={busyProvider === 'listenbrainz' || !lbUser.trim()}
                className="h-9 cursor-pointer rounded-[9px] bg-pill-bg px-4 type-caption-1 font-semibold text-pill transition-opacity hover:opacity-90 disabled:opacity-40"
              >
                {busyProvider === 'listenbrainz' ? 'Connecting…' : 'Connect'}
              </button>
            </form>
          )}

          {/* Last.fm */}
          <div className="flex min-h-[58px] items-center gap-3 border-t border-divider px-4 py-2.5">
            <PlatformBadge provider="lastfm" color="#E53935" />
            <div className="min-w-0 flex-1">
              <p className="truncate type-body-reduced font-medium text-primary">Last.fm</p>
              <p className="flex items-center gap-1.5 truncate type-caption-1 text-secondary">
                {lastFm ? (
                  <>
                    <span className="inline-block size-1.5 flex-none rounded-full bg-green" />
                    <span className="truncate">@{lastFm.username}</span>
                  </>
                ) : (
                  'Import your public Loved Tracks'
                )}
              </p>
            </div>
            <div className="flex flex-none items-center gap-1.5">
              {lastFm ? (
                <>
                  <button
                    type="button"
                    onClick={() => setImportModalTab('accounts')}
                    className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                  >
                    Loved
                  </button>
                  <button
                    type="button"
                    onClick={disconnectLastFm}
                    title="Disconnect"
                    aria-label="Disconnect Last.fm"
                    className="grid size-8 cursor-pointer place-items-center rounded-full text-tertiary transition-colors hover:bg-quinary hover:text-primary"
                  >
                    <LogOut size={14} />
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  onClick={() => setEditingProvider(editingProvider === 'lastfm' ? null : 'lastfm')}
                  className="h-8 cursor-pointer rounded-pill border border-divider bg-quinary px-3.5 type-caption-1 font-medium text-primary transition-colors hover:bg-quaternary"
                >
                  {editingProvider === 'lastfm' ? 'Cancel' : 'Connect'}
                </button>
              )}
            </div>
          </div>
          {editingProvider === 'lastfm' && (
            <form
              onSubmit={handleSaveLastFm}
              className="flex flex-wrap items-center gap-2 border-t border-divider bg-quinary px-4 py-3"
            >
              <input
                type="text"
                value={lastFmUser}
                onChange={(e) => setLastFmUser(e.target.value)}
                placeholder="Last.fm username"
                className="h-9 min-w-[200px] flex-1 rounded-[9px] border border-divider bg-page px-3 type-callout text-primary placeholder:text-tertiary outline-none focus:border-key/50"
              />
              <button
                type="submit"
                disabled={busyProvider === 'lastfm' || !lastFmUser.trim()}
                className="h-9 cursor-pointer rounded-[9px] bg-pill-bg px-4 type-caption-1 font-semibold text-pill transition-opacity hover:opacity-90 disabled:opacity-40"
              >
                {busyProvider === 'lastfm' ? 'Connecting…' : 'Connect'}
              </button>
            </form>
          )}
        </section>

        {accountMessage && (
          <p
            className={`mt-2.5 flex items-center gap-1.5 px-1 type-callout ${
              accountMessage.kind === 'ok' ? 'text-green' : 'text-red'
            }`}
          >
            {accountMessage.kind === 'ok' && <Check size={14} />}
            <span>{accountMessage.text}</span>
          </p>
        )}
        <p className={settingsUi.footer}>
          {desktopApp
            ? 'Credentials stay encrypted locally on this device. Connected Spotify & YouTube Music playlists appear directly in Your Playlists.'
            : 'Public link imports and Deezer, ListenBrainz, and Last.fm connections work directly in the browser. Native 1-click Spotify & YouTube Music sign-in is available in the Windows (.exe) and Android (.apk) apps.'}
        </p>

        {/* ---- Wavly Engine ---- */}
        <h2 className={settingsUi.sectionHeader}>Wavly Engine</h2>
        <section className={settingsUi.group}>
          <div className={settingsUi.integration}>
            <Glyph Icon={Waves} color="#fa2d55" />
            <span className={settingsUi.integrationName}>Direct Stream Mode</span>
            <span className={settingsUi.value}>
              {directProxy.checking ? 'Checking…' : directProxy.available ? 'Active (No extension needed)' : 'Offline'}
            </span>
          </div>
          <LinkRow
            to="/listen-together"
            icon={<Glyph Icon={Users} color="#7c3aed" />}
            title="Listen Together"
            value={party.code ? `In party ${party.code}` : 'Listen in sync with friends'}
          />
          <AppleMusicToggles />
        </section>

        {/* ---- Local Library & Backup ---- */}
        <h2 className={settingsUi.sectionHeader}>Library &amp; Backup</h2>
        <section className={settingsUi.group}>
          <div className={settingsUi.integration}>
            <Glyph Icon={HardDrive} color="#242430" />
            <span className={settingsUi.integrationName}>Saved Locally</span>
            <span className={settingsUi.value}>
              {likedCount} liked · {playlistCount} playlists · {historyCount} played
            </span>
          </div>
          <button
            type="button"
            className={`${settingsUi.integration} ${settingsUi.linkRow}`}
            onClick={() => setImportModalTab('link')}
          >
            <Glyph Icon={Upload} color="#242430" />
            <span className={settingsUi.integrationName}>Import Playlist</span>
            <span className={settingsUi.value}>
              Link, Accounts, CSV/M3U
              <ChevronRight size={16} />
            </span>
          </button>
          <button
            type="button"
            className={`${settingsUi.integration} ${settingsUi.linkRow}`}
            onClick={handleExportBackup}
          >
            <Glyph Icon={FileDown} color="#242430" />
            <span className={settingsUi.integrationName}>Export Library Backup</span>
            <span className={settingsUi.value}>.json</span>
          </button>
          <input
            ref={backupInputRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={(e) => void handleImportBackupFile(e.target.files?.[0])}
          />
          <button
            type="button"
            className={`${settingsUi.integration} ${settingsUi.linkRow}`}
            onClick={() => backupInputRef.current?.click()}
          >
            <Glyph Icon={FileUp} color="#242430" />
            <span className={settingsUi.integrationName}>Restore Library Backup</span>
            <span className={settingsUi.value}>Merge .json</span>
          </button>
          <LinkRow
            to="/library/downloads"
            icon={<Glyph Icon={HardDriveDownload} color="#22c55e" />}
            title="Offline Downloads"
            value={
              offlineItems.length > 0
                ? `${offlineItems.length} tracks · ${formatBytes(offlineBytes)}`
                : 'No offline tracks'
            }
          />
          <button
            type="button"
            className={`${settingsUi.integration} ${settingsUi.linkRow}`}
            onClick={() => {
              void useUi
                .getState()
                .confirm({
                  title: 'Hapus semua data library lokal?',
                  message: 'Semua Liked Songs, Playlist lokal, dan riwayat Recently Played akan dihapus permanen.',
                  confirmLabel: 'Reset Library',
                  danger: true,
                })
                .then((ok) => {
                  if (ok) clearAll();
                });
            }}
          >
            <Glyph Icon={Trash2} color="#ff3b30" />
            <span className={settingsUi.integrationName}>Clear Local Library Data</span>
            <span className={settingsUi.value}>Reset</span>
          </button>
        </section>
        {backupNotice && <p className="mt-2 px-1 type-caption-1 text-secondary">{backupNotice}</p>}
        <p className={settingsUi.footer}>
          Stored privately on your device. Export a JSON backup anytime to move your library across devices.
        </p>

        {/* ---- Playback ---- */}
        <h2 className={settingsUi.sectionHeader}>Playback</h2>
        <section className={settingsUi.group}>
          <Toggle
            label="AutoPlay"
            detail="When the queue ends, keep playing similar music."
            checked={autoplay}
            onChange={setAutoplay}
          />
          <label className={settingsUi.controlRow}>
            <span>Crossfade</span>
            <Select<number | 'automix'>
              label="Crossfade"
              value={automix ? 'automix' : crossfadeSec}
              options={[
                ...CROSSFADE_CHOICES.map((seconds) => ({ value: seconds, label: seconds === 0 ? 'Off' : `${seconds} seconds` })),
                { value: 'automix', label: 'Automix' },
              ]}
              onChange={(value) => (value === 'automix' ? setAutomix(true) : setCrossfade(value))}
            />
          </label>
          {automix && (
            <label className={settingsUi.controlRow}>
              <span>Blend Length</span>
              <Select
                label="Blend Length"
                value={automixBars}
                options={AUTOMIX_BARS.map((bars) => ({ value: bars, label: `Up to ${bars} bars` }))}
                onChange={setAutomixBars}
              />
            </label>
          )}
          <Toggle
            label="Show Stats for Nerds"
            detail="Codec, bitrate and sample rate under the artist in the full-screen player, and what Automix is doing."
            checked={showNerdStats}
            onChange={setShowNerdStats}
          />
        </section>
        {automix && (
          <p className={settingsUi.footer}>
            Automix finds each song’s tempo, key and phrases, then blends on the beat: the next song is time-stretched to match, and
            the bass swaps over halfway. Based on AutoMix by David Finnegan (AGPL-3.0).
          </p>
        )}

        {/* ---- 10-Band Audio Equalizer ---- */}
        <EqualizerSection />

        {/* ---- Lyrics ---- */}
        <h2 className={settingsUi.sectionHeader}>Lyrics</h2>
        <section className={settingsUi.group}>
          <button className={`${settingsUi.integrationPlain} ${settingsUi.linkRow}`} onClick={() => setLyrics(true)}>
            <span className={settingsUi.integrationName}>Lyric Sources</span>
            <span className={settingsUi.value}>
              Order, sources, syllable timing
              <ChevronRight size={16} />
            </span>
          </button>
        </section>

        {/* ---- Software Update & Apps ---- */}
        <h2 className={settingsUi.sectionHeader}>Software Update</h2>
        <section className={settingsUi.group}>
          <div className={settingsUi.integration}>
            <Glyph Icon={RefreshCw} color={updateAvailable ? '#fa2d55' : '#242430'} />
            <span className={settingsUi.integrationName}>
              {updateAvailable && latestVersion ? `Update tersedia (v${latestVersion})` : `Wavly v${currentVersion}`}
            </span>
            <span className={settingsUi.value}>
              {updateAvailable ? (
                <button
                  type="button"
                  className={settingsUi.inlineButton}
                  onClick={openDownloadPortal}
                >
                  <span className="inline-flex items-center gap-1">
                    Unduh Update <ArrowUpRight size={12} />
                  </span>
                </button>
              ) : (
                <>
                  <span className="max-sm:hidden">{checkingUpdate ? 'Checking…' : 'Up to date'}</span>
                  <button
                    type="button"
                    disabled={checkingUpdate}
                    className={settingsUi.inlineButton}
                    onClick={() => void checkForUpdates(true)}
                  >
                    {checkingUpdate ? 'Checking…' : 'Check Now'}
                  </button>
                </>
              )}
            </span>
          </div>
          {!desktopApp && (
            <LinkRow
              to="/download"
              icon={<Glyph Icon={Download} color="#fa2d55" />}
              title="Download Portal"
              value="Windows .exe · Android .apk"
            />
          )}
        </section>
        <p className={settingsUi.footer}>
          Wavly — Music, effortlessly fluid. Open-source under GPLv3.
        </p>
      </div>
      {lyrics && (
        <Suspense fallback={null}>
          <LyricsSettings onClose={() => setLyrics(false)} />
        </Suspense>
      )}
      {importModalTab && <ImportPlaylistModal initialTab={importModalTab} onClose={() => setImportModalTab(null)} />}
    </div>
  );
}
