import {
  ArrowDownToLine,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Heart,
  ListEnd,
  ListPlus,
  ListStart,
  Loader2,
  MoreHorizontal,
  Plus,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { Menu, MenuHeader, MenuItem, MenuSeparator, type MenuPlacement } from '@/components/Menu';
import type { Track } from '@/data/music/types';
import { useLocalLibrary } from '@/state/localLibrary';
import { useOfflineLibrary } from '@/state/offlineLibrary';
import { usePlayer } from '@/state/player';
import { useUi } from '@/state/ui';

function PlaylistChoices({ track, onDone, onBack }: { track: Track; onDone: () => void; onBack: () => void }) {
  const playlists = useLocalLibrary((s) => s.playlists);
  const addTrack = useLocalLibrary((s) => s.addTrackToPlaylist);
  const openCreatePlaylistModal = useUi((s) => s.openCreatePlaylistModal);

  return (
    <>
      <MenuItem icon={<ChevronLeft size={14} />} onSelect={onBack}>
        Back
      </MenuItem>
      <MenuSeparator />
      <MenuHeader>Add to Local Playlist</MenuHeader>
      <MenuItem
        icon={<Plus size={14} />}
        onSelect={() => {
          onDone();
          openCreatePlaylistModal({
            initialTrack: track,
            defaultName: track.album?.name || '',
            navigateAfter: false,
          });
        }}
      >
        New Playlist…
      </MenuItem>
      {playlists.length > 0 && <MenuSeparator />}
      {playlists.map((pl) => (
        <MenuItem
          key={pl.id}
          onSelect={() => {
            addTrack(pl.id, track);
            onDone();
          }}
        >
          {pl.name}
        </MenuItem>
      ))}
    </>
  );
}

function TrackMenuItems({
  track,
  localPlaylistId,
  onClose,
}: {
  track: Track;
  localPlaylistId?: string;
  onClose: () => void;
}) {
  const [view, setView] = useState<'main' | 'playlists'>('main');
  const liked = useLocalLibrary((s) => s.liked.some((t) => t.videoId === track.videoId));
  const toggleLike = useLocalLibrary((s) => s.toggleLike);
  const removeTrackFromPlaylist = useLocalLibrary((s) => s.removeTrackFromPlaylist);
  const downloaded = useOfflineLibrary((s) => s.items.some((i) => i.videoId === track.videoId));
  const dlProgress = useOfflineLibrary((s) => s.downloading[track.videoId]);
  const downloadTrack = useOfflineLibrary((s) => s.downloadTrack);
  const removeDownload = useOfflineLibrary((s) => s.removeDownload);
  const openShareMusicModal = useUi((s) => s.openShareMusicModal);

  if (view === 'playlists') {
    return <PlaylistChoices track={track} onDone={onClose} onBack={() => setView('main')} />;
  }
  const { playNext, addToQueue } = usePlayer.getState();
  const isDownloading = dlProgress !== undefined;
  return (
    <>
      <MenuItem icon={<ListStart size={15} />} onSelect={() => (onClose(), playNext([track]))}>
        Play Next
      </MenuItem>
      <MenuItem icon={<ListEnd size={15} />} onSelect={() => (onClose(), addToQueue([track]))}>
        Add to Queue
      </MenuItem>
      <MenuSeparator />
      <MenuItem
        icon={
          isDownloading ? (
            <Loader2 size={15} className="animate-spin text-key" />
          ) : downloaded ? (
            <CheckCircle2 size={15} className="text-green" />
          ) : (
            <ArrowDownToLine size={15} />
          )
        }
        onSelect={() => {
          if (downloaded) void removeDownload(track.videoId);
          else if (!isDownloading) void downloadTrack(track);
          onClose();
        }}
      >
        {isDownloading ? `Downloading (${dlProgress}%)…` : downloaded ? 'Remove Offline Download' : 'Download for Offline'}
      </MenuItem>
      <MenuItem
        icon={<Heart size={15} className={liked ? 'text-key' : undefined} fill={liked ? 'currentColor' : 'none'} />}
        onSelect={() => {
          toggleLike(track);
          onClose();
        }}
      >
        {liked ? 'Remove from Liked Songs' : 'Add to Liked Songs'}
      </MenuItem>
      <MenuItem icon={<ListPlus size={15} />} trailing={<ChevronRight size={14} />} onSelect={() => setView('playlists')}>
        Add to Playlist
      </MenuItem>
      <MenuItem
        icon={<Sparkles size={15} className="text-key" />}
        onSelect={() => {
          onClose();
          openShareMusicModal(track);
        }}
      >
        Share Aesthetic Card
      </MenuItem>
      {localPlaylistId && (
        <>
          <MenuSeparator />
          <MenuItem
            icon={<Trash2 size={15} className="text-red" />}
            onSelect={() => {
              removeTrackFromPlaylist(localPlaylistId, track.videoId);
              onClose();
            }}
          >
            Remove from this Playlist
          </MenuItem>
        </>
      )}
    </>
  );
}

/**
 * The ⋯ button at the end of a track row: Play Next, Add to Queue,
 * Favorite, and Add to Local Playlist — all working with zero login/extension.
 */
export function TrackMenu({
  track,
  localPlaylistId,
  className,
  placement,
  onOpenChange,
}: {
  track: Track;
  localPlaylistId?: string;
  className?: string;
  placement?: MenuPlacement;
  onOpenChange?: (open: boolean) => void;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const close = useCallback(() => setAnchor(null), []);
  useEffect(() => {
    onOpenChange?.(anchor !== null);
  }, [anchor, onOpenChange]);

  return (
    <>
      <button
        type="button"
        className={className}
        aria-label={`More actions for ${track.title}`}
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        onClick={(event) => {
          event.stopPropagation();
          const el = event.currentTarget;
          setAnchor((open) => (open ? null : el));
        }}
      >
        <MoreHorizontal size={18} />
      </button>
      {anchor && (
        <Menu anchor={anchor} label={track.title} placement={placement} onClose={close}>
          <TrackMenuItems track={track} localPlaylistId={localPlaylistId} onClose={close} />
        </Menu>
      )}
    </>
  );
}
