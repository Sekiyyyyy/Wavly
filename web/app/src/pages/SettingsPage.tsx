import {
  ArrowUpRight,
  CheckCircle2,
  ChevronRight,
  Cloud,
  Disc3,
  Download,
  HardDrive,
  HardDriveDownload,
  Headphones,
  Loader2,
  LogIn,
  LogOut,
  Music2,
  Radio,
  RefreshCw,
  Trash2,
  Upload,
  Users,
  Waves,
} from 'lucide-react';
import { lazy, Suspense, useEffect, useState, type ComponentType, type ReactNode } from 'react';
import { ImportPlaylistModal } from '@/components/ImportPlaylistModal';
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
import { formatBytes, useOfflineLibrary } from '@/state/offlineLibrary';
import { CROSSFADE_CHOICES, usePlayer } from '@/state/player';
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

/** Wavly Settings — Multi-platform Accounts, Universal Playlist Importer, Auto-Updates & Playback. */
export default function SettingsPage() {
  const directProxy = useDirectProxy();
  const party = useParty();
  const likedCount = useLocalLibrary((s) => s.liked.length);
  const historyCount = useLocalLibrary((s) => s.history.length);
  const playlistCount = useLocalLibrary((s) => s.playlists.length);
  const clearAll = useLocalLibrary((s) => s.clearAll);
  const offlineItems = useOfflineLibrary((s) => s.items);
  const offlineBytes = offlineItems.reduce((sum, i) => sum + i.sizeBytes, 0);
  const desktopApp = isDesktopApp();

  // App Update state
  const currentVersion = useAppUpdate((s) => s.currentVersion);
  const latestVersion = useAppUpdate((s) => s.latestVersion);
  const updateAvailable = useAppUpdate((s) => s.updateAvailable);
  const checkingUpdate = useAppUpdate((s) => s.checking);
  const checkForUpdates = useAppUpdate((s) => s.checkForUpdates);
  const openDownloadPortal = useAppUpdate((s) => s.openDownloadPortal);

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

  return (
    <div className={settingsUi.centered}>
      <PageHeader title="Settings" />
      <div className={settingsUi.body}>
        {/* ---- Connected Accounts & Music Platforms ---- */}
        <h2 className={settingsUi.sectionHeader}>Accounts &amp; Music Platforms</h2>
        <section className={settingsUi.group}>
          {/* YouTube Music */}
          <div className={settingsUi.integration}>
            <Glyph Icon={Music2} color="#FF0033" />
            <span className={settingsUi.integrationName}>YouTube Music</span>
            <span className={settingsUi.value}>
              {desktopAccounts.youtubeMusic.connected ? (
                <>
                  <span className="max-w-[160px] truncate text-primary">{desktopAccounts.youtubeMusic.name}</span>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => setImportModalTab('accounts')}
                  >
                    Playlists
                  </button>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => void signOutYoutubeMusic()}
                    title="Sign Out"
                  >
                    <LogOut size={13} />
                  </button>
                </>
              ) : desktopApp ? (
                <button
                  type="button"
                  disabled={busyProvider === 'youtube-music'}
                  className={settingsUi.inlineButton}
                  onClick={() => void handleYtmSignIn()}
                >
                  {busyProvider === 'youtube-music' ? (
                    <Loader2 size={13} className="inline animate-spin" />
                  ) : (
                    <span className="inline-flex items-center gap-1">
                      <LogIn size={12} /> Sign In
                    </span>
                  )}
                </button>
              ) : (
                <>
                  <span className="max-sm:hidden">Link Import / App</span>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => setImportModalTab('link')}
                  >
                    Import
                  </button>
                </>
              )}
            </span>
          </div>

          {/* Spotify */}
          <div className={settingsUi.integration}>
            <Glyph Icon={Disc3} color="#1DB954" />
            <span className={settingsUi.integrationName}>Spotify</span>
            <span className={settingsUi.value}>
              {desktopAccounts.spotify.connected ? (
                <>
                  <span className="max-w-[160px] truncate text-primary">{desktopAccounts.spotify.name}</span>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => setImportModalTab('accounts')}
                  >
                    Playlists
                  </button>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => void signOutSpotify()}
                    title="Sign Out"
                  >
                    <LogOut size={13} />
                  </button>
                </>
              ) : desktopApp ? (
                <button
                  type="button"
                  disabled={busyProvider === 'spotify'}
                  className={settingsUi.inlineButton}
                  onClick={() => void handleSpotifySignIn()}
                >
                  {busyProvider === 'spotify' ? (
                    <Loader2 size={13} className="inline animate-spin" />
                  ) : (
                    <span className="inline-flex items-center gap-1">
                      <LogIn size={12} /> Sign In
                    </span>
                  )}
                </button>
              ) : (
                <>
                  <span className="max-sm:hidden">Public Link / CSV</span>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => setImportModalTab('link')}
                  >
                    Import
                  </button>
                </>
              )}
            </span>
          </div>

          {/* Deezer */}
          <div className={settingsUi.integration}>
            <Glyph Icon={Headphones} color="#A238FF" />
            <span className={settingsUi.integrationName}>Deezer</span>
            <span className={settingsUi.value}>
              {deezer ? (
                <>
                  <span className="max-w-[150px] truncate text-primary">{deezer.name}</span>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => setImportModalTab('accounts')}
                  >
                    Playlists
                  </button>
                  <button type="button" className={settingsUi.inlineButton} onClick={disconnectDeezer}>
                    Disconnect
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className={settingsUi.inlineButton}
                  onClick={() => setEditingProvider(editingProvider === 'deezer' ? null : 'deezer')}
                >
                  Connect
                </button>
              )}
            </span>
          </div>
          {editingProvider === 'deezer' && (
            <form onSubmit={handleSaveDeezer} className="flex flex-wrap items-center gap-2 border-t border-divider px-4 py-3">
              <input
                type="text"
                value={deezerInput}
                onChange={(e) => setDeezerInput(e.target.value)}
                placeholder="Deezer User ID atau URL profil (deezer.com/profile/123456)"
                className="h-8 min-w-[200px] flex-1 rounded-[8px] border border-divider bg-quinary px-3 type-callout text-primary placeholder:text-tertiary"
              />
              <button
                type="submit"
                disabled={busyProvider === 'deezer'}
                className="h-8 cursor-pointer rounded-[8px] wavly-gradient-bg px-3.5 type-caption-1 font-semibold text-white"
              >
                {busyProvider === 'deezer' ? 'Connecting…' : 'Save'}
              </button>
            </form>
          )}

          {/* ListenBrainz */}
          <div className={settingsUi.integration}>
            <Glyph Icon={Radio} color="#EB743B" />
            <span className={settingsUi.integrationName}>ListenBrainz</span>
            <span className={settingsUi.value}>
              {listenBrainz ? (
                <>
                  <span className="max-w-[160px] truncate text-primary">
                    @{listenBrainz.username}
                    {listenBrainz.listenCount != null ? ` · ${listenBrainz.listenCount.toLocaleString()} plays` : ''}
                  </span>
                  <button type="button" className={settingsUi.inlineButton} onClick={disconnectListenBrainz}>
                    Disconnect
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className={settingsUi.inlineButton}
                  onClick={() => setEditingProvider(editingProvider === 'listenbrainz' ? null : 'listenbrainz')}
                >
                  Connect
                </button>
              )}
            </span>
          </div>
          {listenBrainz?.token && (
            <Toggle
              label="ListenBrainz Auto-Scrobble"
              detail="Automatically submit songs you play in Wavly to your ListenBrainz history."
              checked={listenBrainz.scrobbleEnabled}
              onChange={setListenBrainzScrobble}
            />
          )}
          {editingProvider === 'listenbrainz' && (
            <form
              onSubmit={handleSaveListenBrainz}
              className="flex flex-wrap items-center gap-2 border-t border-divider px-4 py-3"
            >
              <input
                type="text"
                value={lbUser}
                onChange={(e) => setLbUser(e.target.value)}
                placeholder="Username ListenBrainz"
                className="h-8 min-w-[140px] flex-1 rounded-[8px] border border-divider bg-quinary px-3 type-callout text-primary placeholder:text-tertiary"
              />
              <input
                type="password"
                value={lbToken}
                onChange={(e) => setLbToken(e.target.value)}
                placeholder="User Token (opsional, untuk scrobble)"
                className="h-8 min-w-[180px] flex-1 rounded-[8px] border border-divider bg-quinary px-3 type-callout text-primary placeholder:text-tertiary"
              />
              <button
                type="submit"
                disabled={busyProvider === 'listenbrainz'}
                className="h-8 cursor-pointer rounded-[8px] wavly-gradient-bg px-3.5 type-caption-1 font-semibold text-white"
              >
                {busyProvider === 'listenbrainz' ? 'Connecting…' : 'Save'}
              </button>
            </form>
          )}

          {/* Last.fm */}
          <div className={settingsUi.integration}>
            <Glyph Icon={Waves} color="#D51007" />
            <span className={settingsUi.integrationName}>Last.fm</span>
            <span className={settingsUi.value}>
              {lastFm ? (
                <>
                  <span className="max-w-[150px] truncate text-primary">@{lastFm.username}</span>
                  <button
                    type="button"
                    className={settingsUi.inlineButton}
                    onClick={() => setImportModalTab('accounts')}
                  >
                    Loved Tracks
                  </button>
                  <button type="button" className={settingsUi.inlineButton} onClick={disconnectLastFm}>
                    Disconnect
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className={settingsUi.inlineButton}
                  onClick={() => setEditingProvider(editingProvider === 'lastfm' ? null : 'lastfm')}
                >
                  Connect
                </button>
              )}
            </span>
          </div>
          {editingProvider === 'lastfm' && (
            <form onSubmit={handleSaveLastFm} className="flex flex-wrap items-center gap-2 border-t border-divider px-4 py-3">
              <input
                type="text"
                value={lastFmUser}
                onChange={(e) => setLastFmUser(e.target.value)}
                placeholder="Username Last.fm (contoh: nama_akun)"
                className="h-8 min-w-[200px] flex-1 rounded-[8px] border border-divider bg-quinary px-3 type-callout text-primary placeholder:text-tertiary"
              />
              <button
                type="submit"
                disabled={busyProvider === 'lastfm'}
                className="h-8 cursor-pointer rounded-[8px] wavly-gradient-bg px-3.5 type-caption-1 font-semibold text-white"
              >
                {busyProvider === 'lastfm' ? 'Connecting…' : 'Save'}
              </button>
            </form>
          )}

          {/* Apple Music & SoundCloud */}
          <div className={settingsUi.integration}>
            <Glyph Icon={Cloud} color="#FA2D48" />
            <span className={settingsUi.integrationName}>Apple Music &amp; SoundCloud</span>
            <span className={settingsUi.value}>
              <button
                type="button"
                className={settingsUi.inlineButton}
                onClick={() => setImportModalTab('link')}
              >
                Import Playlist
              </button>
            </span>
          </div>

          <button
            type="button"
            className={`${settingsUi.integration} ${settingsUi.linkRow}`}
            onClick={() => setImportModalTab('link')}
          >
            <Glyph Icon={Upload} color="#7c3aed" />
            <span className={settingsUi.integrationName}>Import Playlist (Spotify, Apple, Deezer, YTM, SoundCloud, CSV)</span>
            <span className={settingsUi.value}>
              Open
              <ChevronRight size={16} />
            </span>
          </button>
        </section>

        {accountMessage && (
          <p
            className={`mt-2.5 flex items-center gap-1.5 px-1 type-callout ${
              accountMessage.kind === 'ok' ? 'text-green' : 'text-red'
            }`}
          >
            {accountMessage.kind === 'ok' && <CheckCircle2 size={14} />}
            <span>{accountMessage.text}</span>
          </p>
        )}
        <p className={settingsUi.footer}>
          {desktopApp
            ? 'Login YouTube Music & Spotify tersimpan terenkripsi secara lokal di perangkat ini. Impor playlist mendukung link publik, akun terhubung, dan file CSV/M3U.'
            : 'Impor playlist publik (Spotify, Apple Music, Deezer, YT Music, SoundCloud) & koneksi Deezer/ListenBrainz/Last.fm langsung aktif di Web. Login 1-klik akun YouTube Music & Spotify tersedia di aplikasi Windows (.exe) & Android (.apk).'}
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

        {/* ---- Local Library ---- */}
        <h2 className={settingsUi.sectionHeader}>Local Library (On-Device)</h2>
        <section className={settingsUi.group}>
          <div className={settingsUi.integration}>
            <Glyph Icon={HardDrive} color="#242430" />
            <span className={settingsUi.integrationName}>Saved Locally</span>
            <span className={settingsUi.value}>
              {likedCount} liked · {playlistCount} playlists · {historyCount} played
            </span>
          </div>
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
              if (window.confirm('Clear all local Liked Songs, Playlists, and Recently Played history?')) {
                clearAll();
              }
            }}
          >
            <Glyph Icon={Trash2} color="#ff3b30" />
            <span className={settingsUi.integrationName}>Clear Local Library Data</span>
            <span className={settingsUi.value}>Reset</span>
          </button>
        </section>
        <p className={settingsUi.footer}>
          Stored privately on your device (no external database required).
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
          Wavly — Obsidian &amp; Sonic Glass Music Player · Open-source under GPLv3.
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
