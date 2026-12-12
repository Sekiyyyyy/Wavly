import { extractArtistsFromRuns, parseArtistFromTitle } from './mappers';
import type { ArtistRef, Track } from './types';

const ATTEMPTED_KEY = 'wavly:artist-repair-attempted:v1';
const MAX_PER_RUN = 18;

export interface TrackMetadataPatch {
  title?: string;
  artists: ArtistRef[];
  album?: { name: string; id: string | null } | null;
  durationSec?: number | null;
}

function loadAttempted(): Set<string> {
  try {
    const raw = localStorage.getItem(ATTEMPTED_KEY);
    if (!raw) return new Set();
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? new Set(parsed.filter((x): x is string => typeof x === 'string')) : new Set();
  } catch {
    return new Set();
  }
}

function saveAttempted(set: Set<string>) {
  try {
    localStorage.setItem(ATTEMPTED_KEY, JSON.stringify(Array.from(set).slice(-300)));
  } catch {
    // Ignore storage quota errors
  }
}

function parseLengthSec(text: string | undefined): number | null {
  if (!text) return null;
  const parts = text.trim().split(':').map((n) => Number.parseInt(n, 10));
  if (parts.some((n) => !Number.isFinite(n))) return null;
  if (parts.length === 2) return parts[0]! * 60 + parts[1]!;
  if (parts.length === 3) return parts[0]! * 3600 + parts[1]! * 60 + parts[2]!;
  return null;
}

async function fetchMetadataFromYouTubeNext(track: Track): Promise<TrackMetadataPatch | null> {
  try {
    const res = await fetch(
      `/__wavly_proxy?url=${encodeURIComponent('https://music.youtube.com/youtubei/v1/next')}`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          context: {
            client: {
              clientName: 'WEB_REMIX',
              clientVersion: '1.20250401.01.00',
              hl: 'en',
              gl: 'US',
            },
          },
          videoId: track.videoId,
        }),
      },
    );
    if (!res.ok) return null;
    const data = (await res.json()) as Record<string, unknown>;
    const tabs = (
      (
        (data.contents as Record<string, unknown> | undefined)
          ?.singleColumnMusicWatchNextResultsRenderer as Record<string, unknown> | undefined
      )?.tabbedRenderer as Record<string, unknown> | undefined
    )?.watchNextTabbedResultsRenderer as { tabs?: Array<Record<string, unknown>> } | undefined;
    const contents = (
      (
        (
          (tabs?.tabs?.[0]?.tabRenderer as Record<string, unknown> | undefined)?.content as
            | Record<string, unknown>
            | undefined
        )?.musicQueueRenderer as Record<string, unknown> | undefined
      )?.content as Record<string, unknown> | undefined
    )?.playlistPanelRenderer as { contents?: Array<Record<string, unknown>> } | undefined;
    const panel = contents?.contents?.[0]?.playlistPanelVideoRenderer as
      | {
          title?: { runs?: { text?: string }[] };
          shortBylineText?: { runs?: Array<{ text?: string; navigationEndpoint?: { browseEndpoint?: { browseId?: string; browseEndpointContextSupportedConfigs?: { browseEndpointContextMusicConfig?: { pageType?: string } } } } }> };
          longBylineText?: { runs?: Array<{ text?: string; navigationEndpoint?: { browseEndpoint?: { browseId?: string; browseEndpointContextSupportedConfigs?: { browseEndpointContextMusicConfig?: { pageType?: string } } } } }> };
          lengthText?: { runs?: { text?: string }[] };
        }
      | undefined;
    if (!panel) return null;

    const remoteTitle = panel.title?.runs?.map((r) => r.text ?? '').join('').trim() || track.title;
    const longRuns = panel.longBylineText?.runs ?? [];
    const shortRuns = panel.shortBylineText?.runs ?? [];

    // Extract album if linked in longBylineText
    let album = track.album;
    if (!album) {
      const albumRun = longRuns.find((r) => {
        const bid = r.navigationEndpoint?.browseEndpoint?.browseId ?? '';
        const pt =
          r.navigationEndpoint?.browseEndpoint?.browseEndpointContextSupportedConfigs
            ?.browseEndpointContextMusicConfig?.pageType ?? '';
        return bid.startsWith('MPREb_') || pt === 'MUSIC_PAGE_TYPE_ALBUM';
      });
      if (albumRun?.text?.trim()) {
        album = {
          name: albumRun.text.trim(),
          id: albumRun.navigationEndpoint?.browseEndpoint?.browseId ?? null,
        };
      }
    }

    const durationSec = track.durationSec ?? parseLengthSec(panel.lengthText?.runs?.[0]?.text);

    // Check if the uploader is a third-party user channel hosting an "Artist - Song" title
    const isUserChannel = [...shortRuns, ...longRuns].some(
      (r) =>
        r.navigationEndpoint?.browseEndpoint?.browseEndpointContextSupportedConfigs
          ?.browseEndpointContextMusicConfig?.pageType === 'MUSIC_PAGE_TYPE_USER_CHANNEL',
    );
    const titleParsed = parseArtistFromTitle(remoteTitle);
    const parsedFromRuns = extractArtistsFromRuns(shortRuns.length ? shortRuns : longRuns, album?.name);

    if (titleParsed) {
      const matchesChannel = parsedFromRuns.some(
        (a) =>
          a.name.toLowerCase().includes(titleParsed.artist.toLowerCase()) ||
          titleParsed.artist.toLowerCase().includes(a.name.toLowerCase()),
      );
      if (isUserChannel || parsedFromRuns.length === 0 || !matchesChannel) {
        return {
          title: titleParsed.cleanTitle,
          artists: [{ name: titleParsed.artist, id: matchesChannel ? (parsedFromRuns[0]?.id ?? null) : null }],
          ...(album ? { album } : {}),
          ...(durationSec ? { durationSec } : {}),
        };
      }
    }

    if (parsedFromRuns.length > 0) {
      return {
        artists: parsedFromRuns,
        ...(album ? { album } : {}),
        ...(durationSec ? { durationSec } : {}),
      };
    }

    return null;
  } catch {
    return null;
  }
}

export function trackNeedsArtistRepair(track: Track): boolean {
  return !track.artists || track.artists.length === 0 || track.artists.every((a) => !a.name?.trim());
}

/**
 * Resolves real artist metadata for tracks already stored in local playlists/liked/history
 * whose `artists` array was empty (e.g. "Birds Call Your Name" -> Nicole Rossi,
 * "Phoebe Bridgers - Waiting Room" -> Waiting Room · Phoebe Bridgers).
 */
export async function resolveMissingTrackArtists(
  tracks: Track[],
): Promise<Record<string, TrackMetadataPatch>> {
  const attempted = loadAttempted();
  const uniqueMissing: Track[] = [];
  const seen = new Set<string>();
  for (const t of tracks) {
    if (!t?.videoId || seen.has(t.videoId) || attempted.has(t.videoId)) continue;
    if (!trackNeedsArtistRepair(t)) continue;
    seen.add(t.videoId);
    uniqueMissing.push(t);
    if (uniqueMissing.length >= MAX_PER_RUN) break;
  }
  if (uniqueMissing.length === 0) return {};

  const patches: Record<string, TrackMetadataPatch> = {};
  const needsNetwork: Track[] = [];

  // Phase 1: Instant zero-network repair for "Artist - Title" uploads (e.g. "Phoebe Bridgers - Waiting Room")
  for (const t of uniqueMissing) {
    const parsed = parseArtistFromTitle(t.title);
    if (parsed && t.durationSec) {
      patches[t.videoId] = {
        title: parsed.cleanTitle,
        artists: [{ name: parsed.artist, id: null }],
      };
      attempted.add(t.videoId);
    } else {
      needsNetwork.push(t);
    }
  }

  // Phase 2: Query YouTube Music /next (via local Rust proxy or Vercel proxy) with concurrency 3
  let cursor = 0;
  const worker = async () => {
    while (cursor < needsNetwork.length) {
      const target = needsNetwork[cursor++];
      if (!target) break;
      const remote = await fetchMetadataFromYouTubeNext(target);
      if (remote && remote.artists.length > 0) {
        patches[target.videoId] = remote;
      } else {
        // Fallback to title split even if network failed
        const fallback = parseArtistFromTitle(target.title);
        if (fallback) {
          patches[target.videoId] = {
            title: fallback.cleanTitle,
            artists: [{ name: fallback.artist, id: null }],
          };
        }
      }
      attempted.add(target.videoId);
    }
  };

  if (needsNetwork.length > 0) {
    await Promise.all(Array.from({ length: Math.min(3, needsNetwork.length) }, () => worker()));
  }

  saveAttempted(attempted);
  return patches;
}
