import { openDB, type DBSchema, type IDBPDatabase } from 'idb';
import { create } from 'zustand';
import type { Track } from '@/data/music/types';
import { isProxyableHost, shouldUseDirectProxy, toProxyUrl } from '@/lib/directProxy';
import { botguard } from '@/playback/youtube/botguard';
import { getInnertube } from '@/playback/youtube/innertube';
import { resolvePlayer, usesWebPo } from '@/playback/youtube/resolver';

export interface OfflineTrackMeta {
  videoId: string;
  track: Track;
  mimeType: string;
  sizeBytes: number;
  downloadedAt: number;
}

interface OfflineAudioRecord {
  videoId: string;
  blob: Blob;
  mimeType: string;
}

interface WavlyOfflineSchema extends DBSchema {
  tracks: {
    key: string;
    value: OfflineTrackMeta;
  };
  audio: {
    key: string;
    value: OfflineAudioRecord;
  };
}

const DB_NAME = 'wavly-offline-v1';
let dbPromise: Promise<IDBPDatabase<WavlyOfflineSchema>> | null = null;

function getDb(): Promise<IDBPDatabase<WavlyOfflineSchema>> {
  dbPromise ??= openDB<WavlyOfflineSchema>(DB_NAME, 1, {
    upgrade(db) {
      if (!db.objectStoreNames.contains('tracks')) {
        db.createObjectStore('tracks', { keyPath: 'videoId' });
      }
      if (!db.objectStoreNames.contains('audio')) {
        db.createObjectStore('audio', { keyPath: 'videoId' });
      }
    },
  });
  return dbPromise;
}

/** Reads an offline audio blob from IndexedDB on demand (keeps idle RAM near zero). */
export async function getOfflineAudio(
  videoId: string,
): Promise<{ blob: Blob; mimeType: string; meta: OfflineTrackMeta } | null> {
  try {
    const db = await getDb();
    const [audioRec, meta] = await Promise.all([db.get('audio', videoId), db.get('tracks', videoId)]);
    if (!audioRec?.blob || !meta) return null;
    return { blob: audioRec.blob, mimeType: audioRec.mimeType || meta.mimeType, meta };
  } catch {
    return null;
  }
}

async function resolveDownloadUrl(videoId: string): Promise<{ url: string; mimeType: string }> {
  const yt = await getInnertube();
  const resolved = await resolvePlayer(yt, videoId);
  const formats = (resolved.info.streaming_data?.adaptive_formats ?? []).filter(
    (f) => f.has_audio && !f.has_video && (f.url || f.signature_cipher || f.cipher),
  );
  if (!formats.length) {
    throw new Error('No downloadable direct audio stream available for this track.');
  }

  // Prefer Opus/WebM or M4A/AAC at clean high quality (~128–160kbps).
  const opusSupported =
    typeof Audio !== 'undefined' && new Audio().canPlayType('audio/webm; codecs="opus"') !== '';
  const sorted = [...formats].sort((a, b) => {
    const aPref = opusSupported ? (a.mime_type?.includes('webm') ? 1 : 0) : a.mime_type?.includes('mp4') ? 1 : 0;
    const bPref = opusSupported ? (b.mime_type?.includes('webm') ? 1 : 0) : b.mime_type?.includes('mp4') ? 1 : 0;
    if (aPref !== bPref) return bPref - aPref;
    return (b.bitrate ?? 0) - (a.bitrate ?? 0);
  });

  const chosen = sorted[0]!;
  let rawUrl = await chosen.decipher(resolved.yt.session.player);
  if (usesWebPo(resolved.client)) {
    const pot = await botguard.mint(videoId).catch(() => undefined);
    if (pot) {
      const parsed = new URL(rawUrl);
      parsed.searchParams.set('pot', pot);
      rawUrl = parsed.toString();
    }
  }
  const mimeType = (chosen.mime_type || 'audio/webm').split(';')[0]!.trim();
  return { url: rawUrl, mimeType };
}

interface OfflineLibraryState {
  ready: boolean;
  items: OfflineTrackMeta[];
  /** videoId -> 0..100 download progress percentage */
  downloading: Record<string, number>;
  /** videoId -> last error message */
  errors: Record<string, string>;
  init: () => Promise<void>;
  isDownloaded: (videoId: string) => boolean;
  downloadTrack: (track: Track) => Promise<void>;
  removeDownload: (videoId: string) => Promise<void>;
  clearAllDownloads: () => Promise<void>;
}

let initialized = false;

export const useOfflineLibrary = create<OfflineLibraryState>()((set, get) => ({
  ready: false,
  items: [],
  downloading: {},
  errors: {},

  init: async () => {
    if (initialized) return;
    initialized = true;
    try {
      const db = await getDb();
      const all = await db.getAll('tracks');
      all.sort((a, b) => b.downloadedAt - a.downloadedAt);
      set({ items: all, ready: true });
    } catch {
      set({ ready: true });
    }
  },

  isDownloaded: (videoId) => get().items.some((item) => item.videoId === videoId),

  downloadTrack: async (track) => {
    const { videoId } = track;
    if (!videoId) return;
    if (get().downloading[videoId] !== undefined) return;
    if (get().items.some((item) => item.videoId === videoId)) return;

    set((s) => {
      const nextErr = { ...s.errors };
      delete nextErr[videoId];
      return {
        downloading: { ...s.downloading, [videoId]: 5 },
        errors: nextErr,
      };
    });

    try {
      const { url, mimeType } = await resolveDownloadUrl(videoId);
      set((s) => ({ downloading: { ...s.downloading, [videoId]: 15 } }));

      let fetchUrl = url;
      try {
        const parsed = new URL(url);
        if (shouldUseDirectProxy() && isProxyableHost(parsed.hostname)) {
          fetchUrl = toProxyUrl(url);
        }
      } catch {
        // Use raw URL as-is.
      }

      const response = await fetch(fetchUrl);
      if (!response.ok) {
        throw new Error(`Download failed (HTTP ${response.status})`);
      }

      const total = Number(response.headers.get('content-length') || 0);
      const chunks: BlobPart[] = [];
      let received = 0;

      if (response.body) {
        const reader = response.body.getReader();
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          if (value) {
            chunks.push(value);
            received += value.byteLength;
            if (total > 0) {
              const pct = Math.min(98, Math.max(15, Math.round(15 + (received / total) * 83)));
              set((s) => ({ downloading: { ...s.downloading, [videoId]: pct } }));
            }
          }
        }
      } else {
        const buf = await response.arrayBuffer();
        chunks.push(buf);
        received = buf.byteLength;
      }

      const blob = new Blob(chunks, { type: mimeType });
      if (blob.size < 4096) {
        throw new Error('Downloaded audio was empty.');
      }

      const meta: OfflineTrackMeta = {
        videoId,
        track,
        mimeType,
        sizeBytes: blob.size,
        downloadedAt: Date.now(),
      };

      const db = await getDb();
      const tx = db.transaction(['audio', 'tracks'], 'readwrite');
      await Promise.all([
        tx.objectStore('audio').put({ videoId, blob, mimeType }),
        tx.objectStore('tracks').put(meta),
        tx.done,
      ]);

      set((s) => {
        const nextDown = { ...s.downloading };
        delete nextDown[videoId];
        return {
          items: [meta, ...s.items.filter((i) => i.videoId !== videoId)],
          downloading: nextDown,
        };
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Download failed';
      set((s) => {
        const nextDown = { ...s.downloading };
        delete nextDown[videoId];
        return {
          downloading: nextDown,
          errors: { ...s.errors, [videoId]: msg },
        };
      });
    }
  },

  removeDownload: async (videoId) => {
    try {
      const db = await getDb();
      const tx = db.transaction(['audio', 'tracks'], 'readwrite');
      await Promise.all([tx.objectStore('audio').delete(videoId), tx.objectStore('tracks').delete(videoId), tx.done]);
    } catch {
      // Ignore delete errors.
    }
    set((s) => ({ items: s.items.filter((i) => i.videoId !== videoId) }));
  },

  clearAllDownloads: async () => {
    try {
      const db = await getDb();
      const tx = db.transaction(['audio', 'tracks'], 'readwrite');
      await Promise.all([tx.objectStore('audio').clear(), tx.objectStore('tracks').clear(), tx.done]);
    } catch {
      // Ignore clear errors.
    }
    set({ items: [] });
  },
}));

/** Loads offline metadata index once on app start (lightweight, audio blobs stay on disk until played). */
export function startOfflineLibraryInit(): () => void {
  void useOfflineLibrary.getState().init();
  return () => {};
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
