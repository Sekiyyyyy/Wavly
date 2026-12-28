import { withOwnArtistNames } from '@/data/music/artistNames';
import { create } from 'zustand';
import {
  resolveMissingTrackArtists,
  trackNeedsArtistRepair,
  type TrackMetadataPatch,
} from '@/data/music/repairArtists';
import type { Track } from '@/data/music/types';
import {
  getCloudListeningPeersSnapshot,
  hasLocalListeningData,
  mergeRemoteListeningPeers,
} from '@/state/listeningStats';
import { usePlayer } from '@/state/player';
import { useRecentContexts } from '@/state/recentContexts';
import {
  completeSupabaseOAuthCallback,
  pullCloudLibrary,
  pushCloudLibraryNow,
  scheduleCloudLibraryPush,
  useSupabaseAuth,
} from '@/state/supabaseSync';

const STORAGE_KEY = 'wavly:local-library:v1';
const MAX_HISTORY = 100;
const SYNC_THROTTLE_MS = 4_000;

export interface LocalPlaylist {
  id: string;
  name: string;
  description?: string;
  coverImage?: string | null;
  tracks: Track[];
  createdAt: number;
  updatedAt?: number;
  shareId?: string | null;
  isPublic?: boolean;
}

export interface PlaylistMetaPatch {
  name?: string;
  description?: string;
  coverImage?: string | null;
  shareId?: string | null;
  isPublic?: boolean;
}

interface PersistedLibrary {
  liked: Track[];
  history: Track[];
  playlists: LocalPlaylist[];
  likedAt?: Record<string, number>;
  unlikedAt?: Record<string, number>;
  deletedPlaylistIds?: Record<string, number>;
}

function sanitizeTsMap(raw: unknown): Record<string, number> {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {};
  const out: Record<string, number> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === 'number' && Number.isFinite(v) && v > 0) out[k] = v;
  }
  return out;
}

function mergeTsMaps(a?: Record<string, number>, b?: Record<string, number>): Record<string, number> {
  const out: Record<string, number> = { ...(a ?? {}) };
  for (const [k, v] of Object.entries(b ?? {})) {
    if (!out[k] || v > out[k]) out[k] = v;
  }
  return out;
}

function loadPersisted(): PersistedLibrary {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { liked: [], history: [], playlists: [], likedAt: {}, unlikedAt: {}, deletedPlaylistIds: {} };
    const parsed = JSON.parse(raw) as Partial<PersistedLibrary>;
    return {
      liked: Array.isArray(parsed.liked) ? parsed.liked.map(withOwnArtistNames) : [],
      history: Array.isArray(parsed.history) ? parsed.history.map(withOwnArtistNames) : [],
      playlists: Array.isArray(parsed.playlists)
        ? parsed.playlists.map((p) => ({ ...p, tracks: (p.tracks ?? []).map(withOwnArtistNames) }))
        : [],
      likedAt: sanitizeTsMap(parsed.likedAt),
      unlikedAt: sanitizeTsMap(parsed.unlikedAt),
      deletedPlaylistIds: sanitizeTsMap(parsed.deletedPlaylistIds),
    };
  } catch {
    return { liked: [], history: [], playlists: [], likedAt: {}, unlikedAt: {}, deletedPlaylistIds: {} };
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

let localCloudDirty = false;

function savePersisted(data: PersistedLibrary): boolean {
  localCloudDirty = true;
  scheduleNativeSave(data);
  scheduleCloudLibraryPush(data);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
    return true;
  } catch {
    return typeof window !== 'undefined' && Boolean(window.wavlyDesktop?.saveLibrary);
  }
}

function snapshotFromState(s: PersistedLibrary): PersistedLibrary {
  return {
    liked: s.liked,
    history: s.history,
    playlists: s.playlists,
    likedAt: s.likedAt ?? {},
    unlikedAt: s.unlikedAt ?? {},
    deletedPlaylistIds: s.deletedPlaylistIds ?? {},
  };
}

function mergeLibraries(primary: PersistedLibrary, secondary: PersistedLibrary): PersistedLibrary {
  const likedAt = mergeTsMaps(primary.likedAt, secondary.likedAt);
  const unlikedAt = mergeTsMaps(primary.unlikedAt, secondary.unlikedAt);
  const deletedPlaylistIds = mergeTsMaps(primary.deletedPlaylistIds, secondary.deletedPlaylistIds);

  const likedSeen = new Set<string>();
  const liked: Track[] = [];
  for (const t of [...primary.liked, ...secondary.liked]) {
    if (!t?.videoId || likedSeen.has(t.videoId)) continue;
    const lTs = likedAt[t.videoId] ?? 1;
    const uTs = unlikedAt[t.videoId] ?? 0;
    if (uTs > lTs) continue; // Unliked more recently on another device!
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
  const considerPlaylist = (pl: LocalPlaylist) => {
    if (!pl?.id || !pl?.name) return;
    const plTs = pl.updatedAt ?? pl.createdAt ?? 1;
    const delTs = deletedPlaylistIds[pl.id] ?? 0;
    if (delTs >= plTs) return; // Deleted more recently on another device!
    const prev = plById.get(pl.id);
    if (!prev) {
      plById.set(pl.id, pl);
      return;
    }
    const prevTs = prev.updatedAt ?? prev.createdAt ?? 1;
    if (plTs > prevTs) {
      plById.set(pl.id, {
        ...pl,
        // Preserve share metadata & cover/description if the newer peer stripped them.
        description: pl.description ?? prev.description,
        coverImage: pl.coverImage !== undefined ? pl.coverImage : prev.coverImage,
        shareId: pl.shareId ?? prev.shareId,
        isPublic: pl.isPublic ?? prev.isPublic,
      });
    } else if (plTs === prevTs) {
      plById.set(pl.id, {
        ...prev,
        description: prev.description ?? pl.description,
        coverImage: prev.coverImage ?? pl.coverImage,
        shareId: prev.shareId ?? pl.shareId,
        isPublic: prev.isPublic ?? pl.isPublic,
      });
    }
  };
  for (const pl of secondary.playlists) considerPlaylist(pl);
  for (const pl of primary.playlists) considerPlaylist(pl);

  const playlists = [...plById.values()].sort(
    (a, b) => (b.updatedAt ?? b.createdAt ?? 0) - (a.updatedAt ?? a.createdAt ?? 0),
  );

  return { liked, history, playlists, likedAt, unlikedAt, deletedPlaylistIds };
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
    const currentSnapshot = snapshotFromState(useLocalLibrary.getState());
    if (!res?.ok || !res.data) {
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
      likedAt: sanitizeTsMap(parsed.likedAt),
      unlikedAt: sanitizeTsMap(parsed.unlikedAt),
      deletedPlaylistIds: sanitizeTsMap(parsed.deletedPlaylistIds),
    };
    const merged = mergeLibraries(disk, currentSnapshot);
    useLocalLibrary.setState(merged);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(merged));
    } catch {
      // Ignore localStorage quota
    }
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

let syncInFlight: Promise<boolean> | null = null;
let lastSyncAttemptAt = 0;

function libraryDiffersFromRemote(
  merged: PersistedLibrary,
  remote: PersistedLibrary,
  ownPeers: Record<string, unknown>,
  remotePeers?: Record<string, unknown>,
): boolean {
  if (merged.liked.length !== remote.liked.length) return true;
  if (merged.history.length !== remote.history.length) return true;
  if (merged.playlists.length !== remote.playlists.length) return true;
  const remoteLikedIds = new Set(remote.liked.map((t) => t.videoId));
  if (merged.liked.some((t) => !remoteLikedIds.has(t.videoId))) return true;
  const remoteHistIds = new Set(remote.history.map((t) => t.videoId));
  if (merged.history.some((t) => !remoteHistIds.has(t.videoId))) return true;
  const remotePlMap = new Map(remote.playlists.map((p) => [p.id, p]));
  for (const pl of merged.playlists) {
    const r = remotePlMap.get(pl.id);
    if (!r) return true;
    if ((pl.updatedAt ?? pl.createdAt ?? 0) > (r.updatedAt ?? r.createdAt ?? 0)) return true;
    if (pl.tracks.length !== r.tracks.length) return true;
  }
  const ownKeys = Object.keys(ownPeers);
  const remKeys = Object.keys(remotePeers ?? {});
  if (ownKeys.some((k) => !remKeys.includes(k))) return true;
  return false;
}

/**
 * Completes any pending Google OAuth callback and bidirectionally syncs library
 * using conditional `updated_at` checks (only downloads/uploads when data actually changed!).
 */
export async function syncWithWavlyCloud(options?: { force?: boolean }): Promise<boolean> {
  if (typeof window === 'undefined') return false;
  await completeSupabaseOAuthCallback();
  if (!useSupabaseAuth.getState().session) return false;

  const now = Date.now();
  if (!options?.force && now - lastSyncAttemptAt < SYNC_THROTTLE_MS) {
    return true;
  }
  if (syncInFlight) return syncInFlight;

  lastSyncAttemptAt = now;
  syncInFlight = (async () => {
    useSupabaseAuth.setState({ syncing: true, syncStatus: 'Syncing…' });
    try {
      const pull = await pullCloudLibrary({ ifChangedOnly: !options?.force });
      const localSnap = snapshotFromState(useLocalLibrary.getState());
      if (pull.status === 'unchanged') {
        if (localCloudDirty) {
          const pushed = await pushCloudLibraryNow({
            ...localSnap,
            listeningPeers: getCloudListeningPeersSnapshot(),
          });
          if (pushed) localCloudDirty = false;
          return pushed;
        }
        return true;
      }
      if (pull.status === 'data') {
        const remote = pull.snapshot;
        mergeRemoteListeningPeers(remote.listeningPeers);
        const merged = mergeLibraries(remote, localSnap);
        useLocalLibrary.setState(merged);
        try {
          localStorage.setItem(STORAGE_KEY, JSON.stringify(merged));
        } catch {
          // Ignore quota
        }
        scheduleNativeSave(merged);
        const peersSnapshot = getCloudListeningPeersSnapshot();
        const shouldPush =
          localCloudDirty ||
          libraryDiffersFromRemote(merged, remote, peersSnapshot, remote.listeningPeers);
        if (shouldPush) {
          const pushed = await pushCloudLibraryNow({
            ...merged,
            listeningPeers: peersSnapshot,
          });
          if (pushed) localCloudDirty = false;
          return pushed;
        }
        return true;
      }
      if (
        pull.status === 'empty' &&
        (localSnap.liked.length ||
          localSnap.history.length ||
          localSnap.playlists.length ||
          hasLocalListeningData())
      ) {
        const pushed = await pushCloudLibraryNow({
          ...localSnap,
          listeningPeers: getCloudListeningPeersSnapshot(),
        });
        if (pushed) localCloudDirty = false;
        return pushed;
      }
      if (pull.status === 'empty') {
        useSupabaseAuth.setState({ syncStatus: 'Cloud synced', lastSyncedAt: Date.now() });
        return true;
      }
      return false;
    } finally {
      useSupabaseAuth.setState({ syncing: false });
      syncInFlight = null;
    }
  })();

  return syncInFlight;
}

/** Queues a debounced Supabase sync carrying the latest Desktop/Web playtime buckets. */
export function pushListeningStatsToCloud() {
  if (!useSupabaseAuth.getState().session) return;
  localCloudDirty = true;
  const localSnap = snapshotFromState(useLocalLibrary.getState());
  scheduleCloudLibraryPush({
    ...localSnap,
    listeningPeers: getCloudListeningPeersSnapshot(),
  });
}

let artistRepairRunning = false;

/**
 * Automatically repairs tracks already saved in playlists/liked/history that have
 * missing artists (e.g. Release - Topic tracks like "Birds Call Your Name" or
 * video uploads like "Phoebe Bridgers - Waiting Room") and syncs the fix to cloud.
 */
export async function repairLibraryMissingArtists(): Promise<number> {
  if (typeof window === 'undefined' || artistRepairRunning) return 0;
  artistRepairRunning = true;
  try {
    const s = useLocalLibrary.getState();
    const allTracks: Track[] = [
      ...s.playlists.flatMap((p) => p.tracks),
      ...s.liked,
      ...s.history,
    ];
    if (!allTracks.some(trackNeedsArtistRepair)) return 0;
    const patches = await resolveMissingTrackArtists(allTracks);
    const count = Object.keys(patches).length;
    if (count > 0) {
      useLocalLibrary.getState().patchTrackMetadata(patches);
    }
    return count;
  } finally {
    artistRepairRunning = false;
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
  patchTrackMetadata: (patches: Record<string, TrackMetadataPatch>) => void;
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
    const now = Date.now();
    const exists = get().liked.some((t) => t.videoId === track.videoId);
    const liked = exists ? get().liked.filter((t) => t.videoId !== track.videoId) : [track, ...get().liked];
    const likedAt = { ...(get().likedAt ?? {}) };
    const unlikedAt = { ...(get().unlikedAt ?? {}) };
    if (exists) {
      unlikedAt[track.videoId] = now;
    } else {
      likedAt[track.videoId] = now;
    }
    const next: PersistedLibrary = {
      liked,
      history: get().history,
      playlists: get().playlists,
      likedAt,
      unlikedAt,
      deletedPlaylistIds: get().deletedPlaylistIds ?? {},
    };
    set(next);
    savePersisted(next);
    return !exists;
  },

  recordPlay: (track) => {
    if (!track.videoId || !track.title) return;
    const history = [track, ...get().history.filter((t) => t.videoId !== track.videoId)].slice(0, MAX_HISTORY);
    const next = snapshotFromState({ ...get(), history });
    set({ history });
    savePersisted(next);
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
      ...(meta?.shareId ? { shareId: meta.shareId } : {}),
      ...(meta?.isPublic !== undefined ? { isPublic: meta.isPublic } : {}),
      tracks: initialTrack ? [initialTrack] : [],
      createdAt: now,
      updatedAt: now,
    };
    const playlists = [playlist, ...get().playlists];
    const next = snapshotFromState({ ...get(), playlists });
    set({ playlists });
    savePersisted(next);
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
      ...(meta?.shareId ? { shareId: meta.shareId } : {}),
      ...(meta?.isPublic !== undefined ? { isPublic: meta.isPublic } : {}),
      tracks,
      createdAt: now,
      updatedAt: now,
    };
    const playlists = [playlist, ...get().playlists];
    const next = snapshotFromState({ ...get(), playlists });
    set({ playlists });
    savePersisted(next);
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
        patch.coverImage !== undefined
          ? patch.coverImage && patch.coverImage.trim()
            ? patch.coverImage.trim()
            : null
          : pl.coverImage;
      const nextShareId = patch.shareId !== undefined ? patch.shareId : pl.shareId;
      const nextIsPublic = patch.isPublic !== undefined ? patch.isPublic : pl.isPublic;
      return {
        ...pl,
        name: nextName,
        description: nextDesc,
        coverImage: nextCover,
        shareId: nextShareId,
        isPublic: nextIsPublic,
        updatedAt: Date.now(),
      };
    });
    if (!found) return false;
    const next = snapshotFromState({ ...get(), playlists });
    const saved = savePersisted(next);
    set({ playlists });
    return saved;
  },

  addTrackToPlaylist: (playlistId, track) => {
    const playlists = get().playlists.map((pl) => {
      if (pl.id !== playlistId) return pl;
      if (pl.tracks.some((t) => t.videoId === track.videoId)) return pl;
      return { ...pl, tracks: [...pl.tracks, track], updatedAt: Date.now() };
    });
    const next = snapshotFromState({ ...get(), playlists });
    set({ playlists });
    savePersisted(next);
  },

  removeTrackFromPlaylist: (playlistId, videoId) => {
    const playlists = get().playlists.map((pl) =>
      pl.id === playlistId
        ? { ...pl, tracks: pl.tracks.filter((t) => t.videoId !== videoId), updatedAt: Date.now() }
        : pl,
    );
    const next = snapshotFromState({ ...get(), playlists });
    set({ playlists });
    savePersisted(next);
  },

  deletePlaylist: (playlistId) => {
    const playlists = get().playlists.filter((pl) => pl.id !== playlistId);
    const deletedPlaylistIds = { ...(get().deletedPlaylistIds ?? {}), [playlistId]: Date.now() };
    const next = snapshotFromState({ ...get(), playlists, deletedPlaylistIds });
    set({ playlists, deletedPlaylistIds });
    savePersisted(next);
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
      const now = Date.now();
      const likedIds = new Set(cur.liked.map((t) => t.videoId));
      const newLiked = incomingLiked.filter((t) => t?.videoId && !likedIds.has(t.videoId));
      const liked = [...newLiked, ...cur.liked];
      const likedAt = { ...(cur.likedAt ?? {}) };
      for (const t of newLiked) likedAt[t.videoId] = now;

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

      const next = snapshotFromState({ ...cur, liked, history, playlists, likedAt });
      set(next);
      savePersisted(next);
      return { ok: true, addedPlaylists: newPlaylists.length, addedLiked: newLiked.length };
    } catch {
      return { ok: false, addedPlaylists: 0, addedLiked: 0, error: 'Invalid Wavly backup JSON file.' };
    }
  },

  clearHistory: () => {
    const next = snapshotFromState({ ...get(), history: [] });
    set({ history: [] });
    savePersisted(next);
  },

  patchTrackMetadata: (patches) => {
    if (Object.keys(patches).length === 0) return;
    const applyPatch = (t: Track): Track => {
      const p = patches[t.videoId];
      if (!p || !trackNeedsArtistRepair(t)) return t;
      return {
        ...t,
        title: p.title ?? t.title,
        artists: p.artists,
        album: t.album ?? p.album ?? null,
        durationSec: t.durationSec ?? p.durationSec ?? null,
      };
    };
    const now = Date.now();
    let changed = false;
    const cur = get();
    const liked = cur.liked.map((t) => {
      const next = applyPatch(t);
      if (next !== t) changed = true;
      return next;
    });
    const history = cur.history.map((t) => {
      const next = applyPatch(t);
      if (next !== t) changed = true;
      return next;
    });
    const playlists = cur.playlists.map((pl) => {
      let plChanged = false;
      const tracks = pl.tracks.map((t) => {
        const next = applyPatch(t);
        if (next !== t) plChanged = true;
        return next;
      });
      if (!plChanged) return pl;
      changed = true;
      return { ...pl, tracks, updatedAt: now };
    });
    if (!changed) return;
    const next = snapshotFromState({ ...cur, liked, history, playlists });
    set({ liked, history, playlists });
    savePersisted(next);
  },

  clearAll: () => {
    const empty: PersistedLibrary = {
      liked: [],
      history: [],
      playlists: [],
      likedAt: {},
      unlikedAt: {},
      deletedPlaylistIds: {},
    };
    set(empty);
    savePersisted(empty);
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

    // Track ONLY genuine played Playlists & Albums for Home Quick Access (never single songs).
    const source = state.queue[state.index]?.source;
    if (source?.id && (source.type === 'playlist' || source.type === 'album')) {
      const localPl =
        source.type === 'playlist'
          ? useLocalLibrary.getState().playlists.find((p) => p.id === source.id)
          : undefined;
      if (localPl) {
        useRecentContexts.getState().record({
          kind: 'playlist',
          id: localPl.id,
          title: localPl.name,
          subtitle: `Playlist · ${localPl.tracks.length} songs`,
          href: `/library/playlist/${encodeURIComponent(localPl.id)}`,
          artworkUrl: localPl.coverImage || localPl.tracks[0]?.thumbnail || np.artworkUrl || null,
        });
      } else if (source.type === 'playlist') {
        useRecentContexts.getState().record({
          kind: 'playlist',
          id: source.id,
          title: source.title || 'Playlist',
          subtitle: 'Playlist',
          href: `/playlist/${encodeURIComponent(source.id)}`,
          artworkUrl: np.artworkUrl || track.thumbnail || null,
        });
      } else {
        const artistText = np.artist || track.artists.map((a) => a.name).join(', ');
        useRecentContexts.getState().record({
          kind: 'album',
          id: source.id,
          title: source.title || track.album?.name || 'Album',
          subtitle: artistText ? `Album · ${artistText}` : 'Album',
          href: `/album/${encodeURIComponent(source.id)}`,
          artworkUrl: np.artworkUrl || track.thumbnail || null,
        });
      }
    }
  });
}
