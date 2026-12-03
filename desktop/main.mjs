import { app, BrowserWindow, ipcMain, nativeImage, nativeTheme, safeStorage, session, shell } from 'electron';
import { createServer } from 'node:http';
import { createReadStream, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildSapisidHash, handleWavlyProxy, setYoutubeMusicAuth } from './proxy.mjs';

const HERE = fileURLToPath(new URL('.', import.meta.url));
const CHROME_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36';

// ---- Low-RAM Chromium Tuning (zero visual quality loss) ----
app.commandLine.appendSwitch('js-flags', '--max-old-space-size=384');
app.commandLine.appendSwitch(
  'disable-features',
  'AutofillServerCommunication,MediaRouter,CalculateNativeWinOcclusion,SpareRendererForSitePerProcess',
);
app.commandLine.appendSwitch('renderer-process-limit', '2');
app.commandLine.appendSwitch('disk-cache-size', String(64 * 1024 * 1024));

// Prevent spawning duplicate Electron processes if Wavly is launched twice.
const gotLock = app.requestSingleInstanceLock();
if (!gotLock) {
  app.quit();
}

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.json': 'application/json; charset=utf-8',
  '.woff2': 'font/woff2',
  '.wasm': 'application/wasm',
  '.webmanifest': 'application/manifest+json',
};

// ---- Encrypted On-Device Account Storage (YouTube Music & Spotify) ----

let accounts = {
  youtubeMusic: null,
  spotify: null,
};

function accountsFilePath() {
  return join(app.getPath('userData'), 'wavly-accounts.json');
}

function encodeSecret(text) {
  if (!text) return '';
  if (safeStorage.isEncryptionAvailable()) {
    return `enc:${safeStorage.encryptString(text).toString('base64')}`;
  }
  return `b64:${Buffer.from(text, 'utf8').toString('base64')}`;
}

function decodeSecret(stored) {
  if (!stored || typeof stored !== 'string') return '';
  try {
    if (stored.startsWith('enc:') && safeStorage.isEncryptionAvailable()) {
      return safeStorage.decryptString(Buffer.from(stored.slice(4), 'base64'));
    }
    if (stored.startsWith('b64:')) {
      return Buffer.from(stored.slice(4), 'base64').toString('utf8');
    }
  } catch {
    return '';
  }
  return '';
}

function loadAccounts() {
  try {
    const file = accountsFilePath();
    if (!existsSync(file)) return;
    const raw = JSON.parse(readFileSync(file, 'utf8'));
    if (raw.youtubeMusic?.cookie) {
      accounts.youtubeMusic = {
        ...raw.youtubeMusic,
        cookie: decodeSecret(raw.youtubeMusic.cookie),
      };
      if (accounts.youtubeMusic.cookie) {
        setYoutubeMusicAuth(accounts.youtubeMusic);
      } else {
        accounts.youtubeMusic = null;
      }
    }
    if (raw.spotify?.spDc) {
      accounts.spotify = {
        ...raw.spotify,
        spDc: decodeSecret(raw.spotify.spDc),
      };
      if (!accounts.spotify.spDc) accounts.spotify = null;
    }
  } catch {
    accounts = { youtubeMusic: null, spotify: null };
  }
}

function saveAccounts() {
  try {
    const dir = app.getPath('userData');
    mkdirSync(dir, { recursive: true });
    const serialized = {
      youtubeMusic: accounts.youtubeMusic
        ? {
            name: accounts.youtubeMusic.name,
            handle: accounts.youtubeMusic.handle,
            avatar: accounts.youtubeMusic.avatar,
            authUser: accounts.youtubeMusic.authUser || '0',
            pageId: accounts.youtubeMusic.pageId || null,
            cookie: encodeSecret(accounts.youtubeMusic.cookie),
          }
        : null,
      spotify: accounts.spotify
        ? {
            name: accounts.spotify.name,
            handle: accounts.spotify.handle,
            avatar: accounts.spotify.avatar,
            spDc: encodeSecret(accounts.spotify.spDc),
          }
        : null,
    };
    writeFileSync(accountsFilePath(), JSON.stringify(serialized, null, 2), 'utf8');
  } catch {
    // Ignore disk write errors gracefully
  }
}

function summarizeAccounts() {
  return {
    youtubeMusic: accounts.youtubeMusic
      ? {
          connected: true,
          name: accounts.youtubeMusic.name || 'YouTube Music',
          handle: accounts.youtubeMusic.handle || '',
          avatar: accounts.youtubeMusic.avatar || null,
        }
      : { connected: false },
    spotify: accounts.spotify
      ? {
          connected: true,
          name: accounts.spotify.name || 'Spotify',
          handle: accounts.spotify.handle || '',
          avatar: accounts.spotify.avatar || null,
        }
      : { connected: false },
  };
}

function extractSapisidFromCookie(cookie) {
  const jar = new Map();
  for (const part of cookie.split(';')) {
    const idx = part.indexOf('=');
    if (idx <= 0) continue;
    jar.set(part.slice(0, idx).trim(), part.slice(idx + 1).trim());
  }
  return jar.get('SAPISID') || jar.get('__Secure-3PAPISID') || jar.get('__Secure-1PAPISID') || null;
}

function collectNodes(node, key, out = []) {
  if (!node || typeof node !== 'object') return out;
  if (Array.isArray(node)) {
    for (const item of node) collectNodes(item, key, out);
    return out;
  }
  if (node[key]) out.push(node[key]);
  for (const value of Object.values(node)) collectNodes(value, key, out);
  return out;
}

async function fetchYtmAccountProfile(cookie, authUser = '0', pageId = null) {
  const sapisid = extractSapisidFromCookie(cookie);
  if (!sapisid) return { name: 'YouTube Music', handle: '', avatar: null };
  const headers = {
    'Content-Type': 'application/json',
    'User-Agent': CHROME_UA,
    Origin: 'https://music.youtube.com',
    Referer: 'https://music.youtube.com/',
    'X-Origin': 'https://music.youtube.com',
    'X-YouTube-Client-Name': '67',
    'X-YouTube-Client-Version': '1.20260401.01.00',
    'X-Goog-AuthUser': authUser,
    Cookie: cookie,
    Authorization: buildSapisidHash(sapisid, 'https://music.youtube.com'),
  };
  if (pageId) headers['X-Goog-PageId'] = pageId;

  const res = await fetch('https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false', {
    method: 'POST',
    headers,
    body: JSON.stringify({
      context: {
        client: { clientName: 'WEB_REMIX', clientVersion: '1.20260401.01.00', hl: 'en', gl: 'US' },
        user: { lockedSafetyMode: false },
      },
    }),
  });
  if (!res.ok) return { name: 'YouTube Music', handle: '', avatar: null };
  const json = await res.json();
  const header = collectNodes(json, 'activeAccountHeaderRenderer')[0];
  const name = header?.accountName?.runs?.map((r) => r.text).join('') || 'YouTube Music';
  const handle =
    header?.channelHandle?.runs?.map((r) => r.text).join('') ||
    header?.email?.runs?.map((r) => r.text).join('') ||
    '';
  const thumbs = header?.accountPhoto?.thumbnails || [];
  const avatar = thumbs[thumbs.length - 1]?.url || null;
  return { name, handle, avatar };
}

async function signInYoutubeMusic() {
  const authSession = session.fromPartition('persist:wavly-ytm-auth');
  await authSession.clearStorageData({ storages: ['cookies'] });

  return new Promise((resolvePromise) => {
    let settled = false;
    const finish = (result) => {
      if (settled) return;
      settled = true;
      if (!authWin.isDestroyed()) authWin.close();
      resolvePromise(result);
    };

    const authWin = new BrowserWindow({
      parent: mainWindow || undefined,
      modal: false,
      title: 'Sign in with YouTube Music — Wavly',
      width: 520,
      height: 700,
      backgroundColor: '#09090D',
      autoHideMenuBar: true,
      webPreferences: {
        session: authSession,
        contextIsolation: true,
        nodeIntegration: false,
      },
    });

    authWin.webContents.setUserAgent(CHROME_UA);

    const tryCapture = async () => {
      if (settled || authWin.isDestroyed()) return;
      const url = authWin.webContents.getURL();
      if (!url.startsWith('https://music.youtube.com')) return;
      try {
        const cookies = await authSession.cookies.get({ domain: 'youtube.com' });
        const musicCookies = await authSession.cookies.get({ url: 'https://music.youtube.com' });
        const merged = new Map();
        for (const c of [...cookies, ...musicCookies]) merged.set(c.name, c.value);
        const cookieHeader = [...merged.entries()].map(([k, v]) => `${k}=${v}`).join('; ');
        if (!extractSapisidFromCookie(cookieHeader)) return;

        const cfg = await authWin.webContents
          .executeJavaScript(
            `(function(){try{if(!window.ytcfg||!window.ytcfg.get)return null;return{loggedIn:!!window.ytcfg.get('LOGGED_IN'),authUser:String(window.ytcfg.get('SESSION_INDEX')||'0'),pageId:window.ytcfg.get('DELEGATED_SESSION_ID')||null};}catch(e){return null;}})()`,
          )
          .catch(() => null);
        if (cfg && cfg.loggedIn === false) return;

        const authUser = cfg?.authUser || '0';
        const pageId = cfg?.pageId || null;
        const profile = await fetchYtmAccountProfile(cookieHeader, authUser, pageId).catch(() => ({
          name: 'YouTube Music',
          handle: '',
          avatar: null,
        }));

        accounts.youtubeMusic = {
          cookie: cookieHeader,
          authUser,
          pageId,
          ...profile,
        };
        setYoutubeMusicAuth(accounts.youtubeMusic);
        saveAccounts();
        finish({ ok: true, profile: summarizeAccounts().youtubeMusic });
      } catch {
        // Wait for login redirects to complete
      }
    };

    authWin.webContents.on('did-finish-load', () => void tryCapture());
    authWin.webContents.on('did-navigate', () => void tryCapture());
    authWin.on('closed', () => {
      if (!settled) {
        settled = true;
        resolvePromise({ ok: false, error: 'Sign-in cancelled' });
      }
    });

    const loginUrl =
      'https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&prompt=select_account&continue=https%3A%2F%2Fmusic.youtube.com%2F';
    void authWin.loadURL(loginUrl);
  });
}

async function fetchYoutubePlaylists() {
  const auth = accounts.youtubeMusic;
  if (!auth?.cookie) return { ok: false, error: 'Not signed in to YouTube Music' };
  const sapisid = extractSapisidFromCookie(auth.cookie);
  if (!sapisid) return { ok: false, error: 'YouTube Music session expired. Please sign in again.' };

  const headers = {
    'Content-Type': 'application/json',
    'User-Agent': CHROME_UA,
    Origin: 'https://music.youtube.com',
    Referer: 'https://music.youtube.com/',
    'X-Origin': 'https://music.youtube.com',
    'X-YouTube-Client-Name': '67',
    'X-YouTube-Client-Version': '1.20260401.01.00',
    'X-Goog-AuthUser': auth.authUser || '0',
    Cookie: auth.cookie,
    Authorization: buildSapisidHash(sapisid, 'https://music.youtube.com'),
  };
  if (auth.pageId) headers['X-Goog-PageId'] = auth.pageId;

  const res = await fetch('https://music.youtube.com/youtubei/v1/browse?prettyPrint=false', {
    method: 'POST',
    headers,
    body: JSON.stringify({
      context: {
        client: { clientName: 'WEB_REMIX', clientVersion: '1.20260401.01.00', hl: 'en', gl: 'US' },
        user: { lockedSafetyMode: false },
      },
      browseId: 'FEmusic_liked_playlists',
    }),
  });
  if (!res.ok) return { ok: false, error: `YouTube Music returned HTTP ${res.status}` };
  const json = await res.json();
  const items = [
    ...collectNodes(json, 'musicTwoRowItemRenderer'),
    ...collectNodes(json, 'musicResponsiveListItemRenderer'),
  ];
  const playlists = [];
  const seen = new Set();
  for (const item of items) {
    const browseId =
      item?.navigationEndpoint?.browseEndpoint?.browseId ||
      item?.overlay?.musicItemThumbnailOverlayRenderer?.content?.musicPlayButtonRenderer?.playNavigationEndpoint
        ?.watchPlaylistEndpoint?.playlistId;
    if (!browseId || (!browseId.startsWith('VL') && !browseId.startsWith('PL') && browseId !== 'VLLM' && browseId !== 'LM')) {
      continue;
    }
    const cleanId = browseId.replace(/^VL/, '');
    if (seen.has(cleanId)) continue;
    seen.add(cleanId);
    const title =
      item?.title?.runs?.map((r) => r.text).join('') ||
      item?.flexColumns?.[0]?.musicResponsiveListItemFlexColumnRenderer?.text?.runs?.map((r) => r.text).join('') ||
      '';
    if (!title) continue;
    const subtitle =
      item?.subtitle?.runs?.map((r) => r.text).join('') ||
      item?.flexColumns?.[1]?.musicResponsiveListItemFlexColumnRenderer?.text?.runs?.map((r) => r.text).join('') ||
      '';
    const thumbs =
      item?.thumbnailRenderer?.musicThumbnailRenderer?.thumbnail?.thumbnails ||
      item?.thumbnail?.musicThumbnailRenderer?.thumbnail?.thumbnails ||
      [];
    playlists.push({
      id: cleanId,
      title,
      subtitle,
      trackCount: null,
      thumbnail: thumbs[thumbs.length - 1]?.url || null,
      provider: 'youtube-music',
    });
  }
  return { ok: true, playlists };
}

// ---- Spotify Web Player Pathfinder Engine (immune to api.spotify.com HTTP 429) ----

let spotifyPlaylistsCache = {
  items: null,
  fetchedAt: 0,
};

async function ensureSpotifySessionCookie(authSession) {
  if (!accounts.spotify?.spDc) return;
  try {
    const existing = await authSession.cookies.get({ url: 'https://open.spotify.com', name: 'sp_dc' });
    if (!existing[0]?.value) {
      await authSession.cookies.set({
        url: 'https://open.spotify.com',
        name: 'sp_dc',
        value: accounts.spotify.spDc,
        domain: '.spotify.com',
        path: '/',
        secure: true,
        httpOnly: true,
      });
    }
  } catch {
    // Ignore cookie seed errors
  }
}

function updateSpotifyProfileFromPathfinder(payload) {
  const profile = payload?.data?.me?.profile;
  if (!profile || !accounts.spotify) return false;
  const name = profile.name || profile.username || null;
  const handle = profile.username || '';
  const sources = profile.avatar?.sources || [];
  const avatar = sources[sources.length - 1]?.url || sources[0]?.url || null;
  if (!name && !avatar) return false;
  let changed = false;
  if (name && accounts.spotify.name !== name) {
    accounts.spotify.name = name;
    changed = true;
  }
  if (handle && accounts.spotify.handle !== handle) {
    accounts.spotify.handle = handle;
    changed = true;
  }
  if (avatar && accounts.spotify.avatar !== avatar) {
    accounts.spotify.avatar = avatar;
    changed = true;
  }
  if (changed) saveAccounts();
  return changed;
}

function extractSpotifyLibraryPlaylists(payload) {
  const libItems = payload?.data?.me?.libraryV3?.items || payload?.data?.me?.library?.items;
  if (!Array.isArray(libItems)) return null;
  const out = [];
  const seen = new Set();

  for (const entry of libItems) {
    const item = entry?.item || entry;
    const data = item?.data || item;
    const uri = item?._uri || data?.uri || '';
    const typeName = data?.__typename || '';

    // Liked Songs (PseudoPlaylist / collection)
    if (typeName === 'PseudoPlaylist' || uri.endsWith(':collection')) {
      if (!seen.has('__liked__')) {
        seen.add('__liked__');
        out.unshift({
          id: '__liked__',
          title: data?.name || 'Liked Songs',
          subtitle: 'Spotify · Saved Tracks',
          trackCount: typeof data?.count === 'number' ? data.count : null,
          thumbnail: null,
          provider: 'spotify',
        });
      }
      continue;
    }

    // Standard / Private / Collaborative / Followed Playlist
    const match = uri.match(/spotify:playlist:([A-Za-z0-9]+)/);
    const id = match?.[1];
    if (!id || seen.has(id)) continue;
    const title = data?.name || '';
    if (!title) continue;
    seen.add(id);

    const owner = data?.ownerV2?.data?.name || data?.ownerV2?.data?.username || '';
    const imgSources =
      data?.images?.items?.[0]?.sources ||
      data?.coverArt?.sources ||
      [];
    const thumbnail = imgSources[0]?.url || imgSources[imgSources.length - 1]?.url || null;
    const trackCount =
      typeof data?.content?.totalCount === 'number'
        ? data.content.totalCount
        : typeof data?.totalCount === 'number'
          ? data.totalCount
          : null;

    out.push({
      id,
      title,
      subtitle: owner ? `by ${owner}` : 'Spotify Playlist',
      trackCount,
      thumbnail,
      provider: 'spotify',
    });
  }

  return out;
}

function extractSpotifyTracksFromPathfinder(payload) {
  const tracks = [];
  let title = null;
  let description = '';
  let coverImage = null;
  let totalCount = null;
  let rawItemCount = 0;

  const pushTrackNode = (node) => {
    const t = node?.itemV2?.data || node?.track?.data || node?.data || node;
    if (!t || typeof t !== 'object') return;
    if (t.__typename && t.__typename !== 'Track' && t.__typename !== 'Episode') return;
    const name = typeof t.name === 'string' ? t.name.trim() : '';
    if (!name) return;
    const artistItems = t.artists?.items || t.firstArtist?.items || [];
    const artist = artistItems
      .map((a) => a?.profile?.name || a?.name || '')
      .filter(Boolean)
      .join(', ');
    const album = t.albumOfTrack?.name || null;
    const ms =
      t.trackDuration?.totalMilliseconds ??
      t.duration?.totalMilliseconds ??
      t.duration_ms ??
      null;
    tracks.push({
      title: name,
      artist,
      album,
      durationSec: typeof ms === 'number' && ms > 0 ? Math.round(ms / 1000) : null,
    });
  };

  // Playlist response (fetchPlaylist / fetchPlaylistContents)
  const pl = payload?.data?.playlistV2;
  if (pl) {
    if (typeof pl.name === 'string' && pl.name.trim()) title = pl.name.trim();
    if (typeof pl.description === 'string' && pl.description.trim()) {
      description = pl.description.replace(/<[^>]+>/g, '').trim();
    }
    const imgSources = pl.images?.items?.[0]?.sources || pl.coverArt?.sources || [];
    if (Array.isArray(imgSources) && imgSources.length > 0) {
      coverImage = imgSources[0]?.url || imgSources[imgSources.length - 1]?.url || null;
    }
    if (typeof pl.content?.totalCount === 'number') totalCount = pl.content.totalCount;
    if (Array.isArray(pl.content?.items)) {
      rawItemCount = pl.content.items.length;
      for (const entry of pl.content.items) pushTrackNode(entry);
    }
  }

  // Liked Songs response (fetchLibraryTracks)
  const libTracks = payload?.data?.me?.library?.tracks;
  if (libTracks) {
    title = 'Spotify Liked Songs';
    if (typeof libTracks.totalCount === 'number') totalCount = libTracks.totalCount;
    if (Array.isArray(libTracks.items)) {
      rawItemCount = libTracks.items.length;
      for (const entry of libTracks.items) pushTrackNode(entry);
    }
  }

  return { title, description, coverImage, totalCount, rawItemCount, tracks };
}

async function runSpotifyHiddenObserver(url, { timeoutMs = 11_000, onPathfinder, onTimeout }) {
  const authSession = session.fromPartition('persist:wavly-spotify-auth');
  await ensureSpotifySessionCookie(authSession);

  return new Promise((resolvePromise, rejectPromise) => {
    let settled = false;
    let timer = null;

    const hiddenWin = new BrowserWindow({
      show: false,
      width: 1280,
      height: 820,
      webPreferences: {
        session: authSession,
        preload: join(HERE, 'spotify-preload.cjs'),
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: false,
      },
    });
    hiddenWin.webContents.setUserAgent(CHROME_UA);
    hiddenWin.webContents.setAudioMuted(true);

    const finish = (ok, value) => {
      if (settled) return;
      settled = true;
      if (timer) clearTimeout(timer);
      ipcMain.removeListener('wavly:spotify-pf', onMessage);
      if (!hiddenWin.isDestroyed()) hiddenWin.destroy();
      if (ok) resolvePromise(value);
      else rejectPromise(value);
    };

    const onMessage = (event, msg) => {
      if (settled || hiddenWin.isDestroyed() || event.sender !== hiddenWin.webContents) return;
      try {
        updateSpotifyProfileFromPathfinder(msg?.data);
        onPathfinder(msg?.op || '', msg?.data, {
          win: hiddenWin,
          resolve: (val) => finish(true, val),
          reject: (err) => finish(false, err),
        });
      } catch {
        // Ignore single-packet parse errors
      }
    };

    ipcMain.on('wavly:spotify-pf', onMessage);

    hiddenWin.webContents.on('did-navigate', (_e, navUrl) => {
      if (navUrl.startsWith('https://accounts.spotify.com/')) {
        finish(false, new Error('Spotify session expired. Please sign in to Spotify again in Settings.'));
      }
    });

    timer = setTimeout(async () => {
      if (settled) return;
      try {
        const fallback = onTimeout ? await onTimeout(hiddenWin) : null;
        if (fallback !== null && fallback !== undefined) {
          finish(true, fallback);
        } else {
          finish(false, new Error('Spotify took too long to respond. Click Refresh or reconnect Spotify in Settings.'));
        }
      } catch (err) {
        finish(false, err instanceof Error ? err : new Error('Spotify request timed out.'));
      }
    }, timeoutMs);

    void hiddenWin.loadURL(url).catch((err) => {
      // Ignore ERR_ABORTED from Spotify internal redirects
      if (err && String(err.code || err.message || '').includes('ERR_ABORTED')) return;
      finish(false, err instanceof Error ? err : new Error('Could not open open.spotify.com'));
    });
  });
}

async function signInSpotify() {
  const authSession = session.fromPartition('persist:wavly-spotify-auth');
  await authSession.clearStorageData({ storages: ['cookies'] });
  spotifyPlaylistsCache = { items: null, fetchedAt: 0 };

  return new Promise((resolvePromise) => {
    let settled = false;
    let spDcFound = null;
    let profileFound = null;
    let libraryFound = null;
    let captureTimer = null;

    const authWin = new BrowserWindow({
      parent: mainWindow || undefined,
      modal: false,
      title: 'Sign in with Spotify — Wavly',
      width: 520,
      height: 700,
      backgroundColor: '#09090D',
      autoHideMenuBar: true,
      webPreferences: {
        session: authSession,
        preload: join(HERE, 'spotify-preload.cjs'),
        contextIsolation: true,
        nodeIntegration: false,
        sandbox: false,
      },
    });

    authWin.webContents.setUserAgent(CHROME_UA);

    const finish = (result) => {
      if (settled) return;
      settled = true;
      if (captureTimer) clearTimeout(captureTimer);
      ipcMain.removeListener('wavly:spotify-pf', onPf);
      if (!authWin.isDestroyed()) authWin.close();
      resolvePromise(result);
    };

    const finalize = () => {
      if (settled || !spDcFound) return;
      accounts.spotify = {
        spDc: spDcFound,
        name: profileFound?.name || 'Spotify',
        handle: profileFound?.handle || '',
        avatar: profileFound?.avatar || null,
      };
      saveAccounts();
      if (libraryFound) {
        spotifyPlaylistsCache = { items: libraryFound, fetchedAt: Date.now() };
      }
      finish({ ok: true, profile: summarizeAccounts().spotify });
    };

    const onPf = (event, msg) => {
      if (settled || authWin.isDestroyed() || event.sender !== authWin.webContents) return;
      const p = msg?.data?.data?.me?.profile;
      if (p && (p.name || p.username)) {
        const sources = p.avatar?.sources || [];
        profileFound = {
          name: p.name || p.username,
          handle: p.username || '',
          avatar: sources[sources.length - 1]?.url || sources[0]?.url || null,
        };
      }
      const lib = extractSpotifyLibraryPlaylists(msg?.data);
      if (lib && lib.length > 0) {
        libraryFound = lib;
      }
      if (spDcFound && profileFound && libraryFound) {
        finalize();
      }
    };

    ipcMain.on('wavly:spotify-pf', onPf);

    const tryCapture = async () => {
      if (settled || authWin.isDestroyed()) return;
      const url = authWin.webContents.getURL();
      if (!url.startsWith('https://open.spotify.com')) return;
      try {
        const cookies = await authSession.cookies.get({ url: 'https://open.spotify.com', name: 'sp_dc' });
        const spDc = cookies[0]?.value;
        if (!spDc) return;
        spDcFound = spDc;
        if (profileFound && libraryFound) {
          finalize();
        } else if (!captureTimer) {
          captureTimer = setTimeout(() => finalize(), 4500);
        }
      } catch {
        // Wait for Spotify redirects to settle
      }
    };

    authWin.webContents.on('did-finish-load', () => void tryCapture());
    authWin.webContents.on('did-navigate', () => void tryCapture());
    authWin.on('closed', () => {
      if (!settled) {
        settled = true;
        if (captureTimer) clearTimeout(captureTimer);
        ipcMain.removeListener('wavly:spotify-pf', onPf);
        resolvePromise({ ok: false, error: 'Sign-in cancelled' });
      }
    });

    void authWin.loadURL('https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F');
  });
}

async function fetchSpotifyPlaylists() {
  if (!accounts.spotify?.spDc) return { ok: false, error: 'Not signed in to Spotify' };
  if (spotifyPlaylistsCache.items && Date.now() - spotifyPlaylistsCache.fetchedAt < 2 * 60 * 1000) {
    return { ok: true, playlists: spotifyPlaylistsCache.items };
  }

  try {
    let bestList = null;
    const playlists = await runSpotifyHiddenObserver('https://open.spotify.com/', {
      timeoutMs: 10_000,
      onPathfinder: (_op, data, ctx) => {
        const parsed = extractSpotifyLibraryPlaylists(data);
        if (parsed) {
          bestList = parsed;
          if (parsed.length > 0) {
            // Wait a tiny beat so profileAttributes can also settle if in flight
            setTimeout(() => ctx.resolve(bestList), 450);
          }
        }
      },
      onTimeout: async (win) => {
        if (bestList) return bestList;
        // DOM fallback: read playlist links directly from Spotify's rendered sidebar
        const domItems = await win.webContents
          .executeJavaScript(`
            (function() {
              const seen = new Set();
              const out = [];
              if (document.querySelector('a[href*="/collection/tracks"]')) {
                seen.add('__liked__');
                out.push({ id: '__liked__', title: 'Liked Songs', subtitle: 'Spotify · Saved Tracks', trackCount: null, thumbnail: null, provider: 'spotify' });
              }
              for (const a of document.querySelectorAll('a[href*="/playlist/"]')) {
                const m = (a.getAttribute('href') || '').match(/\\/playlist\\/([A-Za-z0-9]+)/);
                if (!m || seen.has(m[1])) continue;
                const text = (a.textContent || a.getAttribute('aria-label') || '').trim();
                if (!text) continue;
                seen.add(m[1]);
                const img = a.closest('[role="listitem"], li, div')?.querySelector('img')?.src || null;
                out.push({ id: m[1], title: text.split('\\n')[0].trim(), subtitle: 'Spotify Playlist', trackCount: null, thumbnail: img, provider: 'spotify' });
              }
              return out;
            })()
          `)
          .catch(() => []);
        return Array.isArray(domItems) && domItems.length > 0 ? domItems : [];
      },
    });

    spotifyPlaylistsCache = { items: playlists, fetchedAt: Date.now() };
    return { ok: true, playlists };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : 'Could not load Spotify playlists' };
  }
}

async function fetchSpotifyPlaylistTracks(playlistId) {
  if (!accounts.spotify?.spDc) return { ok: false, error: 'Not signed in to Spotify' };
  const isLiked = playlistId === '__liked__';
  const targetUrl = isLiked
    ? 'https://open.spotify.com/collection/tracks'
    : `https://open.spotify.com/playlist/${encodeURIComponent(playlistId)}`;

  const MAX_TRACKS = 2000;

  try {
    let playlistTitle = isLiked ? 'Spotify Liked Songs' : 'Imported Spotify Playlist';
    let playlistDescription = '';
    let playlistCover = null;
    let totalExpected = null;
    let rawSeenCount = 0;
    const collected = [];
    const seenKeys = new Set();
    let paginating = false;
    let resolveTimer = null;

    const ingestPayload = (data) => {
      const extracted = extractSpotifyTracksFromPathfinder(data);
      if (extracted.title) playlistTitle = extracted.title;
      if (extracted.description && !playlistDescription) playlistDescription = extracted.description;
      if (extracted.coverImage && !playlistCover) playlistCover = extracted.coverImage;
      if (typeof extracted.totalCount === 'number' && extracted.totalCount > 0) {
        totalExpected = Math.min(extracted.totalCount, MAX_TRACKS);
      }
      let added = 0;
      for (const t of extracted.tracks) {
        const key = `${t.title.toLowerCase()}|${t.artist.toLowerCase()}`;
        if (seenKeys.has(key)) continue;
        seenKeys.add(key);
        collected.push(t);
        added++;
      }
      return { added, rawItemCount: extracted.rawItemCount };
    };

    const preferredOps = isLiked
      ? ['fetchLibraryTracks']
      : ['fetchPlaylistContents', 'fetchPlaylist'];

    const paginateAllRemaining = async (win, ctx) => {
      if (paginating) return;
      paginating = true;
      if (resolveTimer) {
        clearTimeout(resolveTimer);
        resolveTimer = null;
      }

      const pageSize = isLiked ? 50 : 100;
      let offset = Math.max(rawSeenCount, collected.length);
      let reachedEnd = false;

      // Primary path: directly call Spotify's own live Pathfinder endpoint using the authenticated page's
      // captured Authorization + client-token + persistedQuery hash, stepping offset until totalExpected.
      for (let page = 0; page < 30; page++) {
        if (win.isDestroyed()) break;
        if (totalExpected !== null && offset >= totalExpected) {
          reachedEnd = true;
          break;
        }
        if (collected.length >= MAX_TRACKS) {
          reachedEnd = true;
          break;
        }

        const res = await win.webContents
          .executeJavaScript(
            `window.__wavlyFetchSpotifyPage(${JSON.stringify(preferredOps)}, ${offset}, ${pageSize})`,
          )
          .catch(() => null);

        if (!res || !res.ok || !res.data) {
          break;
        }
        const { rawItemCount } = ingestPayload(res.data);
        if (rawItemCount <= 0) {
          reachedEnd = true;
          break;
        }
        offset += rawItemCount;
        if (totalExpected !== null && offset >= totalExpected) {
          reachedEnd = true;
          break;
        }
      }

      // Fallback path: if Spotify rejected direct Pathfinder pagination or stopped short, scroll the virtualized
      // tracklist iteratively until all tracks load or 3 consecutive scrolls yield zero new tracks.
      if (!reachedEnd && totalExpected !== null && collected.length < totalExpected && !win.isDestroyed()) {
        let staleRounds = 0;
        for (let step = 0; step < 35 && staleRounds < 3; step++) {
          if (win.isDestroyed() || collected.length >= totalExpected || collected.length >= MAX_TRACKS) break;
          const before = collected.length;
          await win.webContents
            .executeJavaScript(`
              (function(){
                const candidates = [
                  document.querySelector('[data-overlayscrollbars-viewport]'),
                  document.querySelector('.main-view-container__scroll-node-child')?.parentElement,
                  document.querySelector('main')?.parentElement,
                  document.scrollingElement
                ].filter(Boolean);
                for (const el of candidates) {
                  el.scrollTop = Math.min(el.scrollHeight, el.scrollTop + Math.max(900, el.clientHeight * 1.4));
                }
              })()
            `)
            .catch(() => {});
          await new Promise((r) => setTimeout(r, 650));
          if (collected.length === before) staleRounds++;
          else staleRounds = 0;
        }
      }

      ctx.resolve({
        title: playlistTitle,
        description: playlistDescription,
        coverImage: playlistCover,
        tracks: collected,
      });
    };

    const result = await runSpotifyHiddenObserver(targetUrl, {
      timeoutMs: 45_000,
      onPathfinder: (_op, data, ctx) => {
        const { rawItemCount } = ingestPayload(data);
        if (rawItemCount > 0 && !paginating) {
          rawSeenCount = Math.max(rawSeenCount, rawItemCount);
        }

        if (collected.length === 0 || paginating) return;

        if (totalExpected !== null && collected.length >= totalExpected) {
          if (resolveTimer) clearTimeout(resolveTimer);
          ctx.resolve({
            title: playlistTitle,
            description: playlistDescription,
            coverImage: playlistCover,
            tracks: collected,
          });
          return;
        }

        if (totalExpected !== null && totalExpected > collected.length) {
          // Give Spotify's initial burst 350ms to finish (in case fetchPlaylistContents fires right after fetchPlaylist),
          // then paginate every remaining page directly via Pathfinder.
          if (resolveTimer) clearTimeout(resolveTimer);
          resolveTimer = setTimeout(() => {
            void paginateAllRemaining(ctx.win, ctx);
          }, 350);
          return;
        }

        if (resolveTimer) clearTimeout(resolveTimer);
        resolveTimer = setTimeout(() => {
          ctx.resolve({
            title: playlistTitle,
            description: playlistDescription,
            coverImage: playlistCover,
            tracks: collected,
          });
        }, 1800);
      },
      onTimeout: async () => {
        if (collected.length > 0) {
          return {
            title: playlistTitle,
            description: playlistDescription,
            coverImage: playlistCover,
            tracks: collected,
          };
        }
        return null;
      },
    });

    return {
      ok: true,
      title: result.title,
      description: result.description || '',
      coverImage: result.coverImage || null,
      tracks: result.tracks,
    };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : 'Failed to fetch Spotify playlist tracks' };
  }
}

function resolveDistDir() {
  if (app.isPackaged) {
    return join(process.resourcesPath, 'web-dist');
  }
  return resolve(HERE, '../web/app/dist');
}

function startEmbeddedServer(distDir) {
  return new Promise((resolvePromise, reject) => {
    const server = createServer((req, res) => {
      void handleWavlyProxy(req, res, () => {
        const reqPath = (req.url || '/').split('?')[0];
        const clean = reqPath === '/' ? 'index.html' : reqPath.replace(/^\/+/, '');
        let filePath = resolve(distDir, clean);
        if (!filePath.startsWith(distDir) || !existsSync(filePath) || statSync(filePath).isDirectory()) {
          filePath = join(distDir, 'index.html');
        }
        const ext = extname(filePath).toLowerCase();
        res.setHeader('Content-Type', MIME[ext] || 'application/octet-stream');
        createReadStream(filePath).pipe(res);
      });
    });

    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      const port = typeof addr === 'object' && addr ? addr.port : 5173;
      resolvePromise({ server, url: `http://127.0.0.1:${port}` });
    });
  });
}

let mainWindow = null;
let embeddedServer = null;
let thumbarIcons = null;
let lastPlayerState = {
  hasTrack: false,
  playing: false,
  liked: false,
  title: '',
  artist: '',
};
let lastThumbarKey = '';
let lastWindowTitle = '';

function loadThumbarIcons() {
  if (thumbarIcons) return thumbarIcons;
  const dir = join(HERE, 'resources', 'thumbar');
  // Read via fs buffer so packaged app.asar icons always decode cleanly to NativeImage on Windows.
  const read = (name) => {
    const filePath = join(dir, name);
    try {
      return nativeImage.createFromBuffer(readFileSync(filePath));
    } catch {
      return nativeImage.createFromPath(filePath);
    }
  };
  thumbarIcons = {
    like: read('like.png'),
    liked: read('liked.png'),
    prev: read('prev.png'),
    play: read('play.png'),
    pause: read('pause.png'),
    next: read('next.png'),
  };
  return thumbarIcons;
}

function sendMediaCommand(cmd) {
  if (!mainWindow || mainWindow.isDestroyed() || mainWindow.webContents.isDestroyed()) return;
  mainWindow.webContents.send('wavly:media-command', cmd);
}

/** Updates Windows Taskbar hover preview thumbnail buttons (Spotify-style media controls). */
function updateTaskbarControls(nextState, { force = false } = {}) {
  if (nextState && typeof nextState === 'object') {
    lastPlayerState = {
      hasTrack: Boolean(nextState.hasTrack),
      playing: Boolean(nextState.playing),
      liked: Boolean(nextState.liked),
      title: typeof nextState.title === 'string' ? nextState.title : '',
      artist: typeof nextState.artist === 'string' ? nextState.artist : '',
    };
  }
  if (!mainWindow || mainWindow.isDestroyed()) return;

  const { hasTrack, playing, liked, title, artist } = lastPlayerState;
  const nextTitle =
    hasTrack && title
      ? `${title}${artist ? ` — ${artist}` : ''} · Wavly`
      : 'Wavly — Music, effortlessly fluid.';
  if (force || nextTitle !== lastWindowTitle) {
    lastWindowTitle = nextTitle;
    mainWindow.setTitle(nextTitle);
  }

  if (process.platform !== 'win32') return;
  const thumbarKey = `${hasTrack ? 1 : 0}|${playing ? 1 : 0}|${liked ? 1 : 0}`;
  if (!force && thumbarKey === lastThumbarKey) return;
  lastThumbarKey = thumbarKey;

  const icons = loadThumbarIcons();
  // IMPORTANT: Electron's C++ GetThumbarButtonFlags (taskbar_host.cc) rejects the string "enabled"
  // and aborts SetThumbarButtons while clearing callback_map_. An empty flags array = THBF_ENABLED!
  const buttonFlags = hasTrack ? [] : ['disabled'];

  mainWindow.setThumbarButtons([
    {
      tooltip: liked ? 'Remove from Liked Songs' : 'Add to Liked Songs',
      icon: liked ? icons.liked : icons.like,
      flags: buttonFlags,
      click: () => sendMediaCommand('toggle-like'),
    },
    {
      tooltip: 'Previous',
      icon: icons.prev,
      flags: buttonFlags,
      click: () => sendMediaCommand('previous'),
    },
    {
      tooltip: playing ? 'Pause' : 'Play',
      icon: playing ? icons.pause : icons.play,
      flags: buttonFlags,
      click: () => sendMediaCommand('play-pause'),
    },
    {
      tooltip: 'Next',
      icon: icons.next,
      flags: buttonFlags,
      click: () => sendMediaCommand('next'),
    },
  ]);
}

async function createWindow() {
  nativeTheme.themeSource = 'dark';
  process.env.WAVLY_APP_VERSION = app.getVersion();
  loadAccounts();

  const devUrl = process.env.WAVLY_DEV_URL;
  let targetUrl = devUrl;

  if (!targetUrl) {
    const distDir = resolveDistDir();
    if (!existsSync(join(distDir, 'index.html'))) {
      throw new Error(
        `Wavly web build not found at ${distDir}. Run "corepack pnpm --dir web --filter @wavly/app build" first.`,
      );
    }
    const started = await startEmbeddedServer(distDir);
    embeddedServer = started.server;
    targetUrl = started.url;
  }

  mainWindow = new BrowserWindow({
    title: 'Wavly — Music, effortlessly fluid.',
    width: 1360,
    height: 860,
    minWidth: 920,
    minHeight: 600,
    backgroundColor: '#09090D',
    icon: join(HERE, 'resources', process.platform === 'win32' ? 'icon.ico' : 'icon.png'),
    autoHideMenuBar: true,
    show: false,
    webPreferences: {
      preload: join(HERE, 'preload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      spellcheck: false,
      backgroundThrottling: false,
    },
  });

  mainWindow.once('ready-to-show', () => {
    mainWindow?.show();
    updateTaskbarControls(lastPlayerState, { force: true });
  });

  mainWindow.on('show', () => {
    updateTaskbarControls(lastPlayerState, { force: true });
  });

  mainWindow.on('restore', () => {
    updateTaskbarControls(lastPlayerState, { force: true });
  });

  // Trim spare JS bytecode caches while minimized to keep RAM footprint lean.
  mainWindow.on('minimize', () => {
    void mainWindow?.webContents.session.clearCodeCaches({}).catch(() => undefined);
  });

  mainWindow.webContents.setWindowOpenHandler(({ url }) => {
    if (url.startsWith('http://127.0.0.1:') || url.startsWith('http://localhost:')) {
      return { action: 'allow' };
    }
    void shell.openExternal(url);
    return { action: 'deny' };
  });

  await mainWindow.loadURL(`${targetUrl}/home`);
}

// ---- IPC Handlers ----

ipcMain.on('wavly:player-state', (_event, state) => {
  updateTaskbarControls(state);
});

ipcMain.handle('wavly:open-external', async (_event, rawUrl) => {
  try {
    const parsed = new URL(String(rawUrl));
    if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return false;
    await shell.openExternal(parsed.toString());
    return true;
  } catch {
    return false;
  }
});

ipcMain.handle('wavly:check-update', async () => {
  try {
    const res = await fetch('https://wavly-web.vercel.app/api/download?info=1', {
      headers: { 'User-Agent': 'Wavly-Desktop/' + app.getVersion() },
    });
    if (res.ok) {
      const data = await res.json();
      if (data?.version) {
        return { ok: true, version: String(data.version), publishedAt: data.publishedAt ?? null };
      }
    }
  } catch {
    // Fall back directly to GitHub Releases API below
  }
  try {
    const gh = await fetch('https://api.github.com/repos/Sekiyyyyy/Wavly/releases/latest', {
      headers: { 'User-Agent': 'Wavly-Desktop/' + app.getVersion(), Accept: 'application/vnd.github+json' },
    });
    if (!gh.ok) return { ok: false, error: `HTTP ${gh.status}` };
    const rel = await gh.json();
    const version = String(rel?.tag_name || '').replace(/^v/i, '').trim();
    if (!version) return { ok: false, error: 'Release tag missing' };
    return { ok: true, version, publishedAt: rel?.published_at ?? null };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : 'Unable to check updates' };
  }
});

ipcMain.handle('wavly:accounts:get', () => summarizeAccounts());
ipcMain.handle('wavly:auth:ytm-signin', () => signInYoutubeMusic());
ipcMain.handle('wavly:auth:ytm-signout', () => {
  accounts.youtubeMusic = null;
  setYoutubeMusicAuth(null);
  saveAccounts();
  return { ok: true };
});
ipcMain.handle('wavly:ytm:playlists', () => fetchYoutubePlaylists());

ipcMain.handle('wavly:auth:spotify-signin', () => signInSpotify());
ipcMain.handle('wavly:auth:spotify-signout', () => {
  accounts.spotify = null;
  spotifyPlaylistsCache = { items: null, fetchedAt: 0 };
  saveAccounts();
  return { ok: true };
});
ipcMain.handle('wavly:spotify:playlists', () => fetchSpotifyPlaylists());
ipcMain.handle('wavly:spotify:playlist-tracks', (_event, playlistId) => fetchSpotifyPlaylistTracks(String(playlistId)));

app.on('second-instance', () => {
  if (!mainWindow) return;
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.focus();
});

app.whenReady().then(() => {
  if (!gotLock) return;
  void createWindow();

  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) void createWindow();
  });
});

app.on('window-all-closed', () => {
  embeddedServer?.close();
  if (process.platform !== 'darwin') app.quit();
});
