import { create } from 'zustand';
import type { RawImportTrack } from '@/data/import/playlistImporter';
import type { DesktopAccountsSummary, DesktopRemotePlaylist } from '@/lib/platform';
import { usePlayer } from '@/state/player';

const STORAGE_KEY = 'wavly:connected-accounts:v1';

export interface DeezerAccount {
  userId: string;
  name: string;
  avatar: string | null;
}

export interface ListenBrainzAccount {
  username: string;
  token: string;
  scrobbleEnabled: boolean;
  listenCount: number | null;
}

export interface LastFmAccount {
  username: string;
}

export interface RemoteUserPlaylist {
  id: string;
  title: string;
  subtitle?: string;
  trackCount?: number | null;
  thumbnail?: string | null;
  provider: 'youtube-music' | 'spotify' | 'deezer' | 'listenbrainz';
  importUrl?: string;
}

interface PersistedAccounts {
  deezer: DeezerAccount | null;
  listenBrainz: ListenBrainzAccount | null;
  lastFm: LastFmAccount | null;
}

function loadPersisted(): PersistedAccounts {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { deezer: null, listenBrainz: null, lastFm: null };
    const parsed = JSON.parse(raw) as Partial<PersistedAccounts>;
    return {
      deezer: parsed.deezer ?? null,
      listenBrainz: parsed.listenBrainz ?? null,
      lastFm: parsed.lastFm ?? null,
    };
  } catch {
    return { deezer: null, listenBrainz: null, lastFm: null };
  }
}

function savePersisted(data: PersistedAccounts) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(data));
  } catch {
    // Ignore quota errors
  }
}

function proxyUrl(target: string): string {
  return `/__wavly_proxy?url=${encodeURIComponent(target)}`;
}

interface ConnectedAccountsState extends PersistedAccounts {
  desktop: DesktopAccountsSummary;
  busyProvider: string | null;
  connectedPlaylists: RemoteUserPlaylist[];
  playlistsLoading: boolean;
  playlistsLoaded: boolean;
  playlistsError: string | null;
  refreshDesktopAccounts: () => Promise<void>;
  signInYoutubeMusic: () => Promise<{ ok: boolean; error?: string }>;
  signOutYoutubeMusic: () => Promise<void>;
  signInSpotify: () => Promise<{ ok: boolean; error?: string }>;
  signOutSpotify: () => Promise<void>;
  connectDeezer: (idOrUrl: string) => Promise<{ ok: boolean; error?: string }>;
  disconnectDeezer: () => void;
  connectListenBrainz: (username: string, token: string) => Promise<{ ok: boolean; error?: string }>;
  setListenBrainzScrobble: (enabled: boolean) => void;
  disconnectListenBrainz: () => void;
  connectLastFm: (username: string) => Promise<{ ok: boolean; error?: string }>;
  disconnectLastFm: () => void;
  fetchConnectedPlaylists: () => Promise<RemoteUserPlaylist[]>;
  fetchLastFmLovedTracks: (username: string) => Promise<{ title: string; tracks: RawImportTrack[] }>;
}

const initial = loadPersisted();

export const useConnectedAccounts = create<ConnectedAccountsState>((set, get) => ({
  ...initial,
  desktop: {
    youtubeMusic: { connected: false },
    spotify: { connected: false },
  },
  busyProvider: null,
  connectedPlaylists: [],
  playlistsLoading: false,
  playlistsLoaded: false,
  playlistsError: null,

  refreshDesktopAccounts: async () => {
    const bridge = window.wavlyDesktop;
    if (!bridge?.getAccounts) return;
    try {
      const summary = await bridge.getAccounts();
      set({ desktop: summary });
    } catch {
      // Ignore bridge lookup errors
    }
  },

  signInYoutubeMusic: async () => {
    const bridge = window.wavlyDesktop;
    if (!bridge?.signInYoutubeMusic) {
      return { ok: false, error: 'Native Google/YT Music login tersedia di aplikasi Windows (.exe) & Android (.apk).' };
    }
    set({ busyProvider: 'youtube-music' });
    try {
      const res = await bridge.signInYoutubeMusic();
      if (res.ok && res.profile) {
        set((s) => ({ desktop: { ...s.desktop, youtubeMusic: res.profile! } }));
        void get().fetchConnectedPlaylists();
      }
      return { ok: res.ok, error: res.error };
    } finally {
      set({ busyProvider: null });
    }
  },

  signOutYoutubeMusic: async () => {
    await window.wavlyDesktop?.signOutYoutubeMusic?.();
    set((s) => ({
      desktop: { ...s.desktop, youtubeMusic: { connected: false } },
      connectedPlaylists: s.connectedPlaylists.filter((p) => p.provider !== 'youtube-music'),
    }));
  },

  signInSpotify: async () => {
    const bridge = window.wavlyDesktop;
    if (!bridge?.signInSpotify) {
      return { ok: false, error: 'Native Spotify login tersedia di aplikasi Windows (.exe) & Android (.apk).' };
    }
    set({ busyProvider: 'spotify' });
    try {
      const res = await bridge.signInSpotify();
      if (res.ok && res.profile) {
        set((s) => ({ desktop: { ...s.desktop, spotify: res.profile! } }));
        void get().fetchConnectedPlaylists();
      }
      return { ok: res.ok, error: res.error };
    } finally {
      set({ busyProvider: null });
    }
  },

  signOutSpotify: async () => {
    await window.wavlyDesktop?.signOutSpotify?.();
    set((s) => ({
      desktop: { ...s.desktop, spotify: { connected: false } },
      connectedPlaylists: s.connectedPlaylists.filter((p) => p.provider !== 'spotify'),
    }));
  },

  connectDeezer: async (idOrUrl) => {
    const cleaned = idOrUrl.trim();
    const idMatch = cleaned.match(/(\d{4,})/);
    const userId = idMatch?.[1];
    if (!userId) return { ok: false, error: 'Masukkan Deezer User ID atau link profil (contoh: deezer.com/profile/123456).' };
    set({ busyProvider: 'deezer' });
    try {
      const res = await fetch(proxyUrl(`https://api.deezer.com/user/${userId}`));
      if (!res.ok) return { ok: false, error: `Deezer returned HTTP ${res.status}` };
      const data = (await res.json()) as { id?: number; name?: string; picture_medium?: string; error?: { message?: string } };
      if (data.error?.message || !data.id) return { ok: false, error: data.error?.message || 'Profil Deezer tidak ditemukan.' };
      const account: DeezerAccount = {
        userId: String(data.id),
        name: data.name || `Deezer #${data.id}`,
        avatar: data.picture_medium || null,
      };
      set({ deezer: account });
      savePersisted({ deezer: account, listenBrainz: get().listenBrainz, lastFm: get().lastFm });
      return { ok: true };
    } catch (err) {
      return { ok: false, error: err instanceof Error ? err.message : 'Gagal terhubung ke Deezer.' };
    } finally {
      set({ busyProvider: null });
    }
  },

  disconnectDeezer: () => {
    set({ deezer: null });
    savePersisted({ deezer: null, listenBrainz: get().listenBrainz, lastFm: get().lastFm });
  },

  connectListenBrainz: async (rawUsername, rawToken) => {
    const username = rawUsername.trim();
    const token = rawToken.trim();
    if (!username) return { ok: false, error: 'Masukkan username ListenBrainz.' };
    set({ busyProvider: 'listenbrainz' });
    try {
      const res = await fetch(proxyUrl(`https://api.listenbrainz.org/1/user/${encodeURIComponent(username)}/listen-count`));
      if (!res.ok) return { ok: false, error: 'Username ListenBrainz tidak ditemukan.' };
      const json = (await res.json()) as { payload?: { count?: number } };
      const account: ListenBrainzAccount = {
        username,
        token,
        scrobbleEnabled: token.length > 0,
        listenCount: json.payload?.count ?? null,
      };
      set({ listenBrainz: account });
      savePersisted({ deezer: get().deezer, listenBrainz: account, lastFm: get().lastFm });
      return { ok: true };
    } catch (err) {
      return { ok: false, error: err instanceof Error ? err.message : 'Gagal terhubung ke ListenBrainz.' };
    } finally {
      set({ busyProvider: null });
    }
  },

  setListenBrainzScrobble: (enabled) => {
    const cur = get().listenBrainz;
    if (!cur) return;
    const next = { ...cur, scrobbleEnabled: enabled };
    set({ listenBrainz: next });
    savePersisted({ deezer: get().deezer, listenBrainz: next, lastFm: get().lastFm });
  },

  disconnectListenBrainz: () => {
    set({ listenBrainz: null });
    savePersisted({ deezer: get().deezer, listenBrainz: null, lastFm: get().lastFm });
  },

  connectLastFm: async (rawUsername) => {
    const username = rawUsername.trim().replace(/^https?:\/\/(www\.)?last\.fm\/user\//i, '').replace(/\/.*$/, '');
    if (!username) return { ok: false, error: 'Masukkan username Last.fm.' };
    set({ busyProvider: 'lastfm' });
    try {
      const res = await fetch(proxyUrl(`https://www.last.fm/user/${encodeURIComponent(username)}/loved`));
      if (!res.ok) return { ok: false, error: 'Profil Last.fm tidak ditemukan.' };
      const account: LastFmAccount = { username };
      set({ lastFm: account });
      savePersisted({ deezer: get().deezer, listenBrainz: get().listenBrainz, lastFm: account });
      return { ok: true };
    } catch (err) {
      return { ok: false, error: err instanceof Error ? err.message : 'Gagal terhubung ke Last.fm.' };
    } finally {
      set({ busyProvider: null });
    }
  },

  disconnectLastFm: () => {
    set({ lastFm: null });
    savePersisted({ deezer: get().deezer, listenBrainz: get().listenBrainz, lastFm: null });
  },

  fetchConnectedPlaylists: async () => {
    set({ playlistsLoading: true, playlistsError: null });
    const out: RemoteUserPlaylist[] = [];
    const errors: string[] = [];
    const { desktop, deezer, listenBrainz } = get();
    const bridge = window.wavlyDesktop;

    // 1. Desktop YouTube Music playlists
    if (desktop.youtubeMusic.connected && bridge?.fetchYoutubePlaylists) {
      try {
        const res = await bridge.fetchYoutubePlaylists();
        if (res.ok && res.playlists) {
          for (const p of res.playlists as DesktopRemotePlaylist[]) {
            out.push({
              ...p,
              importUrl: `https://music.youtube.com/playlist?list=${encodeURIComponent(p.id)}`,
            });
          }
        } else if (res.error) {
          errors.push(`YouTube Music: ${res.error}`);
        }
      } catch (err) {
        errors.push(`YouTube Music: ${err instanceof Error ? err.message : 'Failed to load'}`);
      }
    }

    // 2. Desktop Spotify playlists (private + public + Liked Songs)
    if (desktop.spotify.connected && bridge?.fetchSpotifyPlaylists) {
      try {
        const res = await bridge.fetchSpotifyPlaylists();
        if (res.ok && res.playlists) {
          for (const p of res.playlists as DesktopRemotePlaylist[]) {
            out.push({
              ...p,
              importUrl:
                p.id === '__liked__'
                  ? undefined
                  : `https://open.spotify.com/playlist/${encodeURIComponent(p.id)}`,
            });
          }
          // Refresh desktop profile so fallback "Spotify User" updates to the real name & avatar.
          void get().refreshDesktopAccounts();
        } else if (res.error) {
          errors.push(`Spotify: ${res.error}`);
        }
      } catch (err) {
        errors.push(`Spotify: ${err instanceof Error ? err.message : 'Failed to load'}`);
      }
    }

    // 3. Deezer public playlists
    if (deezer?.userId) {
      try {
        const res = await fetch(proxyUrl(`https://api.deezer.com/user/${deezer.userId}/playlists?limit=50`));
        if (res.ok) {
          const json = (await res.json()) as {
            data?: Array<{
              id: number;
              title: string;
              nb_tracks?: number;
              picture_medium?: string;
              creator?: { name?: string };
            }>;
          };
          for (const p of json.data ?? []) {
            out.push({
              id: String(p.id),
              title: p.title,
              subtitle: p.creator?.name ? `Deezer · ${p.creator.name}` : 'Deezer',
              trackCount: p.nb_tracks ?? null,
              thumbnail: p.picture_medium ?? null,
              provider: 'deezer',
              importUrl: `https://www.deezer.com/playlist/${p.id}`,
            });
          }
        }
      } catch {
        errors.push('Deezer: Could not load playlists');
      }
    }

    // 4. ListenBrainz user playlists
    if (listenBrainz?.username) {
      try {
        const res = await fetch(
          proxyUrl(`https://api.listenbrainz.org/1/user/${encodeURIComponent(listenBrainz.username)}/playlists?count=30`),
        );
        if (res.ok) {
          const json = (await res.json()) as {
            playlists?: Array<{ playlist?: { identifier?: string; title?: string; track?: unknown[] } }>;
          };
          for (const item of json.playlists ?? []) {
            const pl = item.playlist;
            const id = pl?.identifier?.split('/').pop();
            if (!id || !pl?.title) continue;
            out.push({
              id,
              title: pl.title,
              subtitle: `ListenBrainz · ${listenBrainz.username}`,
              trackCount: pl.track?.length ?? null,
              thumbnail: null,
              provider: 'listenbrainz',
            });
          }
        }
      } catch {
        errors.push('ListenBrainz: Could not load playlists');
      }
    }

    set({
      connectedPlaylists: out,
      playlistsLoading: false,
      playlistsLoaded: true,
      playlistsError: errors.length > 0 ? errors.join(' · ') : null,
    });
    return out;
  },

  fetchLastFmLovedTracks: async (username) => {
    const res = await fetch(proxyUrl(`https://www.last.fm/user/${encodeURIComponent(username)}/loved`));
    if (!res.ok) throw new Error(`Last.fm returned HTTP ${res.status}`);
    const html = await res.text();
    const doc = new DOMParser().parseFromString(html, 'text/html');
    const rows = Array.from(doc.querySelectorAll('tr.chartlist-row'));
    const tracks: RawImportTrack[] = [];
    for (const row of rows) {
      const title = row.querySelector('.chartlist-name a')?.textContent?.trim() ?? '';
      const artist = row.querySelector('.chartlist-artist a')?.textContent?.trim() ?? '';
      if (title) tracks.push({ title, artist });
    }
    if (tracks.length === 0) {
      throw new Error('Tidak ada Loved Tracks publik di akun Last.fm ini.');
    }
    return { title: `Last.fm Loved — ${username}`, tracks };
  },
}));

/**
 * Automatically submits Now Playing + Scrobble listens to ListenBrainz when
 * the user has connected a ListenBrainz User Token.
 */
export function startConnectedScrobbling(): () => void {
  void useConnectedAccounts.getState().refreshDesktopAccounts();

  let lastSubmittedId: string | null = null;
  let scrobbleTimer: number | null = null;

  const submitListen = async (type: 'playing_now' | 'single', track: { title: string; artist: string }) => {
    const lb = useConnectedAccounts.getState().listenBrainz;
    if (!lb?.token || !lb.scrobbleEnabled) return;
    const payload =
      type === 'playing_now'
        ? {
            listen_type: 'playing_now',
            payload: [{ track_metadata: { artist_name: track.artist || 'Unknown', track_name: track.title } }],
          }
        : {
            listen_type: 'single',
            payload: [
              {
                listened_at: Math.floor(Date.now() / 1000),
                track_metadata: { artist_name: track.artist || 'Unknown', track_name: track.title },
              },
            ],
          };
    try {
      await fetch(proxyUrl('https://api.listenbrainz.org/1/submit-listens'), {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          Authorization: `Token ${lb.token}`,
        },
        body: JSON.stringify(payload),
      });
    } catch {
      // Never disturb playback if scrobble endpoint fails
    }
  };

  const unsub = usePlayer.subscribe((state) => {
    const np = state.nowPlaying;
    if (!np?.videoId || !np.title || state.status !== 'playing') return;
    if (np.videoId === lastSubmittedId) return;
    lastSubmittedId = np.videoId;

    if (scrobbleTimer) window.clearTimeout(scrobbleTimer);
    void submitListen('playing_now', { title: np.title, artist: np.artist });

    const delayMs = Math.min(30_000, Math.max(10_000, Math.round((np.durationSec || 120) * 500)));
    const snapshot = { videoId: np.videoId, title: np.title, artist: np.artist };
    scrobbleTimer = window.setTimeout(() => {
      const cur = usePlayer.getState();
      if (cur.nowPlaying?.videoId === snapshot.videoId && cur.status === 'playing') {
        void submitListen('single', snapshot);
      }
    }, delayMs);
  });

  return () => {
    if (scrobbleTimer) window.clearTimeout(scrobbleTimer);
    unsub();
  };
}
