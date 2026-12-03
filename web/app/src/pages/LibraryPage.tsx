import { HardDriveDownload, ListMusic, Play, Plus, Trash2, Upload } from 'lucide-react';
import { useState } from 'react';
import { Navigate, useNavigate, useParams } from 'react-router';
import { ImportPlaylistModal } from '@/components/ImportPlaylistModal';
import { PageHeader } from '@/components/PageHeader';
import { PrefetchLink } from '@/components/PrefetchLink';
import { EmptyState } from '@/components/music/States';
import { TrackList } from '@/components/music/TrackList';
import { useLocalLibrary } from '@/state/localLibrary';
import { formatBytes, useOfflineLibrary } from '@/state/offlineLibrary';
import { usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';
import { seeAllTracks } from './pageStyles';

/**
 * Wavly Local Library:
 * - /library/recent        -> Recently Played (auto-recorded locally)
 * - /library/songs         -> Liked Songs
 * - /library/playlists     -> All custom local playlists + creator
 * - /library/playlist/:id  -> Single local playlist view
 */
export default function LibraryPage() {
  const { section, id } = useParams();
  const navigate = useNavigate();
  const liked = useLocalLibrary((s) => s.liked);
  const history = useLocalLibrary((s) => s.history);
  const playlists = useLocalLibrary((s) => s.playlists);
  const createPlaylist = useLocalLibrary((s) => s.createPlaylist);
  const deletePlaylist = useLocalLibrary((s) => s.deletePlaylist);
  const clearHistory = useLocalLibrary((s) => s.clearHistory);
  const offlineItems = useOfflineLibrary((s) => s.items);
  const clearAllDownloads = useOfflineLibrary((s) => s.clearAllDownloads);
  const playTracks = usePlayer.getState().playTracks;
  const [newName, setNewName] = useState('');
  const [importOpen, setImportOpen] = useState(false);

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
    return (
      <>
        <div className="flex flex-wrap items-end justify-between gap-4 pr-(--body-gutter)">
          <PageHeader title={playlist.name} />
          <div className="flex items-center gap-2 pb-2 pl-(--body-gutter)">
            {playlist.tracks.length > 0 && (
              <button
                type="button"
                onClick={() => playTracks(playlist.tracks, 0, { title: playlist.name, type: 'playlist', id: playlist.id })}
                className="inline-flex h-9 items-center gap-2 rounded-pill wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)]"
              >
                <Play size={15} fill="currentColor" />
                <span>Play All</span>
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                if (window.confirm(`Delete playlist "${playlist.name}"?`)) {
                  deletePlaylist(playlist.id);
                  navigate('/library/playlists');
                }
              }}
              className="inline-flex h-9 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3.5 type-callout-emphasized text-secondary transition-colors hover:border-red/40 hover:text-red"
            >
              <Trash2 size={14} />
              <span>Delete</span>
            </button>
          </div>
        </div>
        {playlist.tracks.length === 0 ? (
          <EmptyState
            title="This playlist is empty"
            detail="Click the ⋯ menu on any song and choose Add to Playlist to build your mix."
          />
        ) : (
          <div className={seeAllTracks}>
            <TrackList tracks={playlist.tracks} variant="playlist" source={{ title: playlist.name, type: 'playlist', id: playlist.id }} />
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
              className="mb-2 ml-(--body-gutter) inline-flex h-8 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3.5 type-callout-emphasized text-secondary hover:text-primary"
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
              <span className="inline-flex h-8 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3 type-callout text-secondary">
                <HardDriveDownload size={13} className="text-green" />
                <span>{formatBytes(totalBytes)} stored</span>
              </span>
              <button
                type="button"
                onClick={() => playTracks(offlineTracks, 0, { title: 'Offline Downloads', type: 'library', id: 'downloads' })}
                className="inline-flex h-9 items-center gap-2 rounded-pill wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)]"
              >
                <Play size={15} fill="currentColor" />
                <span>Play Offline ({offlineTracks.length})</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  if (window.confirm(`Remove all ${offlineTracks.length} offline downloaded tracks?`)) {
                    void clearAllDownloads();
                  }
                }}
                className="inline-flex h-9 items-center gap-1.5 rounded-pill border border-divider bg-quinary px-3.5 type-callout-emphasized text-secondary transition-colors hover:border-red/40 hover:text-red"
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
              className="mb-2 ml-(--body-gutter) inline-flex h-9 items-center gap-2 rounded-pill wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)]"
            >
              <Play size={15} fill="currentColor" />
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
                placeholder="New playlist name…"
                className="h-9 flex-1 rounded-pill border border-divider bg-quinary px-4 type-body text-primary placeholder:text-tertiary focus:border-key"
              />
              <button
                type="submit"
                className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-pill wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)]"
              >
                <Plus size={15} strokeWidth={2.4} />
                <span>Create</span>
              </button>
            </form>
            <button
              type="button"
              onClick={() => setImportOpen(true)}
              className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-pill border border-key/35 bg-nav-selected px-4 type-callout-emphasized text-primary transition-colors hover:border-key hover:bg-quinary"
            >
              <Upload size={14} strokeWidth={2.3} className="text-key" />
              <span>Import Playlist</span>
            </button>
          </div>
          {importOpen && <ImportPlaylistModal onClose={() => setImportOpen(false)} />}

          {playlists.length === 0 ? (
            <EmptyState
              title="No playlists yet"
              detail="Create a local playlist above or use Add to Playlist from any track menu — stored right in your browser with no account required."
            />
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-4">
              {playlists.map((pl) => (
                <PrefetchLink
                  key={pl.id}
                  to={`/library/playlist/${encodeURIComponent(pl.id)}`}
                  className="wavly-sonic-card group flex flex-col gap-3 rounded-[16px] p-4 transition-transform duration-150 hover:-translate-y-0.5"
                >
                  <div className="relative grid aspect-square w-full place-items-center overflow-hidden rounded-[10px] bg-quinary">
                    {pl.tracks[0]?.thumbnail ? (
                      <img src={pl.tracks[0].thumbnail} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
                    ) : (
                      <ListMusic size={42} className="text-tertiary" />
                    )}
                  </div>
                  <div className="min-w-0">
                    <div className="truncate type-title-3-emphasized text-primary">{pl.name}</div>
                    <div className="mt-0.5 type-callout text-secondary">
                      {pl.tracks.length} {pl.tracks.length === 1 ? 'track' : 'tracks'}
                    </div>
                  </div>
                </PrefetchLink>
              ))}
            </div>
          )}
        </div>
      </>
    );
  }

  return <Navigate to="/library/songs" replace />;
}
