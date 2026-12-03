import { create } from 'zustand';
import type { Track } from '@/data/music/types';
import { usePlayer } from '@/state/player';

const STORAGE_KEY = 'wavly:local-library:v1';
const MAX_HISTORY = 100;

export interface LocalPlaylist {
  id: string;
  name: string;
  description?: string;
  coverImage?: string | null;
  tracks: Track[];
  createdAt: number;
  updatedAt?: number;
}

export interface PlaylistMetaPatch {
  name?: string;
  description?: string;
  coverImage?: string | null;
}

interface PersistedLibrary {
  liked: Track[];
  history: Track[];
  playlists: LocalPlaylist[];
}

function loadPersisted(): PersistedLibrary {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { liked: [], history: [], playlists: [] };
    const parsed = JSON.parse(raw) as Partial<PersistedLibrary>;
    return {
      liked: Array.isArray(parsed.liked) ? parsed.liked : [],
      history: Array.isArray(parsed.history) ? parsed.history : [],
      playlists: Array.isArray(parsed.playlists) ? parsed.playlists : [],
    };
  } catch {
    return { liked: [], history: [], playlists: [] };
  }
}

function savePersisted(data: PersistedLibrary): boolean {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
    return true;
  } catch {
    return false;
  }
}

interface LocalLibraryState extends PersistedLibrary {
  isLiked: (videoId: string | null | undefined) => boolean;
  toggleLike: (track: Track) => boolean;
  recordPlay: (track: Track) => void;
  createPlaylist: (name: string, initialTrack?: Track, meta?: Omit<PlaylistMetaPatch, 'name'>) => LocalPlaylist;
  createPlaylistWithTracks: (
    name: string,
    tracks: Track[],
    meta?: Omit<PlaylistMetaPatch, 'name'>,
  ) => LocalPlaylist;
  updatePlaylist: (playlistId: string, patch: PlaylistMetaPatch) => boolean;
  addTrackToPlaylist: (playlistId: string, track: Track) => void;
  removeTrackFromPlaylist: (playlistId: string, videoId: string) => void;
  deletePlaylist: (playlistId: string) => void;
  exportBackupJson: () => string;
  importBackupJson: (raw: string) => { ok: boolean; addedPlaylists: number; addedLiked: number; error?: string };
  clearHistory: () => void;
  clearAll: () => void;
}

const initial = loadPersisted();

export const useLocalLibrary = create<LocalLibraryState>((set, get) => ({
  ...initial,

  isLiked: (videoId) => !!videoId && get().liked.some((t) => t.videoId === videoId),

  toggleLike: (track) => {
    const exists = get().liked.some((t) => t.videoId === track.videoId);
    const liked = exists ? get().liked.filter((t) => t.videoId !== track.videoId) : [track, ...get().liked];
    set({ liked });
    savePersisted({ liked, history: get().history, playlists: get().playlists });
    return !exists;
  },

  recordPlay: (track) => {
    if (!track.videoId || !track.title) return;
    const history = [track, ...get().history.filter((t) => t.videoId !== track.videoId)].slice(0, MAX_HISTORY);
    set({ history });
    savePersisted({ liked: get().liked, history, playlists: get().playlists });
  },

  createPlaylist: (rawName, initialTrack, meta) => {
    const name = rawName.trim() || 'Untitled Playlist';
    const description = meta?.description?.trim() || undefined;
    const coverImage = meta?.coverImage?.trim() || null;
    const now = Date.now();
    const playlist: LocalPlaylist = {
      id: `pl-${now.toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
      name,
      ...(description ? { description } : {}),
      ...(coverImage ? { coverImage } : {}),
      tracks: initialTrack ? [initialTrack] : [],
      createdAt: now,
      updatedAt: now,
    };
    const playlists = [playlist, ...get().playlists];
    set({ playlists });
    savePersisted({ liked: get().liked, history: get().history, playlists });
    return playlist;
  },

  createPlaylistWithTracks: (rawName, rawTracks, meta) => {
    const name = rawName.trim() || 'Imported Playlist';
    const description = meta?.description?.trim() || undefined;
    const coverImage = meta?.coverImage?.trim() || null;
    const seen = new Set<string>();
    const tracks = rawTracks.filter((t) => {
      if (!t.videoId || seen.has(t.videoId)) return false;
      seen.add(t.videoId);
      return true;
    });
    const now = Date.now();
    const playlist: LocalPlaylist = {
      id: `pl-${now.toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
      name,
      ...(description ? { description } : {}),
      ...(coverImage ? { coverImage } : {}),
      tracks,
      createdAt: now,
      updatedAt: now,
    };
    const playlists = [playlist, ...get().playlists];
    set({ playlists });
    savePersisted({ liked: get().liked, history: get().history, playlists });
    return playlist;
  },

  updatePlaylist: (playlistId, patch) => {
    let found = false;
    const playlists = get().playlists.map((pl) => {
      if (pl.id !== playlistId) return pl;
      found = true;
      const nextName = patch.name !== undefined ? patch.name.trim() || pl.name : pl.name;
      const nextDesc = patch.description !== undefined ? patch.description.trim() || undefined : pl.description;
      const nextCover =
        patch.coverImage !== undefined ? (patch.coverImage && patch.coverImage.trim() ? patch.coverImage.trim() : null) : pl.coverImage;
      return {
        ...pl,
        name: nextName,
        description: nextDesc,
        coverImage: nextCover,
        updatedAt: Date.now(),
      };
    });
    if (!found) return false;
    const saved = savePersisted({ liked: get().liked, history: get().history, playlists });
    set({ playlists });
    return saved;
  },

  addTrackToPlaylist: (playlistId, track) => {
    const playlists = get().playlists.map((pl) => {
      if (pl.id !== playlistId) return pl;
      if (pl.tracks.some((t) => t.videoId === track.videoId)) return pl;
      return { ...pl, tracks: [...pl.tracks, track], updatedAt: Date.now() };
    });
    set({ playlists });
    savePersisted({ liked: get().liked, history: get().history, playlists });
  },

  removeTrackFromPlaylist: (playlistId, videoId) => {
    const playlists = get().playlists.map((pl) =>
      pl.id === playlistId
        ? { ...pl, tracks: pl.tracks.filter((t) => t.videoId !== videoId), updatedAt: Date.now() }
        : pl,
    );
    set({ playlists });
    savePersisted({ liked: get().liked, history: get().history, playlists });
  },

  deletePlaylist: (playlistId) => {
    const playlists = get().playlists.filter((pl) => pl.id !== playlistId);
    set({ playlists });
    savePersisted({ liked: get().liked, history: get().history, playlists });
  },

  exportBackupJson: () => {
    const { liked, history, playlists } = get();
    return JSON.stringify(
      {
        app: 'Wavly',
        schemaVersion: 1,
        exportedAt: new Date().toISOString(),
        liked,
        history,
        playlists,
      },
      null,
      2,
    );
  },

  importBackupJson: (raw) => {
    try {
      const parsed = JSON.parse(raw) as Partial<PersistedLibrary>;
      const incomingLiked = Array.isArray(parsed.liked) ? parsed.liked : [];
      const incomingHistory = Array.isArray(parsed.history) ? parsed.history : [];
      const incomingPlaylists = Array.isArray(parsed.playlists) ? parsed.playlists : [];

      const cur = get();
      const likedIds = new Set(cur.liked.map((t) => t.videoId));
      const newLiked = incomingLiked.filter((t) => t?.videoId && !likedIds.has(t.videoId));
      const liked = [...newLiked, ...cur.liked];

      const histSeen = new Set<string>();
      const history = [...cur.history, ...incomingHistory]
        .filter((t) => {
          if (!t?.videoId || histSeen.has(t.videoId)) return false;
          histSeen.add(t.videoId);
          return true;
        })
        .slice(0, MAX_HISTORY);

      const existingPlIds = new Set(cur.playlists.map((p) => p.id));
      const newPlaylists = incomingPlaylists.filter((p) => p?.id && p?.name && !existingPlIds.has(p.id));
      const playlists = [...newPlaylists, ...cur.playlists];

      set({ liked, history, playlists });
      savePersisted({ liked, history, playlists });
      return { ok: true, addedPlaylists: newPlaylists.length, addedLiked: newLiked.length };
    } catch {
      return { ok: false, addedPlaylists: 0, addedLiked: 0, error: 'Invalid Wavly backup JSON file.' };
    }
  },

  clearHistory: () => {
    set({ history: [] });
    savePersisted({ liked: get().liked, history: [], playlists: get().playlists });
  },

  clearAll: () => {
    set({ liked: [], history: [], playlists: [] });
    savePersisted({ liked: [], history: [], playlists: [] });
  },
}));

/**
 * Records every played song into Wavly's local Recently Played history.
 * Called once from AppShell.
 */
export function startLocalHistoryTracking(): () => void {
  let lastRecordedId: string | null = null;
  return usePlayer.subscribe((state) => {
    const np = state.nowPlaying;
    if (!np?.videoId || !np.title) return;
    if (state.status !== 'playing') return;
    if (np.videoId === lastRecordedId) return;
    lastRecordedId = np.videoId;

    const queueTrack = state.queue[state.index]?.track;
    const track: Track =
      queueTrack && queueTrack.videoId === np.videoId
        ? queueTrack
        : {
            videoId: np.videoId,
            title: np.title,
            artists: np.artist ? [{ name: np.artist, id: null }] : [],
            album: null,
            durationSec: np.durationSec || null,
            explicit: false,
            thumbnail: np.artworkUrl,
            index: null,
            plays: null,
          };
    useLocalLibrary.getState().recordPlay(track);
  });
}
