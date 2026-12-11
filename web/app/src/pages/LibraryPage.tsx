import {
  AlertCircle,
  Camera,
  Check,
  Copy,
  ExternalLink,
  HardDriveDownload,
  Loader2,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Share2,
  Shuffle,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { Navigate, useNavigate, useParams } from 'react-router';
import { ImportPlaylistModal } from '@/components/ImportPlaylistModal';
import { PlaylistCover } from '@/components/PlaylistCover';
import { PlatformMark } from '@/components/icons/PlatformIcons';
import { PageHeader } from '@/components/PageHeader';
import { PrefetchLink } from '@/components/PrefetchLink';
import { EmptyState } from '@/components/music/States';
import { TrackList } from '@/components/music/TrackList';
import { shuffleList } from '@/components/music/play';
import { importPlaylistFromUrl, matchRawTracksToWavly } from '@/data/import/playlistImporter';
import { useConnectedAccounts, type RemoteUserPlaylist } from '@/state/connectedAccounts';
import { useLocalLibrary, type LocalPlaylist } from '@/state/localLibrary';
import { formatBytes, useOfflineLibrary } from '@/state/offlineLibrary';
import { usePlayer } from '@/state/player';
import { publishSharedPlaylist } from '@/state/social';
import { useUi } from '@/state/ui';
import { seeAllTracks } from './pageStyles';

const CONNECTED_ACCENT: Record<string, string> = {
  spotify: '#1DB954',
  'youtube-music': '#FF3B30',
  deezer: '#A238FF',
  listenbrainz: '#EB743B',
};

function formatPlaylistDuration(playlist: LocalPlaylist): string | null {
  const totalSec = playlist.tracks.reduce((sum, t) => sum + (t.durationSec ?? 0), 0);
  if (totalSec <= 0) return null;
  const totalMin = Math.round(totalSec / 60);
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  if (hours > 0) return `${hours} jam ${mins} mnt`;
  return `${Math.max(1, totalMin)} mnt`;
}

/**
 * Wavly Local Library:
 * - /library/recent        -> Recently Played (auto-recorded locally)
 * - /library/songs         -> Liked Songs
 * - /library/downloads     -> Offline Downloads
 * - /library/playlists     -> All custom local playlists + creator & connected sync
 * - /library/playlist/:id  -> Single local playlist view with custom cover/name/description & delete
 */
export default function LibraryPage() {
  const { section, id } = useParams();
  const navigate = useNavigate();
  const liked = useLocalLibrary((s) => s.liked);
  const history = useLocalLibrary((s) => s.history);
  const playlists = useLocalLibrary((s) => s.playlists);
  const createPlaylist = useLocalLibrary((s) => s.createPlaylist);
  const createPlaylistWithTracks = useLocalLibrary((s) => s.createPlaylistWithTracks);
  const deletePlaylist = useLocalLibrary((s) => s.deletePlaylist);
  const clearHistory = useLocalLibrary((s) => s.clearHistory);
  const offlineItems = useOfflineLibrary((s) => s.items);
  const clearAllDownloads = useOfflineLibrary((s) => s.clearAllDownloads);
  const playTracks = usePlayer.getState().playTracks;
  const openEditPlaylistModal = useUi((s) => s.openEditPlaylistModal);
  const confirm = useUi((s) => s.confirm);

  const desktopAccounts = useConnectedAccounts((s) => s.desktop);
  const deezer = useConnectedAccounts((s) => s.deezer);
  const listenBrainz = useConnectedAccounts((s) => s.listenBrainz);
  const connectedPlaylists = useConnectedAccounts((s) => s.connectedPlaylists);
  const playlistsLoading = useConnectedAccounts((s) => s.playlistsLoading);
  const playlistsLoaded = useConnectedAccounts((s) => s.playlistsLoaded);
  const playlistsError = useConnectedAccounts((s) => s.playlistsError);
  const fetchConnectedPlaylists = useConnectedAccounts((s) => s.fetchConnectedPlaylists);

  const [newName, setNewName] = useState('');
  const [importOpen, setImportOpen] = useState(false);
  const [syncingKey, setSyncingKey] = useState<string | null>(null);
  const [syncStatus, setSyncStatus] = useState<string | null>(null);
  const [syncError, setSyncError] = useState<string | null>(null);
  const [sharingPlaylist, setSharingPlaylist] = useState(false);
  const [shareModal, setShareModal] = useState<{ name: string; shareUrl: string; shareId: string } | null>(null);
  const [shareError, setShareError] = useState<string | null>(null);
  const [copiedShareLink, setCopiedShareLink] = useState(false);

  const handleShareLocalPlaylist = async (pl: LocalPlaylist) => {
    setSharingPlaylist(true);
    setShareError(null);
    const res = await publishSharedPlaylist(pl);
    setSharingPlaylist(false);
    if (res.ok && res.shareUrl && res.shareId) {
      await navigator.clipboard?.writeText(res.shareUrl).catch(() => {});
      setCopiedShareLink(true);
      setShareModal({ name: pl.name, shareUrl: res.shareUrl, shareId: res.shareId });
      window.setTimeout(() => setCopiedShareLink(false), 2200);
    } else {
      setShareError(res.error ?? 'Gagal membuat link share playlist.');
    }
  };

  const hasConnectedPlatform =
    desktopAccounts.spotify.connected ||
    desktopAccounts.youtubeMusic.connected ||
    Boolean(deezer) ||
    Boolean(listenBrainz);

  useEffect(() => {
    if (section !== 'playlists' || !hasConnectedPlatform) return;
    if (!playlistsLoaded && !playlistsLoading) {
      void fetchConnectedPlaylists();
    }
  }, [section, hasConnectedPlatform, playlistsLoaded, playlistsLoading, fetchConnectedPlaylists]);

  const handleDeletePlaylist = async (pl: LocalPlaylist, redirectAfter: boolean) => {
    const ok = await confirm({
      title: 'Hapus playlist?',
      message: `Playlist "${pl.name}" (${pl.tracks.length} lagu) akan dihapus permanen dari library lokalmu.`,
      confirmLabel: 'Hapus Playlist',
      danger: true,
    });
    if (!ok) return;
    deletePlaylist(pl.id);
    if (redirectAfter) navigate('/library/playlists');
  };

  const handleSyncConnectedPlaylist = async (pl: RemoteUserPlaylist) => {
    if (syncingKey) return;
    const key = `${pl.provider}:${pl.id}`;
    setSyncingKey(key);
    setSyncError(null);
    setSyncStatus('Mengambil daftar lagu…');
    try {
      if (pl.provider === 'spotify' && window.wavlyDesktop?.fetchSpotifyPlaylistTracks) {
        const res = await window.wavlyDesktop.fetchSpotifyPlaylistTracks(pl.id);
        if (!res.ok || !res.tracks) throw new Error(res.error || 'Could not load Spotify playlist.');
        const { tracks } = await matchRawTracksToWavly(res.tracks, (done, total) => {
          setSyncStatus(`Mencocokkan ${done}/${total} lagu…`);
        });
        if (tracks.length === 0) throw new Error('No playable matches found for this playlist.');
        const created = createPlaylistWithTracks(res.title || pl.title, tracks, {
          description: res.description,
          coverImage: res.coverImage || pl.thumbnail || null,
        });
        navigate(`/library/playlist/${encodeURIComponent(created.id)}`);
        return;
      }
      if (pl.importUrl) {
        const res = await importPlaylistFromUrl(pl.importUrl, (stage, done, total) => {
          setSyncStatus(stage === 'fetching' ? 'Mengambil daftar lagu…' : `Mencocokkan ${done}/${total} lagu…`);
        });
        if (res.tracks.length === 0) throw new Error('No playable matches found for this playlist.');
        const created = createPlaylistWithTracks(res.title || pl.title, res.tracks, {
          description: res.description,
          coverImage: res.coverImage || pl.thumbnail || null,
        });
        navigate(`/library/playlist/${encodeURIComponent(created.id)}`);
        return;
      }
      setImportOpen(true);
    } catch (err) {
      setSyncError(err instanceof Error ? err.message : 'Failed to sync playlist.');
    } finally {
      setSyncingKey(null);
      setSyncStatus(null);
    }
  };

  // Single Local Playlist Detail View
  if (id) {
    const playlist = playlists.find((p) => p.id === id);
    if (!playlist) {
      return (
        <>
          <PageHeader title="Playlist" />
          <EmptyState title="Playlist not found" detail="This local playlist may have been deleted." />
        </>
      );
    }
    const durationText = formatPlaylistDuration(playlist);
    const source = { title: playlist.name, type: 'playlist' as const, id: playlist.id };

    return (
      <>
        <section className="mx-(--body-gutter) flex flex-wrap items-end gap-6 pt-8 pb-6 max-sm:flex-col max-sm:items-start max-sm:gap-4">
          <button
            type="button"
            onClick={() => openEditPlaylistModal(playlist.id)}
            className="group relative size-[176px] flex-none cursor-pointer overflow-hidden rounded-[14px] border border-white/[0.1] bg-quinary shadow-[0_14px_38px_rgba(0,0,0,0.45)] max-sm:size-[144px]"
            title="Edit cover & detail playlist"
          >
            <PlaylistCover coverImage={playlist.coverImage} tracks={playlist.tracks} iconSize={48} className="size-full" />
            <div className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 bg-black/55 opacity-0 transition-opacity group-hover:opacity-100">
              <Camera size={22} className="text-white" />
              <span className="type-caption-1 font-medium text-white">Edit Cover</span>
            </div>
          </button>

          <div className="min-w-0 flex-1">
            <p className="type-caption-2 font-semibold uppercase tracking-[0.08em] text-tertiary">Playlist Lokal</p>
            <h1 className="mt-1 break-words type-[800_32px/38px] tracking-[-0.025em] text-primary max-sm:type-[800_24px/30px]">
              {playlist.name}
            </h1>
            {playlist.description && (
              <p className="mt-2 max-w-[620px] type-body-reduced text-secondary">{playlist.description}</p>
            )}
            <p className="mt-2 type-callout text-secondary">
              {playlist.tracks.length} {playlist.tracks.length === 1 ? 'lagu' : 'lagu'}
              {durationText ? ` · ${durationText}` : ''}
            </p>

            <div className="mt-4 flex flex-wrap items-center gap-2">
              {playlist.tracks.length > 0 && (
                <>
                  <button
                    type="button"
                    onClick={() => playTracks(playlist.tracks, 0, source)}
                    className="inline-flex h-9 cursor-pointer items-center gap-2 rounded-[10px] bg-key px-4 type-callout-emphasized text-white transition-all hover:brightness-110 active:scale-[0.98]"
                  >
                    <Play size={14} fill="currentColor" />
                    <span>Putar</span>
                  </button>
                  {playlist.tracks.length > 1 && (
                    <button
                      type="button"
                      onClick={() => shuffleList(playlist.tracks, { source })}
                      className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] border border-white/[0.1] bg-white/[0.05] px-3.5 type-callout-emphasized text-primary transition-colors hover:bg-white/[0.1]"
                    >
                      <Shuffle size={14} />
                      <span>Acak</span>
                    </button>
                  )}
                </>
              )}
              <button
                type="button"
                disabled={sharingPlaylist}
                onClick={() => void handleShareLocalPlaylist(playlist)}
                className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] border border-key/35 bg-nav-selected px-3.5 type-callout-emphasized text-key transition-colors hover:bg-key/20 disabled:opacity-60"
              >
                {sharingPlaylist ? <Loader2 size={13} className="animate-spin" /> : <Share2 size={13} />}
                <span>Share</span>
              </button>
              <button
                type="button"
                onClick={() => openEditPlaylistModal(playlist.id)}
                className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] border border-white/[0.1] bg-white/[0.05] px-3.5 type-callout-emphasized text-primary transition-colors hover:bg-white/[0.1]"
              >
                <Pencil size={13} />
                <span>Edit</span>
              </button>
              <button
                type="button"
                onClick={() => void handleDeletePlaylist(playlist, true)}
                className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] border border-white/[0.08] bg-white/[0.03] px-3.5 type-callout-emphasized text-secondary transition-colors hover:border-red/40 hover:bg-red/10 hover:text-red"
              >
                <Trash2 size={14} />
                <span>Hapus</span>
              </button>
            </div>
            {shareError && (
              <p className="mt-2.5 type-caption-1 text-red-400">{shareError}</p>
            )}
          </div>
        </section>

        {shareModal && (
          <div
            className="fixed inset-0 z-(--z-modal) grid place-items-center bg-black/70 p-4 backdrop-blur-md"
            onClick={() => setShareModal(null)}
          >
            <div
              className="w-full max-w-[460px] rounded-[20px] border border-divider bg-tertiary p-5 shadow-[0_24px_64px_rgba(0,0,0,0.65)]"
              onClick={(e) => e.stopPropagation()}
            >
              <div className="flex items-center justify-between">
                <div>
                  <h3 className="type-title-3-emphasized text-primary">Share Playlist</h3>
                  <p className="type-caption-1 text-tertiary">Siapa saja dengan link ini bisa membuka &amp; menyimpan &ldquo;{shareModal.name}&rdquo;.</p>
                </div>
                <button
                  type="button"
                  onClick={() => setShareModal(null)}
                  className="grid size-8 place-items-center rounded-full text-secondary hover:bg-quinary hover:text-primary"
                >
                  <X size={16} />
                </button>
              </div>
              <div className="mt-4 flex items-center gap-2 rounded-[12px] border border-divider bg-quinary px-3 py-2.5">
                <span className="min-w-0 flex-1 truncate type-caption-1 text-primary">{shareModal.shareUrl}</span>
                <button
                  type="button"
                  onClick={async () => {
                    await navigator.clipboard?.writeText(shareModal.shareUrl).catch(() => {});
                    setCopiedShareLink(true);
                    window.setTimeout(() => setCopiedShareLink(false), 2000);
                  }}
                  className="inline-flex h-7 flex-none cursor-pointer items-center gap-1 rounded-pill bg-key px-3 type-caption-1 font-semibold text-white hover:brightness-110"
                >
                  {copiedShareLink ? <Check size={12} /> : <Copy size={12} />}
                  <span>{copiedShareLink ? 'Disalin' : 'Copy'}</span>
                </button>
              </div>
              <div className="mt-4 flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => {
                    const sid = shareModal.shareId;
                    setShareModal(null);
                    navigate(`/p/${encodeURIComponent(sid)}`);
                  }}
                  className="inline-flex h-9 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-4 type-callout-medium text-primary hover:bg-quaternary"
                >
                  <ExternalLink size={14} />
                  <span>Lihat Halaman Publik</span>
                </button>
              </div>
            </div>
          </div>
        )}

        {playlist.tracks.length === 0 ? (
          <EmptyState
            title="Playlist ini masih kosong"
            detail="Klik menu ⋯ di lagu mana saja lalu pilih Add to Playlist untuk mulai mengisi."
          />
        ) : (
          <div className={seeAllTracks}>
            <TrackList tracks={playlist.tracks} variant="playlist" source={source} localPlaylistId={playlist.id} />
          </div>
        )}
      </>
    );
  }

  if (section === 'recent') {
    return (
      <>
        <div className="flex flex-wrap items-end justify-between gap-4 pr-(--body-gutter)">
          <PageHeader title="Recently Played" />
          {history.length > 0 && (
            <button
              type="button"
              onClick={clearHistory}
              className="mb-2 ml-(--body-gutter) inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-[9px] border border-white/[0.1] bg-white/[0.04] px-3.5 type-callout-emphasized text-secondary hover:text-primary"
            >
              Clear History
            </button>
          )}
        </div>
        {history.length === 0 ? (
          <EmptyState title="No listening history yet" detail="Songs you play in Wavly will appear here automatically." />
        ) : (
          <div className={seeAllTracks}>
            <TrackList tracks={history} variant="playlist" source={{ title: 'Recently Played', type: 'library', id: 'recent' }} />
          </div>
        )}
      </>
    );
  }

  if (section === 'downloads') {
    const offlineTracks = offlineItems.map((i) => i.track);
    const totalBytes = offlineItems.reduce((sum, i) => sum + i.sizeBytes, 0);
    return (
      <>
        <div className="flex flex-wrap items-end justify-between gap-4 pr-(--body-gutter)">
          <PageHeader title="Offline Downloads" />
          {offlineTracks.length > 0 && (
            <div className="flex items-center gap-2 pb-2 pl-(--body-gutter)">
              <span className="inline-flex h-8 items-center gap-1.5 rounded-[9px] border border-white/[0.08] bg-quinary px-3 type-callout text-secondary">
                <HardDriveDownload size={13} className="text-green" />
                <span>{formatBytes(totalBytes)} stored</span>
              </span>
              <button
                type="button"
                onClick={() => playTracks(offlineTracks, 0, { title: 'Offline Downloads', type: 'library', id: 'downloads' })}
                className="inline-flex h-9 cursor-pointer items-center gap-2 rounded-[10px] bg-key px-4 type-callout-emphasized text-white transition-all hover:brightness-110"
              >
                <Play size={14} fill="currentColor" />
                <span>Play Offline ({offlineTracks.length})</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  void confirm({
                    title: 'Hapus semua lagu offline?',
                    message: `Semua ${offlineTracks.length} lagu unduhan offline akan dihapus dari perangkat ini.`,
                    confirmLabel: 'Hapus Semua',
                    danger: true,
                  }).then((ok) => {
                    if (ok) void clearAllDownloads();
                  });
                }}
                className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] border border-white/[0.08] bg-quinary px-3.5 type-callout-emphasized text-secondary transition-colors hover:border-red/40 hover:text-red"
              >
                <Trash2 size={14} />
                <span>Clear</span>
              </button>
            </div>
          )}
        </div>
        {offlineTracks.length === 0 ? (
          <EmptyState
            title="No offline music yet"
            detail="Click the download icon in the player, the Now Playing panel, or any track's ⋯ menu to save songs locally for offline listening."
          />
        ) : (
          <div className={seeAllTracks}>
            <TrackList tracks={offlineTracks} variant="playlist" source={{ title: 'Offline Downloads', type: 'library', id: 'downloads' }} />
          </div>
        )}
      </>
    );
  }

  if (section === 'songs') {
    return (
      <>
        <div className="flex flex-wrap items-end justify-between gap-4 pr-(--body-gutter)">
          <PageHeader title="Liked Songs" />
          {liked.length > 0 && (
            <button
              type="button"
              onClick={() => playTracks(liked, 0, { title: 'Liked Songs', type: 'library', id: 'songs' })}
              className="mb-2 ml-(--body-gutter) inline-flex h-9 cursor-pointer items-center gap-2 rounded-[10px] bg-key px-4 type-callout-emphasized text-white transition-all hover:brightness-110"
            >
              <Play size={14} fill="currentColor" />
              <span>Play Liked ({liked.length})</span>
            </button>
          )}
        </div>
        {liked.length === 0 ? (
          <EmptyState
            title="No liked songs yet"
            detail="Tap the heart icon on any track or inside the floating player to save it to your local library."
          />
        ) : (
          <div className={seeAllTracks}>
            <TrackList tracks={liked} variant="playlist" source={{ title: 'Liked Songs', type: 'library', id: 'songs' }} />
          </div>
        )}
      </>
    );
  }

  if (section === 'playlists') {
    const handleSubmit = (e: React.FormEvent) => {
      e.preventDefault();
      if (!newName.trim()) {
        useUi.getState().openCreatePlaylistModal({ navigateAfter: true });
        return;
      }
      const pl = createPlaylist(newName.trim());
      setNewName('');
      navigate(`/library/playlist/${encodeURIComponent(pl.id)}`);
    };

    return (
      <>
        <PageHeader title="Your Playlists" />
        <div className="px-(--body-gutter) pt-3 pb-8">
          <div className="mb-6 flex flex-wrap items-center gap-2.5">
            <form onSubmit={handleSubmit} className="flex min-w-[240px] max-w-[440px] flex-1 items-center gap-2">
              <input
                type="text"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder="Nama playlist baru…"
                className="h-9 flex-1 rounded-[10px] border border-white/[0.1] bg-quinary px-3.5 type-body-reduced text-primary placeholder:text-tertiary outline-none focus:border-white/30"
              />
              <button
                type="submit"
                className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] bg-key px-4 type-callout-emphasized text-white transition-all hover:brightness-110 active:scale-[0.98]"
              >
                <Plus size={15} strokeWidth={2.4} />
                <span>Create</span>
              </button>
            </form>
            <button
              type="button"
              onClick={() => setImportOpen(true)}
              className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-[10px] border border-white/[0.1] bg-white/[0.04] px-4 type-callout-emphasized text-primary transition-colors hover:bg-white/[0.09]"
            >
              <Upload size={14} strokeWidth={2.2} className="text-secondary" />
              <span>Import Playlist</span>
            </button>
          </div>
          {importOpen && <ImportPlaylistModal onClose={() => setImportOpen(false)} />}

          {playlists.length === 0 && !hasConnectedPlatform ? (
            <EmptyState
              title="No playlists yet"
              detail="Create a local playlist above or use Add to Playlist from any track menu — stored right on your device."
            />
          ) : playlists.length > 0 ? (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
              {playlists.map((pl) => (
                <div
                  key={pl.id}
                  className="group relative flex flex-col rounded-[14px] border border-white/[0.07] bg-white/[0.03] p-3.5 transition-colors hover:border-white/[0.15] hover:bg-white/[0.05]"
                >
                  <PrefetchLink to={`/library/playlist/${encodeURIComponent(pl.id)}`} className="flex flex-1 flex-col gap-3">
                    <PlaylistCover
                      coverImage={pl.coverImage}
                      tracks={pl.tracks}
                      iconSize={40}
                      className="aspect-square w-full rounded-[10px]"
                    />
                    <div className="min-w-0">
                      <div className="truncate type-title-3-emphasized text-primary">{pl.name}</div>
                      {pl.description && <div className="mt-0.5 truncate type-caption-1 text-tertiary">{pl.description}</div>}
                      <div className="mt-0.5 type-callout text-secondary">
                        {pl.tracks.length} {pl.tracks.length === 1 ? 'lagu' : 'lagu'}
                      </div>
                    </div>
                  </PrefetchLink>

                  <div className="absolute top-5 right-5 flex items-center gap-1 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100 max-sm:opacity-100">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        openEditPlaylistModal(pl.id);
                      }}
                      title="Edit nama & cover"
                      aria-label={`Edit ${pl.name}`}
                      className="grid size-7 cursor-pointer place-items-center rounded-[8px] bg-black/75 text-white/85 backdrop-blur-md transition-colors hover:bg-black hover:text-white"
                    >
                      <Pencil size={13} />
                    </button>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        void handleDeletePlaylist(pl, false);
                      }}
                      title="Hapus playlist"
                      aria-label={`Hapus ${pl.name}`}
                      className="grid size-7 cursor-pointer place-items-center rounded-[8px] bg-black/75 text-white/85 backdrop-blur-md transition-colors hover:bg-red hover:text-white"
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          ) : null}

          {hasConnectedPlatform && (
            <section className={playlists.length > 0 ? 'mt-10' : 'mt-2'}>
              <div className="mb-4 flex items-center justify-between gap-3">
                <div>
                  <h2 className="type-title-3-emphasized text-primary">From Connected Accounts</h2>
                  <p className="mt-0.5 type-caption-1 text-secondary">
                    {syncStatus || 'Select any playlist to import and play directly in Wavly'}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={playlistsLoading || syncingKey !== null}
                  onClick={() => void fetchConnectedPlaylists()}
                  className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-[9px] border border-white/[0.1] bg-white/[0.04] px-3 type-caption-1 font-medium text-secondary transition-colors hover:bg-white/[0.09] hover:text-primary disabled:opacity-45"
                >
                  <RefreshCw size={12} className={playlistsLoading ? 'animate-spin' : undefined} />
                  <span>Refresh</span>
                </button>
              </div>

              {(playlistsError || syncError) && (
                <div className="mb-4 flex items-center gap-2 rounded-[11px] border border-red/25 bg-red/10 px-3.5 py-2.5 type-caption-1 text-red">
                  <AlertCircle size={14} className="flex-none" />
                  <span>{syncError || playlistsError}</span>
                </div>
              )}

              {playlistsLoading && connectedPlaylists.length === 0 ? (
                <div className="flex items-center gap-2.5 py-8 text-secondary">
                  <Loader2 size={16} className="animate-spin" />
                  <span className="type-callout">Loading playlists from your connected accounts…</span>
                </div>
              ) : connectedPlaylists.length === 0 ? (
                <p className="py-4 type-callout text-secondary">
                  No playlists loaded yet. Click Refresh or reconnect your account in Settings.
                </p>
              ) : (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
                  {connectedPlaylists.map((pl) => {
                    const key = `${pl.provider}:${pl.id}`;
                    const busy = syncingKey === key;
                    return (
                      <button
                        key={key}
                        type="button"
                        disabled={syncingKey !== null}
                        onClick={() => void handleSyncConnectedPlaylist(pl)}
                        className="group flex cursor-pointer flex-col gap-3 rounded-[14px] border border-white/[0.07] bg-white/[0.03] p-3.5 text-left transition-colors hover:border-white/[0.16] hover:bg-white/[0.06] disabled:opacity-60"
                      >
                        <div className="relative grid aspect-square w-full place-items-center overflow-hidden rounded-[10px] bg-quinary">
                          {pl.thumbnail ? (
                            <img src={pl.thumbnail} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
                          ) : (
                            <span style={{ color: CONNECTED_ACCENT[pl.provider] ?? '#fff' }}>
                              <PlatformMark provider={pl.provider} size={36} />
                            </span>
                          )}
                          <span
                            className="absolute right-2 bottom-2 grid size-7 place-items-center rounded-full bg-black/75 backdrop-blur-md"
                            style={{ color: CONNECTED_ACCENT[pl.provider] ?? '#fff' }}
                          >
                            {busy ? <Loader2 size={14} className="animate-spin text-white" /> : <PlatformMark provider={pl.provider} size={14} />}
                          </span>
                        </div>
                        <div className="min-w-0">
                          <div className="truncate type-title-3-emphasized text-primary">{pl.title}</div>
                          <div className="mt-0.5 truncate type-callout text-secondary">
                            {busy
                              ? syncStatus || 'Syncing…'
                              : pl.trackCount != null
                                ? `${pl.trackCount} tracks · Tap to import`
                                : pl.subtitle || 'Tap to import'}
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </section>
          )}
        </div>
      </>
    );
  }

  return <Navigate to="/library/songs" replace />;
}
