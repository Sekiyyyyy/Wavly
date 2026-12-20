// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest';
import {
  computeReplaySummary,
  getCloudListeningPeersSnapshot,
  mergeRemoteListeningPeers,
  recordListeningSample,
} from './listeningStats';

describe('listeningStats (Android Replay StoredBucket interop)', () => {
  it('records tracks, lead artist, album, hours, and per-day breakdowns in StoredBucket shape', () => {
    const fixedTime = new Date(2026, 11, 11, 14, 30, 0).getTime(); // 2026-12-11 14:30 local
    recordListeningSample(
      {
        videoId: 'vid_abc12345',
        title: 'Seasons',
        artist: 'wave to earth, feat. Friend',
        albumName: '0.1 flaws and all.',
        artworkUrl: 'https://example.com/cover.jpg',
      },
      15_000,
      true,
      fixedTime,
    );

    const peers = getCloudListeningPeersSnapshot();
    const ownPeer = Object.values(peers).find((p) => p.months['2026-12']?.tracks.some((t) => t.id === 'vid_abc12345'));
    expect(ownPeer).toBeDefined();
    const bucket = ownPeer!.months['2026-12']!;
    expect(bucket.version).toBe(1);
    expect(bucket.hours).toHaveLength(24);
    expect(bucket.hours[14]).toBeGreaterThanOrEqual(15_000);
    expect(bucket.days['11']).toBeGreaterThanOrEqual(15_000);
    expect(bucket.trackDays['2026-12-11']?.ms).toBeGreaterThanOrEqual(15_000);
    expect(bucket.trackDays['2026-12-11']?.plays).toBeGreaterThanOrEqual(1);
    expect(bucket.artists.some((a) => a.name === 'wave to earth')).toBe(true);
    expect(bucket.albums.some((a) => a.name === '0.1 flaws and all.')).toBe(true);
  });

  it('preserves remote Android peers without overwriting them on snapshot export', () => {
    mergeRemoteListeningPeers({
      android_deadbeef: {
        deviceId: 'android_deadbeef',
        name: 'Pixel 9',
        updatedAt: 1797000000000,
        months: {
          '2026-12': {
            version: 1,
            month: '2026-12',
            tracks: [
              {
                id: 'vid_phone1',
                title: 'Bad',
                artist: 'wave to earth',
                album: null,
                albumId: null,
                artistId: null,
                art: null,
                ms: 180_000,
                plays: 1,
                last: 1797000000000,
                days: { '2026-12-11': { ms: 180_000, plays: 1 } },
              },
            ],
            artists: [],
            albums: [],
            hours: Array.from({ length: 24 }, (_, i) => (i === 10 ? 180_000 : 0)),
            days: { '11': 180_000 },
            trackDays: { '2026-12-11': { ms: 180_000, plays: 1 } },
            artistDays: {},
            albumDays: {},
          },
        },
      },
    });

    const peers = getCloudListeningPeersSnapshot();
    expect(peers.android_deadbeef?.name).toBe('Pixel 9');
    expect(peers.android_deadbeef?.months['2026-12']?.hours[10]).toBe(180_000);
  });

  it('merges local and remote Android peer buckets in computeReplaySummary', () => {
    const fixedNow = new Date(2026, 11, 12, 16, 0, 0).getTime();
    const summary = computeReplaySummary('month', fixedNow);
    expect(summary.hasData).toBe(true);
    expect(summary.desktopMs).toBeGreaterThanOrEqual(15_000);
    expect(summary.mobileMs).toBeGreaterThanOrEqual(180_000);
    expect(summary.totalPlays).toBeGreaterThanOrEqual(2);
    expect(summary.peakHour).toBe(10);
    expect(summary.topSongs.some((s) => s.id === 'vid_phone1')).toBe(true);
    expect(summary.topSongs.some((s) => s.id === 'vid_abc12345')).toBe(true);
  });
});
