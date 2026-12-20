import { isDesktopApp } from '@/lib/platform';
import { usePlayer } from '@/state/player';

const STORAGE_KEY = 'wavly:listening-stats:v1';
const SAMPLE_INTERVAL_MS = 5_000;
const MAX_STEP_MS = 15_000;
const PLAY_FLOOR_MS = 30_000;
const PLAY_CEILING_MS = 240_000;
const FLUSH_EVERY_TICKS = 24; // Every ~2 minutes of active playback (plus immediate on pause/track-change)
const MAX_TRACKS_PER_MONTH = 350;
const MAX_NAMES_PER_MONTH = 250;
const KEEP_MONTHS = 24;

export interface DayStats {
  ms: number;
  plays: number;
}

export interface TrackListeningEntry {
  id: string;
  title: string;
  artist: string;
  album: string | null;
  albumId: string | null;
  artistId: string | null;
  art: string | null;
  ms: number;
  plays: number;
  last: number;
  days: Record<string, DayStats>;
}

export interface NameListeningEntry {
  name: string;
  sub: string | null;
  art: string | null;
  id: string | null;
  ms: number;
  plays: number;
  key: string | null;
  days: Record<string, DayStats>;
}

/**
 * Mirrors Android's `com.wavly.music.data.stats.StoredBucket` JSON schema 1:1
 * so Desktop & Web listening automatically feeds into Mobile Replay / Playtime via `PeerListening`.
 */
export interface StoredListeningBucket {
  version: number;
  month: string; // YYYY-MM
  tracks: TrackListeningEntry[];
  artists: NameListeningEntry[];
  albums: NameListeningEntry[];
  hours: number[]; // length 24
  days: Record<string, number>; // "1".."31" -> ms
  trackDays: Record<string, DayStats>; // "YYYY-MM-DD" -> DayStats
  artistDays: Record<string, DayStats>;
  albumDays: Record<string, DayStats>;
}

export interface CloudListeningPeer {
  deviceId: string;
  name: string;
  updatedAt: number;
  months: Record<string, StoredListeningBucket>;
}

interface PersistedStats {
  deviceId: string;
  name: string;
  updatedAt: number;
  months: Record<string, StoredListeningBucket>;
  remotePeers: Record<string, CloudListeningPeer>;
}

function generateDeviceId(): string {
  const prefix = isDesktopApp() ? 'desktop' : 'web';
  const rand = Math.random().toString(36).slice(2, 8) + Date.now().toString(36).slice(-4);
  return `${prefix}_${rand.replace(/[^a-z0-9]/gi, '')}`;
}

function defaultDeviceName(): string {
  return isDesktopApp() ? 'Wavly Desktop' : 'Wavly Web';
}

function primaryArtist(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const split = trimmed.split(/\s*(?:,|&|feat\.?|ft\.?|featuring|×|x)\s*/i)[0]?.trim();
  return split && split.length > 0 ? split : trimmed;
}

function pad2(n: number): string {
  return n < 10 ? `0${n}` : `${n}`;
}

function emptyBucket(month: string): StoredListeningBucket {
  return {
    version: 1,
    month,
    tracks: [],
    artists: [],
    albums: [],
    hours: Array.from({ length: 24 }, () => 0),
    days: {},
    trackDays: {},
    artistDays: {},
    albumDays: {},
  };
}

function bucketTotalMs(b: StoredListeningBucket | undefined): number {
  if (!b) return 0;
  let total = 0;
  if (Array.isArray(b.hours)) {
    for (const h of b.hours) total += Number(h) || 0;
  }
  if (total > 0) return total;
  if (Array.isArray(b.tracks)) {
    for (const t of b.tracks) total += Number(t.ms) || 0;
  }
  return total;
}

function sanitizeBucket(month: string, raw: unknown): StoredListeningBucket | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const obj = raw as Partial<StoredListeningBucket>;
  const hours = Array.isArray(obj.hours) && obj.hours.length === 24
    ? obj.hours.map((v) => (typeof v === 'number' && Number.isFinite(v) && v >= 0 ? Math.round(v) : 0))
    : Array.from({ length: 24 }, () => 0);

  const days: Record<string, number> = {};
  if (obj.days && typeof obj.days === 'object') {
    for (const [k, v] of Object.entries(obj.days)) {
      if (typeof v === 'number' && Number.isFinite(v) && v > 0) days[k] = Math.round(v);
    }
  }

  return {
    version: typeof obj.version === 'number' ? obj.version : 1,
    month: typeof obj.month === 'string' && /^\d{4}-\d{2}$/.test(obj.month) ? obj.month : month,
    tracks: Array.isArray(obj.tracks) ? obj.tracks : [],
    artists: Array.isArray(obj.artists) ? obj.artists : [],
    albums: Array.isArray(obj.albums) ? obj.albums : [],
    hours,
    days,
    trackDays: obj.trackDays && typeof obj.trackDays === 'object' ? obj.trackDays : {},
    artistDays: obj.artistDays && typeof obj.artistDays === 'object' ? obj.artistDays : {},
    albumDays: obj.albumDays && typeof obj.albumDays === 'object' ? obj.albumDays : {},
  };
}

export function sanitizeListeningPeers(raw: unknown): Record<string, CloudListeningPeer> {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {};
  const out: Record<string, CloudListeningPeer> = {};
  for (const [peerId, val] of Object.entries(raw as Record<string, unknown>)) {
    if (!peerId || !/^[a-zA-Z0-9_-]{3,64}$/.test(peerId)) continue;
    if (!val || typeof val !== 'object' || Array.isArray(val)) continue;
    const p = val as Partial<CloudListeningPeer>;
    const months: Record<string, StoredListeningBucket> = {};
    if (p.months && typeof p.months === 'object' && !Array.isArray(p.months)) {
      for (const [mKey, bVal] of Object.entries(p.months as Record<string, unknown>)) {
        if (!/^\d{4}-\d{2}$/.test(mKey)) continue;
        const clean = sanitizeBucket(mKey, bVal);
        if (clean && bucketTotalMs(clean) > 0) months[mKey] = clean;
      }
    }
    if (Object.keys(months).length === 0) continue;
    out[peerId] = {
      deviceId: peerId,
      name: typeof p.name === 'string' && p.name.trim() ? p.name.trim().slice(0, 48) : peerId,
      updatedAt: typeof p.updatedAt === 'number' && Number.isFinite(p.updatedAt) ? p.updatedAt : Date.now(),
      months,
    };
  }
  return out;
}

function loadState(): PersistedStats {
  try {
    if (typeof localStorage === 'undefined') {
      return { deviceId: generateDeviceId(), name: defaultDeviceName(), updatedAt: 0, months: {}, remotePeers: {} };
    }
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      const fresh: PersistedStats = {
        deviceId: generateDeviceId(),
        name: defaultDeviceName(),
        updatedAt: 0,
        months: {},
        remotePeers: {},
      };
      localStorage.setItem(STORAGE_KEY, JSON.stringify(fresh));
      return fresh;
    }
    const parsed = JSON.parse(raw) as Partial<PersistedStats>;
    const deviceId =
      typeof parsed.deviceId === 'string' && /^[a-zA-Z0-9_-]{3,64}$/.test(parsed.deviceId)
        ? parsed.deviceId
        : generateDeviceId();
    const months: Record<string, StoredListeningBucket> = {};
    if (parsed.months && typeof parsed.months === 'object') {
      for (const [k, v] of Object.entries(parsed.months)) {
        if (!/^\d{4}-\d{2}$/.test(k)) continue;
        const clean = sanitizeBucket(k, v);
        if (clean) months[k] = clean;
      }
    }
    return {
      deviceId,
      name: typeof parsed.name === 'string' && parsed.name.trim() ? parsed.name : defaultDeviceName(),
      updatedAt: typeof parsed.updatedAt === 'number' ? parsed.updatedAt : 0,
      months,
      remotePeers: sanitizeListeningPeers(parsed.remotePeers),
    };
  } catch {
    return { deviceId: generateDeviceId(), name: defaultDeviceName(), updatedAt: 0, months: {}, remotePeers: {} };
  }
}

let state: PersistedStats = loadState();
let dirty = false;

function persistState() {
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    }
  } catch {
    // Ignore quota errors
  }
}

function pruneMonths() {
  const keys = Object.keys(state.months).sort();
  if (keys.length > KEEP_MONTHS) {
    for (const k of keys.slice(0, keys.length - KEEP_MONTHS)) {
      delete state.months[k];
    }
  }
  for (const b of Object.values(state.months)) {
    if (b.tracks.length > MAX_TRACKS_PER_MONTH) {
      b.tracks.sort((a, c) => c.ms - a.ms);
      b.tracks.length = MAX_TRACKS_PER_MONTH;
    }
    if (b.artists.length > MAX_NAMES_PER_MONTH) {
      b.artists.sort((a, c) => c.ms - a.ms);
      b.artists.length = MAX_NAMES_PER_MONTH;
    }
    if (b.albums.length > MAX_NAMES_PER_MONTH) {
      b.albums.sort((a, c) => c.ms - a.ms);
      b.albums.length = MAX_NAMES_PER_MONTH;
    }
  }
}

function addDayStat(map: Record<string, DayStats>, dayKey: string, ms: number, countsAsPlay: boolean) {
  const cur = map[dayKey] ?? { ms: 0, plays: 0 };
  cur.ms += ms;
  if (countsAsPlay) cur.plays += 1;
  map[dayKey] = cur;
}

export function recordListeningSample(
  track: {
    videoId: string;
    title: string;
    artist: string;
    artistId?: string | null;
    albumName?: string | null;
    albumId?: string | null;
    artworkUrl?: string | null;
  },
  playedMs: number,
  countsAsPlay: boolean,
  nowMs = Date.now(),
) {
  if (!track.videoId || (playedMs <= 0 && !countsAsPlay)) return;
  const dt = new Date(nowMs);
  const year = dt.getFullYear();
  const monthNum = dt.getMonth() + 1;
  const dayNum = dt.getDate();
  const hour = dt.getHours();
  const monthKey = `${year}-${pad2(monthNum)}`;
  const dayKey = `${monthKey}-${pad2(dayNum)}`;

  const bucket = state.months[monthKey] ?? emptyBucket(monthKey);
  state.months[monthKey] = bucket;

  // 1. Track entry
  let tEntry = bucket.tracks.find((t) => t.id === track.videoId);
  if (!tEntry) {
    tEntry = {
      id: track.videoId,
      title: track.title,
      artist: track.artist,
      album: track.albumName ?? null,
      albumId: track.albumId ?? null,
      artistId: track.artistId ?? null,
      art: track.artworkUrl ?? null,
      ms: 0,
      plays: 0,
      last: nowMs,
      days: {},
    };
    bucket.tracks.push(tEntry);
  }
  tEntry.ms += playedMs;
  tEntry.last = nowMs;
  if (!tEntry.album && track.albumName) tEntry.album = track.albumName;
  if (!tEntry.albumId && track.albumId) tEntry.albumId = track.albumId;
  if (!tEntry.artistId && track.artistId) tEntry.artistId = track.artistId;
  if (!tEntry.art && track.artworkUrl) tEntry.art = track.artworkUrl;
  if (countsAsPlay) tEntry.plays += 1;
  addDayStat(tEntry.days, dayKey, playedMs, countsAsPlay);
  addDayStat(bucket.trackDays, dayKey, playedMs, countsAsPlay);

  // 2. Lead artist entry
  const lead = primaryArtist(track.artist);
  if (lead) {
    const key = lead.toLowerCase();
    let aEntry = bucket.artists.find((a) => (a.key ?? a.name.toLowerCase()) === key);
    if (!aEntry) {
      aEntry = {
        name: lead,
        sub: null,
        art: track.artworkUrl ?? null,
        id: track.artistId ?? null,
        ms: 0,
        plays: 0,
        key,
        days: {},
      };
      bucket.artists.push(aEntry);
    }
    aEntry.ms += playedMs;
    if (countsAsPlay) aEntry.plays += 1;
    if (!aEntry.id && track.artistId) aEntry.id = track.artistId;
    if (!aEntry.art && track.artworkUrl) aEntry.art = track.artworkUrl;
    addDayStat(aEntry.days, dayKey, playedMs, countsAsPlay);
    addDayStat(bucket.artistDays, dayKey, playedMs, countsAsPlay);
  }

  // 3. Album entry
  const albumName = track.albumName?.trim();
  if (albumName) {
    const albKey = track.albumId || `${albumName.toLowerCase()}\u001f${track.artist.toLowerCase()}`;
    let albEntry = bucket.albums.find(
      (a) => (a.id && track.albumId && a.id === track.albumId) || a.key === albKey || a.name.toLowerCase() === albumName.toLowerCase(),
    );
    if (!albEntry) {
      albEntry = {
        name: albumName,
        sub: track.artist || null,
        art: track.artworkUrl ?? null,
        id: track.albumId ?? null,
        ms: 0,
        plays: 0,
        key: albKey,
        days: {},
      };
      bucket.albums.push(albEntry);
    }
    albEntry.ms += playedMs;
    if (countsAsPlay) albEntry.plays += 1;
    if (!albEntry.id && track.albumId) albEntry.id = track.albumId;
    if (!albEntry.art && track.artworkUrl) albEntry.art = track.artworkUrl;
    addDayStat(albEntry.days, dayKey, playedMs, countsAsPlay);
    addDayStat(bucket.albumDays, dayKey, playedMs, countsAsPlay);
  }

  // 4. Hour & Day totals
  bucket.hours[hour] = (bucket.hours[hour] ?? 0) + playedMs;
  const dayKeyNum = String(dayNum);
  bucket.days[dayKeyNum] = (bucket.days[dayKeyNum] ?? 0) + playedMs;

  state.updatedAt = nowMs;
  dirty = true;
}

/**
 * Merges remote peer listening buckets pulled from Supabase `user_libraries.data.listeningPeers`.
 * Never overwrites another device's peer key, and keeps the higher-total copy for this device if restored.
 */
export function mergeRemoteListeningPeers(remoteRaw?: Record<string, CloudListeningPeer>) {
  const remote = sanitizeListeningPeers(remoteRaw);
  let changed = false;
  for (const [peerId, peer] of Object.entries(remote)) {
    if (peerId === state.deviceId) {
      for (const [mKey, remoteBucket] of Object.entries(peer.months)) {
        const localBucket = state.months[mKey];
        if (!localBucket || bucketTotalMs(remoteBucket) > bucketTotalMs(localBucket)) {
          state.months[mKey] = remoteBucket;
          changed = true;
        }
      }
      if (peer.updatedAt > state.updatedAt) state.updatedAt = peer.updatedAt;
      continue;
    }
    const existing = state.remotePeers[peerId];
    if (!existing || peer.updatedAt >= existing.updatedAt) {
      state.remotePeers[peerId] = peer;
      changed = true;
    }
  }
  if (changed) {
    pruneMonths();
    persistState();
  }
}

/** Complete `listeningPeers` map ready to include in Supabase `user_libraries.data` pushes. */
export function getCloudListeningPeersSnapshot(): Record<string, CloudListeningPeer> {
  const out: Record<string, CloudListeningPeer> = { ...state.remotePeers };
  const nonEmptyMonths: Record<string, StoredListeningBucket> = {};
  for (const [k, b] of Object.entries(state.months)) {
    if (bucketTotalMs(b) > 0) nonEmptyMonths[k] = b;
  }
  if (Object.keys(nonEmptyMonths).length > 0) {
    out[state.deviceId] = {
      deviceId: state.deviceId,
      name: state.name,
      updatedAt: state.updatedAt || Date.now(),
      months: nonEmptyMonths,
    };
  }
  return out;
}

export function hasLocalListeningData(): boolean {
  return Object.values(state.months).some((b) => bucketTotalMs(b) > 0);
}

export type ReplayPeriod = 'week' | 'month' | 'year' | 'all';

export interface ReplaySong {
  id: string;
  title: string;
  artist: string;
  album: string | null;
  albumId: string | null;
  artistId: string | null;
  art: string | null;
  ms: number;
  plays: number;
}

export interface ReplayArtist {
  name: string;
  art: string | null;
  id: string | null;
  ms: number;
  plays: number;
}

export interface ReplaySummary {
  period: ReplayPeriod;
  hasData: boolean;
  totalMs: number;
  totalPlays: number;
  desktopMs: number;
  mobileMs: number;
  deviceCount: number;
  hours: number[];
  peakHour: number | null;
  topArtist: ReplayArtist | null;
  topSongs: ReplaySong[];
}

function getLast7DayKeys(nowMs: number): Set<string> {
  const keys = new Set<string>();
  const dt = new Date(nowMs);
  for (let i = 0; i < 7; i++) {
    const d = new Date(dt.getFullYear(), dt.getMonth(), dt.getDate() - i);
    keys.add(`${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`);
  }
  return keys;
}

function isMobilePeer(deviceId: string, name: string): boolean {
  const sig = `${deviceId} ${name}`.toLowerCase();
  return !(sig.includes('desktop') || sig.includes('web') || sig.includes('win') || sig.includes('mac') || sig.includes('linux'));
}

/**
 * Computes real cross-device Replay stats by merging this device's buckets with
 * all remote peers pulled from Supabase (Android / other Desktop / Web).
 */
export function computeReplaySummary(period: ReplayPeriod, nowMs = Date.now()): ReplaySummary {
  const dt = new Date(nowMs);
  const currentMonth = `${dt.getFullYear()}-${pad2(dt.getMonth() + 1)}`;
  const currentYear = String(dt.getFullYear());
  const weekDays = period === 'week' ? getLast7DayKeys(nowMs) : null;
  const weekMonths = weekDays ? new Set([...weekDays].map((d) => d.slice(0, 7))) : null;

  const hours = Array.from({ length: 24 }, () => 0);
  const songs = new Map<string, ReplaySong>();
  const artists = new Map<string, ReplayArtist>();
  let totalMs = 0;
  let totalPlays = 0;
  let desktopMs = 0;
  let mobileMs = 0;
  const activeDevices = new Set<string>();

  const peers = getCloudListeningPeersSnapshot();
  for (const peer of Object.values(peers)) {
    const mobile = isMobilePeer(peer.deviceId, peer.name);
    let peerHadData = false;

    for (const [mKey, bucket] of Object.entries(peer.months)) {
      if (period === 'month' && mKey !== currentMonth) continue;
      if (period === 'year' && !mKey.startsWith(`${currentYear}-`)) continue;
      if (period === 'week' && weekMonths && !weekMonths.has(mKey)) continue;

      let bucketMs = 0;
      if (period !== 'week') {
        if (Array.isArray(bucket.hours)) {
          for (let h = 0; h < 24; h++) {
            const val = Number(bucket.hours[h]) || 0;
            hours[h] = (hours[h] ?? 0) + val;
            bucketMs += val;
          }
        }
      }

      for (const tr of bucket.tracks) {
        let ms = 0;
        let plays = 0;
        if (period === 'week' && weekDays) {
          for (const [dKey, dStat] of Object.entries(tr.days ?? {})) {
            if (!weekDays.has(dKey)) continue;
            ms += Number(dStat.ms) || 0;
            plays += Number(dStat.plays) || 0;
          }
        } else {
          ms = Number(tr.ms) || 0;
          plays = Number(tr.plays) || 0;
        }
        if (ms <= 0 && plays <= 0) continue;
        if (period === 'week') bucketMs += ms;
        totalPlays += plays;
        const prev = songs.get(tr.id);
        if (prev) {
          prev.ms += ms;
          prev.plays += plays;
          if (!prev.art && tr.art) prev.art = tr.art;
          if (!prev.album && tr.album) prev.album = tr.album;
          if (!prev.albumId && tr.albumId) prev.albumId = tr.albumId;
          if (!prev.artistId && tr.artistId) prev.artistId = tr.artistId;
        } else {
          songs.set(tr.id, {
            id: tr.id,
            title: tr.title,
            artist: tr.artist,
            album: tr.album ?? null,
            albumId: tr.albumId ?? null,
            artistId: tr.artistId ?? null,
            art: tr.art ?? null,
            ms,
            plays,
          });
        }
      }

      for (const ar of bucket.artists) {
        let ms = 0;
        let plays = 0;
        if (period === 'week' && weekDays) {
          for (const [dKey, dStat] of Object.entries(ar.days ?? {})) {
            if (!weekDays.has(dKey)) continue;
            ms += Number(dStat.ms) || 0;
            plays += Number(dStat.plays) || 0;
          }
        } else {
          ms = Number(ar.ms) || 0;
          plays = Number(ar.plays) || 0;
        }
        if (ms <= 0 && plays <= 0) continue;
        const key = (ar.key ?? ar.name).toLowerCase();
        const prev = artists.get(key);
        if (prev) {
          prev.ms += ms;
          prev.plays += plays;
          if (!prev.art && ar.art) prev.art = ar.art;
          if (!prev.id && ar.id) prev.id = ar.id;
        } else {
          artists.set(key, { name: ar.name, art: ar.art ?? null, id: ar.id ?? null, ms, plays });
        }
      }

      if (bucketMs > 0) {
        peerHadData = true;
        totalMs += bucketMs;
        if (mobile) mobileMs += bucketMs;
        else desktopMs += bucketMs;
      }
    }

    if (peerHadData) activeDevices.add(peer.deviceId);
  }

  // Fallback: if track entries accumulated ms without hours populated
  const songMsSum = [...songs.values()].reduce((acc, s) => acc + s.ms, 0);
  if (totalMs === 0 && songMsSum > 0) totalMs = songMsSum;

  let peakHour: number | null = null;
  let peakVal = 0;
  for (let h = 0; h < 24; h++) {
    const v = hours[h] ?? 0;
    if (v > peakVal) {
      peakVal = v;
      peakHour = h;
    }
  }

  const topSongs = [...songs.values()].sort((a, b) => b.ms - a.ms || b.plays - a.plays).slice(0, 10);
  const topArtist = [...artists.values()].sort((a, b) => b.ms - a.ms || b.plays - a.plays)[0] ?? null;

  return {
    period,
    hasData: totalMs > 0 || totalPlays > 0,
    totalMs,
    totalPlays,
    desktopMs,
    mobileMs,
    deviceCount: activeDevices.size,
    hours,
    peakHour,
    topArtist,
    topSongs,
  };
}

/**
 * Starts wall-clock listening playtime sampling for Desktop & Web (identical semantics to
 * Android's `ListeningRecorder.kt`) and invokes `onFlushNeeded` to sync playtime to Supabase.
 */
export function startDesktopListeningTracker(onFlushNeeded: () => void): () => void {
  let currentId: string | null = null;
  let lastSampleAt = 0;
  let playedThisTrack = 0;
  let playCounted = false;
  let ticksSinceFlush = 0;

  const flush = (pushToCloud: boolean) => {
    if (!dirty) return;
    dirty = false;
    pruneMonths();
    persistState();
    if (pushToCloud) onFlushNeeded();
  };

  const sample = () => {
    const p = usePlayer.getState();
    const np = p.nowPlaying;
    const isPlaying = p.status === 'playing' && np && np.videoId;
    if (!isPlaying) {
      if (currentId !== null) {
        currentId = null;
        playedThisTrack = 0;
        playCounted = false;
        ticksSinceFlush = 0;
        flush(true);
      }
      return;
    }

    const now = Date.now();
    if (np.videoId !== currentId) {
      if (currentId !== null) flush(true);
      currentId = np.videoId;
      lastSampleAt = now;
      playedThisTrack = 0;
      playCounted = false;
      ticksSinceFlush = 0;
      return;
    }

    const step = Math.max(0, Math.min(MAX_STEP_MS, now - lastSampleAt));
    lastSampleAt = now;
    if (step <= 0) return;

    playedThisTrack += step;
    const entry = p.queue[p.index]?.track;
    const durationMs = (np.durationSec || entry?.durationSec || 0) * 1000;
    const threshold =
      durationMs > 0
        ? Math.max(PLAY_FLOOR_MS, Math.min(durationMs / 2, PLAY_CEILING_MS))
        : PLAY_FLOOR_MS;
    const counts = !playCounted && playedThisTrack >= threshold;
    if (counts) playCounted = true;

    recordListeningSample(
      {
        videoId: np.videoId,
        title: np.title,
        artist: np.artist || entry?.artists.map((a) => a.name).join(', ') || '',
        artistId: entry?.artists[0]?.id ?? null,
        albumName: entry?.album?.name ?? null,
        albumId: entry?.album?.id ?? null,
        artworkUrl: np.artworkUrl ?? entry?.thumbnail ?? null,
      },
      step,
      counts,
      now,
    );

    if (++ticksSinceFlush >= FLUSH_EVERY_TICKS) {
      ticksSinceFlush = 0;
      flush(true);
    } else {
      persistState();
    }
  };

  const timer = window.setInterval(sample, SAMPLE_INTERVAL_MS);
  const unsub = usePlayer.subscribe(() => {
    const p = usePlayer.getState();
    const np = p.nowPlaying;
    if (p.status === 'playing' && np?.videoId && np.videoId !== currentId) {
      if (currentId !== null) flush(true);
      currentId = np.videoId;
      lastSampleAt = Date.now();
      playedThisTrack = 0;
      playCounted = false;
      ticksSinceFlush = 0;
    } else if (p.status !== 'playing' && currentId !== null) {
      // Credit final partial segment before stopping/pausing
      sample();
      currentId = null;
      playedThisTrack = 0;
      playCounted = false;
      ticksSinceFlush = 0;
      flush(true);
    }
  });

  const onHide = () => {
    if (document.visibilityState === 'hidden') flush(true);
  };
  const onPageHide = () => flush(true);
  document.addEventListener('visibilitychange', onHide);
  window.addEventListener('pagehide', onPageHide);

  return () => {
    window.clearInterval(timer);
    unsub();
    document.removeEventListener('visibilitychange', onHide);
    window.removeEventListener('pagehide', onPageHide);
    flush(true);
  };
}
