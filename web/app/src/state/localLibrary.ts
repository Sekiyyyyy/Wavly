import { create } from 'zustand';
import type { Track } from '@/data/music/types';
import { usePlayer } from '@/state/player';
import {
  completeSupabaseOAuthCallback,
  pullCloudLibrary,
  pushCloudLibraryNow,
  scheduleCloudLibraryPush,
  useSupabaseAuth,
} from '@/state/supabaseSync';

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

let nativeSaveTimer: ReturnType<typeof setTimeout> | null = null;
let pendingNativeSerialized: string | null = null;

function flushNativeSaveNow() {
  if (!pendingNativeSerialized || typeof window === 'undefined' || !window.wavlyDesktop?.saveLibrary) return;
  const payload = pendingNativeSerialized;
  pendingNativeSerialized = null;
  if (nativeSaveTimer !== null) {
    clearTimeout(nativeSaveTimer);
    nativeSaveTimer = null;
  }
  void window.wavlyDesktop.saveLibrary(payload).catch(() => {});
}

if (typeof window !== 'undefined') {
  window.addEventListener('pagehide', flushNativeSaveNow);
  window.addEventListener('beforeunload', flushNativeSaveNow);
}

function scheduleNativeSave(data: PersistedLibrary) {
  if (typeof window === 'undefined' || !window.wavlyDesktop?.saveLibrary) return;
  if (nativeSaveTimer !== null) clearTimeout(nativeSaveTimer);
  pendingNativeSerialized = JSON.stringify(data);
  nativeSaveTimer = setTimeout(() => {
    flushNativeSaveNow();
  }, 150);
}

function savePersisted(data: PersistedLibrary): boolean {
  scheduleNativeSave(data);
  scheduleCloudLibraryPush(data);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
    return true;
  } catch {
    // Even if localStorage quota is tight, native disk storage still succeeds on Desktop.
    return typeof window !== 'undefined' && Boolean(window.wavlyDesktop?.saveLibrary);
  }
}

function mergeLibraries(primary: PersistedLibrary, secondary: PersistedLibrary): PersistedLibrary {
  const likedSeen = new Set<string>();
  const liked: Track[] = [];
  for (const t of [...primary.liked, ...secondary.liked]) {
    if (!t?.videoId || likedSeen.has(t.videoId)) continue;
    likedSeen.add(t.videoId);
    liked.push(t);
  }

  const histSeen = new Set<string>();
  const history: Track[] = [];
  for (const t of [...primary.history, ...secondary.history]) {
    if (!t?.videoId || histSeen.has(t.videoId)) continue;
    histSeen.add(t.videoId);
    history.push(t);
    if (history.length >= MAX_HISTORY) break;
  }

  const plById = new Map<string, LocalPlaylist>();
  for (const pl of secondary.playlists) {
    if (pl?.id && pl?.name) plById.set(pl.id, pl);
  }
  for (const pl of primary.playlists) {
    if (!pl?.id || !pl?.name) continue;
    const prev = plById.get(pl.id);
    if (!prev || (pl.updatedAt ?? pl.createdAt ?? 0) >= (prev.updatedAt ?? prev.createdAt ?? 0)) {
      plById.set(pl.id, pl);
    }
  }
  const playlists = [...plById.values()].sort(
    (a, b) => (b.updatedAt ?? b.createdAt ?? 0) - (a.updatedAt ?? a.createdAt ?? 0),
  );

  return { liked, history, playlists };
}

let hydratedOnce = false;

/**
 * Loads the user's persistent `%APPDATA%/Wavly/library.json` from the native Rust/Desktop host
 * on startup so playlists, custom covers, liked songs, and listening history survive restarts & updates.
 */
export async function hydrateNativeLibrary(): Promise<void> {
  if (hydratedOnce || typeof window === 'undefined' || !window.wavlyDesktop?.loadLibrary) return;
  hydratedOnce = true;
  try {
    const res = await window.wavlyDesktop.loadLibrary();
    const cur = useLocalLibrary.getState();
    const currentSnapshot: PersistedLibrary = {
      liked: cur.liked,
      history: cur.history,
      playlists: cur.playlists,
    };
    if (!res?.ok || !res.data) {
      // First boot with native disk store: persist any existing localStorage data immediately.
      if (currentSnapshot.liked.length || currentSnapshot.history.length || currentSnapshot.playlists.length) {
        void window.wavlyDesktop.saveLibrary?.(JSON.stringify(currentSnapshot)).catch(() => {});
      }
      return;
    }
    const parsed = JSON.parse(res.data) as Partial<PersistedLibrary>;
    const disk: PersistedLibrary = {
      liked: Array.isArray(parsed.liked) ? parsed.liked : [],
      history: Array.isArray(parsed.history) ? parsed.history : [],
      playlists: Array.isArray(parsed.playlists) ? parsed.playlists : [],
    };
    const merged = mergeLibraries(disk, currentSnapshot);
    useLocalLibrary.setState(merged);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(merged));
    } catch {
      // Ignore localStorage quota
    }
    // If localStorage had newer entries not yet on disk, flush merged snapshot back to disk.
    if (
      merged.liked.length !== disk.liked.length ||
      merged.history.length !== disk.history.length ||
      merged.playlists.length !== disk.playlists.length
    ) {
      void window.wavlyDesktop.saveLibrary?.(JSON.stringify(merged)).catch(() => {});
    }
  } catch {
    // Keep existing in-memory state if disk read fails
  }
}

/** Completes any pending Google OAuth callback and syncs library with Supabase Cloud. */
export async function syncWithWavlyCloud(): Promise<void> {
  if (typeof window === 'undefined') return;
  await completeSupabaseOAuthCallback();
  if (!useSupabaseAuth.getState().session) return;
  const remote = await pullCloudLibrary();
  const cur = useLocalLibrary.getState();
  const localSnap: PersistedLibrary = {
    liked: cur.liked,
    history: cur.history,
    playlists: cur.playlists,
  };
  if (remote) {
    const merged = mergeLibraries(remote, localSnap);
    useLocalLibrary.setState(merged);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(merged));
    } catch {
      // Ignore quota
    }
    scheduleNativeSave(merged);
    await pushCloudLibraryNow(merged);
  } else if (localSnap.liked.length || localSnap.history.length || localSnap.playlists.length) {
    await pushCloudLibraryNow(localSnap);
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
