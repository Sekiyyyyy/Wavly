import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Track } from '@/data/music/types';

vi.hoisted(() => {
  const store = new Map<string, string>();
  const localStorageMock = {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value);
    },
    removeItem: (key: string) => {
      store.delete(key);
    },
    clear: () => {
      store.clear();
    },
  };
  Object.assign(globalThis, { localStorage: localStorageMock });
});

vi.mock('@/state/player', () => ({
  usePlayer: { subscribe: () => () => {} },
}));

import { useLocalLibrary } from './localLibrary';

const sampleTrack: Track = {
  videoId: 'abc123xyz',
  title: 'Teh Hijau',
  artists: [{ name: 'Tulus', id: null }],
  album: { name: 'Manusia', id: null },
  durationSec: 215,
  explicit: false,
  thumbnail: 'https://example.com/art.jpg',
  index: null,
  plays: null,
};

describe('localLibrary playlists', () => {
  beforeEach(() => {
    useLocalLibrary.getState().clearAll();
  });

  it('creates, customizes name/description/cover, removes tracks, and deletes playlists', () => {
    const created = useLocalLibrary.getState().createPlaylist('Late Night', sampleTrack, {
      description: 'Chill mix',
      coverImage: 'https://example.com/cover.jpg',
    });

    expect(created.name).toBe('Late Night');
    expect(created.description).toBe('Chill mix');
    expect(created.coverImage).toBe('https://example.com/cover.jpg');
    expect(created.tracks).toHaveLength(1);

    const updated = useLocalLibrary.getState().updatePlaylist(created.id, {
      name: 'Midnight Drive',
      description: 'Updated description',
      coverImage: 'data:image/jpeg;base64,AAAA',
    });
    expect(updated).toBe(true);

    const fetched = useLocalLibrary.getState().playlists.find((p) => p.id === created.id);
    expect(fetched?.name).toBe('Midnight Drive');
    expect(fetched?.description).toBe('Updated description');
    expect(fetched?.coverImage).toBe('data:image/jpeg;base64,AAAA');

    useLocalLibrary.getState().removeTrackFromPlaylist(created.id, sampleTrack.videoId);
    expect(useLocalLibrary.getState().playlists.find((p) => p.id === created.id)?.tracks).toHaveLength(0);

    useLocalLibrary.getState().deletePlaylist(created.id);
    expect(useLocalLibrary.getState().playlists.find((p) => p.id === created.id)).toBeUndefined();
  });
});
