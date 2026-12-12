import { best } from '@/data/match/trackMatcher';
import { fetchPlaylist, searchSongs } from '@/data/music/api';
import type { Track } from '@/data/music/types';

export type ImportPlatform =
  | 'spotify'
  | 'apple-music'
  | 'deezer'
  | 'youtube-music'
  | 'soundcloud'
  | 'file';

export interface RawImportTrack {
  title: string;
  artist: string;
  album?: string | null;
  durationSec?: number | null;
}

export interface DetectedPlaylistSource {
  platform: ImportPlatform;
  label: string;
  kind: 'playlist' | 'album' | 'set' | 'file';
  id: string;
  url: string;
}

export interface ExtractedPlaylist {
  platform: ImportPlatform;
  title: string;
  description?: string;
  coverImage?: string | null;
  /** Ready-to-play YouTube Music tracks when sourced directly from YouTube/YT Music. */
  directTracks?: Track[];
  /** Raw metadata tracks that need matching against YouTube Music. */
  rawTracks: RawImportTrack[];
}

export interface PlaylistImportResult {
  title: string;
  description?: string;
  coverImage?: string | null;
  platform: ImportPlatform;
  tracks: Track[];
  unmatched: RawImportTrack[];
}

const SPOTIFY_ID = /^[A-Za-z0-9]{22}$/;
const PATHFINDER_HASH = '19ff1327c29e99c208c86d7a9d8f1929cfdf3d3202a0ff4253c821f1901aa94d';

function proxyUrl(target: string): string {
  return `/__wavly_proxy?url=${encodeURIComponent(target)}`;
}

async function proxiedFetch(target: string, init?: RequestInit): Promise<Response> {
  return fetch(proxyUrl(target), init);
}

/** Detects which music platform a pasted playlist or album URL belongs to. */
export function detectPlaylistSource(rawInput: string): DetectedPlaylistSource | null {
  const input = rawInput.trim();
  if (!input) return null;

  if (input.startsWith('spotify:playlist:') || input.startsWith('spotify:album:')) {
    const isAlbum = input.startsWith('spotify:album:');
    const id = input.split(':')[2]?.split('?')[0] ?? '';
    if (SPOTIFY_ID.test(id)) {
      return {
        platform: 'spotify',
        label: 'Spotify',
        kind: isAlbum ? 'album' : 'playlist',
        id,
        url: `https://open.spotify.com/${isAlbum ? 'album' : 'playlist'}/${id}`,
      };
    }
    return null;
  }

  let parsed: URL;
  try {
    parsed = new URL(input);
  } catch {
    return null;
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null;

  const host = parsed.hostname.toLowerCase();
  const segments = parsed.pathname.split('/').filter(Boolean);

  // Spotify
  if (host === 'spotify.com' || host.endsWith('.spotify.com')) {
    const plIdx = segments.indexOf('playlist');
    const plId = plIdx !== -1 ? segments[plIdx + 1] : undefined;
    if (plId && SPOTIFY_ID.test(plId)) {
      return {
        platform: 'spotify',
        label: 'Spotify',
        kind: 'playlist',
        id: plId,
        url: input,
      };
    }
    const albIdx = segments.indexOf('album');
    const albId = albIdx !== -1 ? segments[albIdx + 1] : undefined;
    if (albId && SPOTIFY_ID.test(albId)) {
      return {
        platform: 'spotify',
        label: 'Spotify',
        kind: 'album',
        id: albId,
        url: input,
      };
    }
    return null;
  }

  // YouTube / YouTube Music
  if (host === 'music.youtube.com' || host === 'www.youtube.com' || host === 'youtube.com' || host === 'm.youtube.com') {
    const listId = parsed.searchParams.get('list')?.trim();
    if (listId && /^[A-Za-z0-9_-]{8,}$/.test(listId)) {
      return {
        platform: 'youtube-music',
        label: 'YouTube Music',
        kind: 'playlist',
        id: listId,
        url: input,
      };
    }
    return null;
  }

  // Apple Music
  if (host === 'music.apple.com') {
    const isPlaylist = segments.includes('playlist');
    const isAlbum = segments.includes('album');
    if (isPlaylist || isAlbum) {
      return {
        platform: 'apple-music',
        label: 'Apple Music',
        kind: isPlaylist ? 'playlist' : 'album',
        id: segments[segments.length - 1] || 'apple',
        url: input,
      };
    }
    return null;
  }

  // Deezer
  if (host === 'deezer.com' || host.endsWith('.deezer.com')) {
    const plIdx = segments.indexOf('playlist');
    const plId = plIdx !== -1 ? segments[plIdx + 1] : undefined;
    if (plId && /^\d+$/.test(plId)) {
      return {
        platform: 'deezer',
        label: 'Deezer',
        kind: 'playlist',
        id: plId,
        url: input,
      };
    }
    const albIdx = segments.indexOf('album');
    const albId = albIdx !== -1 ? segments[albIdx + 1] : undefined;
    if (albId && /^\d+$/.test(albId)) {
      return {
        platform: 'deezer',
        label: 'Deezer',
        kind: 'album',
        id: albId,
        url: input,
      };
    }
    return null;
  }

  // SoundCloud sets
  if (host === 'soundcloud.com' || host === 'www.soundcloud.com' || host === 'm.soundcloud.com') {
    if (segments.includes('sets') && segments.length >= 3) {
      return {
        platform: 'soundcloud',
        label: 'SoundCloud',
        kind: 'set',
        id: segments.join('/'),
        url: input,
      };
    }
    return null;
  }

  return null;
}

/** Parses CSV (Exportify/TuneMyMusic/Soundiiz), M3U/M3U8, or plain `Artist - Title` text lists. */
export function parsePlaylistFile(filename: string, content: string): ExtractedPlaylist {
  const cleanName = filename.replace(/\.[^.]+$/, '').replace(/[_-]+/g, ' ').trim() || 'Imported Playlist';
  const ext = filename.split('.').pop()?.toLowerCase() ?? '';
  const lines = content.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n');
  const rawTracks: RawImportTrack[] = [];

  if (ext === 'm3u' || ext === 'm3u8' || lines.some((l) => l.startsWith('#EXTINF:'))) {
    for (const line of lines) {
      const trimmed = line.trim();
      if (!trimmed.startsWith('#EXTINF:')) continue;
      const comma = trimmed.indexOf(',');
      if (comma === -1) continue;
      const meta = trimmed.slice(comma + 1).trim();
      const split = splitArtistTitle(meta);
      if (split) rawTracks.push(split);
    }
  } else if (ext === 'csv') {
    const rows = parseCsv(content);
    const headerRow = rows[0];
    if (rows.length > 1 && headerRow) {
      const header = headerRow.map((h) => h.trim().toLowerCase());
      const titleCol = header.findIndex((h) => ['track name', 'track', 'title', 'song', 'name'].includes(h));
      const artistCol = header.findIndex((h) =>
        ['artist name(s)', 'artist name', 'artists', 'artist', 'author'].includes(h),
      );
      const albumCol = header.findIndex((h) => ['album name', 'album'].includes(h));
      const tIdx = titleCol >= 0 ? titleCol : 0;
      const aIdx = artistCol >= 0 ? artistCol : 1;
      for (let i = 1; i < rows.length; i++) {
        const row = rows[i];
        if (!row) continue;
        const title = (row[tIdx] ?? '').trim();
        const artist = (row[aIdx] ?? '').replace(/;/g, ', ').trim();
        const album = albumCol >= 0 ? (row[albumCol] ?? '').trim() || null : null;
        if (title) rawTracks.push({ title, artist, album });
      }
    }
  } else {
    for (const line of lines) {
      const trimmed = line.trim();
      if (!trimmed || trimmed.startsWith('#')) continue;
      const split = splitArtistTitle(trimmed);
      if (split) rawTracks.push(split);
    }
  }

  return { platform: 'file', title: cleanName, rawTracks };
}

function splitArtistTitle(line: string): RawImportTrack | null {
  const cleaned = line.replace(/^\d+[\.)]\s*/, '').trim();
  if (!cleaned) return null;
  const dash = cleaned.match(/^(.+?)\s+[-–—]\s+(.+)$/);
  if (dash && dash[1] && dash[2]) {
    return { artist: dash[1].trim(), title: dash[2].trim() };
  }
  return { title: cleaned, artist: '' };
}

function parseCsv(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = '';
  let inQuotes = false;

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          cell += '"';
          i++;
        } else {
          inQuotes = false;
        }
      } else {
        cell += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ',') {
      row.push(cell);
      cell = '';
    } else if (ch === '\n' || ch === '\r') {
      if (ch === '\r' && text[i + 1] === '\n') i++;
      row.push(cell);
      if (row.some((c) => c.trim().length > 0)) rows.push(row);
      row = [];
      cell = '';
    } else {
      cell += ch;
    }
  }
  if (cell.length > 0 || row.length > 0) {
    row.push(cell);
    if (row.some((c) => c.trim().length > 0)) rows.push(row);
  }
  return rows;
}

async function fetchSpotifyPublic(source: DetectedPlaylistSource): Promise<ExtractedPlaylist> {
  const embedUrl = `https://open.spotify.com/embed/${source.kind}/${source.id}`;
  const res = await proxiedFetch(embedUrl);
  if (!res.ok) throw new Error(`Spotify returned HTTP ${res.status}. Make sure the playlist is public.`);
  const html = await res.text();
  const match = html.match(/<script id="__NEXT_DATA__" type="application\/json">([\s\S]*?)<\/script>/);
  const nextJson = match?.[1];
  if (!nextJson) throw new Error('Could not read Spotify metadata. Make sure the playlist is public.');

  const root = JSON.parse(nextJson) as Record<string, unknown>;
  const props = (root.props as Record<string, unknown> | undefined)?.pageProps as Record<string, unknown> | undefined;
  const state = props?.state as Record<string, unknown> | undefined;
  const entity =
    ((state?.data as Record<string, unknown> | undefined)?.entity as Record<string, unknown> | undefined) ??
    (props?.entity as Record<string, unknown> | undefined);

  if (!entity) throw new Error('Spotify playlist is private or unavailable.');

  const title = String(entity.name || entity.title || 'Imported Spotify Playlist').trim();
  const coverSources =
    ((entity.coverArt as { sources?: Array<{ url?: string }> } | undefined)?.sources ??
      (entity.visualIdentity as { image?: Array<{ url?: string }> } | undefined)?.image ??
      (entity.images as Array<{ url?: string }> | undefined) ??
      []) as Array<{ url?: string }>;
  const coverImage = coverSources[0]?.url || coverSources[coverSources.length - 1]?.url || null;
  const list = (entity.trackList ?? entity.tracks ?? []) as Array<Record<string, unknown>>;
  const rawTracks: RawImportTrack[] = [];
  for (const item of list) {
    const t = String(item.title || item.name || '').trim();
    if (!t) continue;
    const sub =
      typeof item.subtitle === 'string'
        ? item.subtitle.trim()
        : Array.isArray(item.artists)
          ? (item.artists as Array<{ name?: string }>).map((a) => a.name ?? '').filter(Boolean).join(', ')
          : '';
    const durMs = typeof item.duration === 'number' ? item.duration : 0;
    rawTracks.push({
      title: t,
      artist: sub,
      durationSec: durMs > 0 ? Math.round(durMs / 1000) : null,
    });
  }

  // Paginate past 100 tracks via Spotify embed's anonymous web session token when available.
  if (source.kind === 'playlist' && rawTracks.length >= 100) {
    const token = (
      (state?.settings as Record<string, unknown> | undefined)?.session as Record<string, unknown> | undefined
    )?.accessToken as string | undefined;
    if (token) {
      let offset = rawTracks.length;
      for (let page = 0; page < 15; page++) {
        try {
          const variables = JSON.stringify({
            uri: `spotify:playlist:${source.id}`,
            offset,
            limit: 100,
            enableWatchFeedEntrypoint: false,
          });
          const extensions = JSON.stringify({
            persistedQuery: { version: 1, sha256Hash: PATHFINDER_HASH },
          });
          const pfUrl =
            `https://api-partner.spotify.com/pathfinder/v1/query?operationName=fetchPlaylist` +
            `&variables=${encodeURIComponent(variables)}&extensions=${encodeURIComponent(extensions)}`;
          const pfRes = await proxiedFetch(pfUrl, {
            headers: {
              Authorization: `Bearer ${token}`,
              'App-platform': 'WebPlayer',
              Accept: 'application/json',
            },
          });
          if (!pfRes.ok) break;
          const pfData = (await pfRes.json()) as {
            data?: { playlistV2?: { content?: { totalCount?: number; items?: Array<Record<string, unknown>> } } };
          };
          const content = pfData.data?.playlistV2?.content;
          const items = content?.items ?? [];
          if (items.length === 0) break;
          for (const entry of items) {
            const d = (entry.itemV2 as { data?: Record<string, unknown> } | undefined)?.data;
            const t = String(d?.name ?? '').trim();
            if (!t) continue;
            const artists = ((d?.artists as { items?: Array<{ profile?: { name?: string } }> } | undefined)?.items ?? [])
              .map((a) => a.profile?.name ?? '')
              .filter(Boolean)
              .join(', ');
            rawTracks.push({ title: t, artist: artists });
          }
          offset += items.length;
          if (offset >= (content?.totalCount ?? 0)) break;
        } catch {
          break;
        }
      }
    }
  }

  if (rawTracks.length === 0) throw new Error('No tracks found in this Spotify playlist.');
  return { platform: 'spotify', title, coverImage, rawTracks };
}

async function fetchDeezerPublic(source: DetectedPlaylistSource): Promise<ExtractedPlaylist> {
  const apiUrl = `https://api.deezer.com/${source.kind}/${source.id}`;
  const res = await proxiedFetch(apiUrl);
  if (!res.ok) throw new Error(`Deezer returned HTTP ${res.status}.`);
  const data = (await res.json()) as {
    title?: string;
    error?: { message?: string };
    tracks?: {
      data?: Array<{
        title?: string;
        duration?: number;
        artist?: { name?: string };
        album?: { title?: string };
      }>;
      next?: string;
    };
  };
  if (data.error?.message) throw new Error(`Deezer: ${data.error.message}`);

  const title = (data.title || 'Imported Deezer Playlist').trim();
  const rawTracks: RawImportTrack[] = [];
  const push = (items: NonNullable<typeof data.tracks>['data']) => {
    for (const item of items ?? []) {
      if (!item.title) continue;
      rawTracks.push({
        title: item.title.trim(),
        artist: item.artist?.name?.trim() ?? '',
        album: item.album?.title?.trim() ?? null,
        durationSec: item.duration && item.duration > 0 ? item.duration : null,
      });
    }
  };
  push(data.tracks?.data);

  let nextUrl = data.tracks?.next;
  for (let page = 0; page < 4 && nextUrl; page++) {
    try {
      const nextRes = await proxiedFetch(nextUrl);
      if (!nextRes.ok) break;
      const nextJson = (await nextRes.json()) as {
        data?: NonNullable<typeof data.tracks>['data'];
        next?: string;
      };
      push(nextJson.data);
      nextUrl = nextJson.next;
    } catch {
      break;
    }
  }

  if (rawTracks.length === 0) throw new Error('No tracks found in this Deezer playlist.');
  return { platform: 'deezer', title, rawTracks };
}

async function fetchAppleMusicPublic(source: DetectedPlaylistSource): Promise<ExtractedPlaylist> {
  const res = await proxiedFetch(source.url);
  if (!res.ok) throw new Error(`Apple Music returned HTTP ${res.status}.`);
  const html = await res.text();
  const titleMatch = html.match(/<title>([^<]+)<\/title>/i);
  const title = (titleMatch?.[1] ?? 'Imported Apple Music Playlist')
    .replace(/\u200e|\u200f/g, '')
    .replace(/\s*[-–—]\s*(Playlist|Album)\s*[-–—]\s*Apple Music\s*$/i, '')
    .replace(/\s*on Apple Music\s*$/i, '')
    .trim();

  const rawTracks: RawImportTrack[] = [];
  const seen = new Set<string>();

  const serMatch = html.match(/<script type="application\/json" id="serialized-server-data">([\s\S]*?)<\/script>/);
  const serJson = serMatch?.[1];
  if (serJson) {
    try {
      const parsed = JSON.parse(serJson) as unknown;
      const walk = (node: unknown) => {
        if (!node || typeof node !== 'object') return;
        if (Array.isArray(node)) {
          for (const item of node) walk(item);
          return;
        }
        const obj = node as Record<string, unknown>;
        if (
          typeof obj.title === 'string' &&
          typeof obj.artistName === 'string' &&
          obj.title.trim() &&
          obj.artistName.trim() &&
          (obj.duration !== undefined ||
            obj.trackNumber !== undefined ||
            (obj.contentDescriptor as { kind?: string } | undefined)?.kind === 'song')
        ) {
          const t = obj.title.trim();
          const a = obj.artistName.trim();
          const key = `${t.toLowerCase()}|${a.toLowerCase()}`;
          if (!seen.has(key)) {
            seen.add(key);
            const dur = typeof obj.duration === 'number' ? Math.round(obj.duration / 1000) : null;
            rawTracks.push({ title: t, artist: a, durationSec: dur && dur > 0 ? dur : null });
          }
        }
        for (const value of Object.values(obj)) walk(value);
      };
      walk(parsed);
    } catch {
      // Fall through to JSON-LD check below
    }
  }

  if (rawTracks.length === 0) {
    throw new Error('Could not extract tracks from Apple Music. Make sure the playlist is public.');
  }
  return { platform: 'apple-music', title: title || 'Imported Apple Music Playlist', rawTracks };
}

async function fetchSoundCloudPublic(source: DetectedPlaylistSource): Promise<ExtractedPlaylist> {
  const res = await proxiedFetch(source.url);
  if (!res.ok) throw new Error(`SoundCloud returned HTTP ${res.status}.`);
  const html = await res.text();
  const hydMatch = html.match(/window\.__sc_hydration\s*=\s*(\[[\s\S]*?\]);\s*<\/script>/);
  const hydJson = hydMatch?.[1];
  if (!hydJson) throw new Error('Could not parse SoundCloud playlist metadata.');

  const hyd = JSON.parse(hydJson) as Array<{ hydratable?: string; data?: Record<string, unknown> }>;
  const pl = hyd.find((x) => x.hydratable === 'playlist' || x.hydratable === 'systemPlaylist')?.data;
  if (!pl) throw new Error('SoundCloud playlist is private or unavailable.');

  const title = String(pl.title || 'Imported SoundCloud Playlist').trim();
  const rawTracks: RawImportTrack[] = [];
  const items = (pl.tracks as Array<Record<string, unknown>> | undefined) ?? [];
  for (const item of items) {
    const t = String(item.title || '').trim();
    if (!t) continue;
    const user = (item.user as { username?: string } | undefined)?.username?.trim() ?? '';
    const durMs = typeof item.duration === 'number' ? item.duration : 0;
    rawTracks.push({
      title: t,
      artist: user,
      durationSec: durMs > 0 ? Math.round(durMs / 1000) : null,
    });
  }

  if (rawTracks.length === 0) throw new Error('No public tracks found in this SoundCloud playlist.');
  return { platform: 'soundcloud', title, rawTracks };
}

async function fetchYoutubeMusicPlaylist(source: DetectedPlaylistSource): Promise<ExtractedPlaylist> {
  const { page, more } = await fetchPlaylist(source.id);
  const tracks: Track[] = [...page.tracks];
  let nextFn = more;
  for (let i = 0; i < 3 && nextFn; i++) {
    try {
      const next = await nextFn();
      tracks.push(...next.data);
      nextFn = next.next;
    } catch {
      break;
    }
  }
  if (tracks.length === 0) throw new Error('No tracks found in this YouTube Music playlist.');
  return {
    platform: 'youtube-music',
    title: page.title || 'Imported YouTube Music Playlist',
    directTracks: tracks,
    rawTracks: [],
  };
}

/** Fetches track metadata from any supported music platform URL. */
export async function extractPlaylistFromUrl(url: string): Promise<ExtractedPlaylist> {
  const source = detectPlaylistSource(url);
  if (!source) {
    throw new Error(
      'Link tidak dikenali. Gunakan link playlist/album publik dari Spotify, Apple Music, Deezer, YouTube Music, atau SoundCloud.',
    );
  }
  switch (source.platform) {
    case 'spotify':
      return fetchSpotifyPublic(source);
    case 'deezer':
      return fetchDeezerPublic(source);
    case 'apple-music':
      return fetchAppleMusicPublic(source);
    case 'soundcloud':
      return fetchSoundCloudPublic(source);
    case 'youtube-music':
      return fetchYoutubeMusicPlaylist(source);
    default:
      throw new Error('Unsupported playlist source.');
  }
}

/** Matches a list of raw track metadata against YouTube Music with bounded concurrency. */
export async function matchRawTracksToWavly(
  rawTracks: RawImportTrack[],
  onProgress?: (done: number, total: number) => void,
): Promise<{ tracks: Track[]; unmatched: RawImportTrack[] }> {
  const total = rawTracks.length;
  const matched: Array<Track | null> = new Array(total).fill(null);
  const unmatched: RawImportTrack[] = [];
  let cursor = 0;
  let completed = 0;

  const worker = async () => {
    while (true) {
      const idx = cursor++;
      if (idx >= total) break;
      const raw = rawTracks[idx];
      if (!raw) continue;
      try {
        const query = [raw.title, raw.artist].filter(Boolean).join(' ').trim();
        const candidates = query ? await searchSongs(query) : [];
        const wrapped = candidates.map((track) => ({
          track,
          title: track.title,
          artist: track.artists.map((a) => a.name).join(', '),
          durationSec: track.durationSec,
          album: track.album?.name ?? null,
          explicit: track.explicit,
        }));
        const picked =
          best(wrapped, {
            title: raw.title,
            artist: raw.artist,
            durationSec: raw.durationSec ?? null,
            album: raw.album ?? null,
          })?.track ?? candidates[0] ?? null;

        if (picked) {
          matched[idx] =
            picked.artists.length === 0 && raw.artist?.trim()
              ? { ...picked, artists: [{ name: raw.artist.trim(), id: null }] }
              : picked;
        } else {
          unmatched.push(raw);
        }
      } catch {
        unmatched.push(raw);
      } finally {
        completed++;
        onProgress?.(completed, total);
      }
    }
  };

  const concurrency = Math.min(6, Math.max(1, total));
  await Promise.all(Array.from({ length: concurrency }, () => worker()));

  const seenIds = new Set<string>();
  const tracks: Track[] = [];
  for (const t of matched) {
    if (!t || seenIds.has(t.videoId)) continue;
    seenIds.add(t.videoId);
    tracks.push(t);
  }
  return { tracks, unmatched };
}

/** Full pipeline: extract tracks from any URL (or pre-extracted playlist) and match them on YouTube Music. */
export async function importPlaylistFromUrl(
  url: string,
  onProgress?: (stage: 'fetching' | 'matching', done: number, total: number) => void,
): Promise<PlaylistImportResult> {
  onProgress?.('fetching', 0, 0);
  const extracted = await extractPlaylistFromUrl(url);
  if (extracted.directTracks && extracted.directTracks.length > 0) {
    onProgress?.('matching', extracted.directTracks.length, extracted.directTracks.length);
    return {
      title: extracted.title,
      description: extracted.description,
      coverImage: extracted.coverImage ?? null,
      platform: extracted.platform,
      tracks: extracted.directTracks,
      unmatched: [],
    };
  }
  const { tracks, unmatched } = await matchRawTracksToWavly(extracted.rawTracks, (done, total) =>
    onProgress?.('matching', done, total),
  );
  return {
    title: extracted.title,
    description: extracted.description,
    coverImage: extracted.coverImage ?? null,
    platform: extracted.platform,
    tracks,
    unmatched,
  };
}
