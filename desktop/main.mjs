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
  const items = collectNodes(json, 'musicTwoRowItemRenderer');
  const playlists = [];
  const seen = new Set();
  for (const item of items) {
    const browseId = item?.navigationEndpoint?.browseEndpoint?.browseId;
    if (!browseId || (!browseId.startsWith('VL') && !browseId.startsWith('PL') && browseId !== 'VLLM')) continue;
    if (seen.has(browseId)) continue;
    seen.add(browseId);
    const title = item?.title?.runs?.map((r) => r.text).join('') || '';
    if (!title) continue;
    const subtitle = item?.subtitle?.runs?.map((r) => r.text).join('') || '';
    const thumbs = item?.thumbnailRenderer?.musicThumbnailRenderer?.thumbnail?.thumbnails || [];
    playlists.push({
      id: browseId.replace(/^VL/, ''),
      title,
      subtitle,
      trackCount: null,
      thumbnail: thumbs[thumbs.length - 1]?.url || null,
      provider: 'youtube-music',
    });
  }
  return { ok: true, playlists };
}

async function getSpotifyWebToken(spDc) {
  const res = await fetch('https://open.spotify.com/get_access_token?reason=transport&productType=web_player', {
    headers: {
      'User-Agent': CHROME_UA,
      Cookie: `sp_dc=${spDc}`,
      Accept: 'application/json',
    },
  });
  if (!res.ok) throw new Error(`Spotify token request failed (HTTP ${res.status})`);
  const data = await res.json();
  if (!data?.accessToken) throw new Error('Spotify session expired. Please sign in again.');
  return data.accessToken;
}

async function signInSpotify() {
  const authSession = session.fromPartition('persist:wavly-spotify-auth');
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
      title: 'Sign in with Spotify — Wavly',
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
      if (!url.startsWith('https://open.spotify.com')) return;
      try {
        const cookies = await authSession.cookies.get({ url: 'https://open.spotify.com', name: 'sp_dc' });
        const spDc = cookies[0]?.value;
        if (!spDc) return;

        let name = 'Spotify User';
        let handle = '';
        let avatar = null;
        try {
          const token = await getSpotifyWebToken(spDc);
          const meRes = await fetch('https://api.spotify.com/v1/me', {
            headers: { Authorization: `Bearer ${token}`, 'User-Agent': CHROME_UA },
          });
          if (meRes.ok) {
            const me = await meRes.json();
            name = me.display_name || me.id || name;
            handle = me.email || me.id || '';
            avatar = me.images?.[0]?.url || null;
          }
        } catch {
          // Keep default profile label if Spotify limits /v1/me
        }

        accounts.spotify = { spDc, name, handle, avatar };
        saveAccounts();
        finish({ ok: true, profile: summarizeAccounts().spotify });
      } catch {
        // Continue waiting for login flow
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

    void authWin.loadURL('https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F');
  });
}

async function fetchSpotifyPlaylists() {
  if (!accounts.spotify?.spDc) return { ok: false, error: 'Not signed in to Spotify' };
  try {
    const token = await getSpotifyWebToken(accounts.spotify.spDc);
    const res = await fetch('https://api.spotify.com/v1/me/playlists?limit=50', {
      headers: { Authorization: `Bearer ${token}`, 'User-Agent': CHROME_UA },
    });
    if (!res.ok) return { ok: false, error: `Spotify returned HTTP ${res.status}` };
    const data = await res.json();
    const playlists = (data.items || [])
      .filter((p) => p && p.id && p.name)
      .map((p) => ({
        id: p.id,
        title: p.name,
        subtitle: p.owner?.display_name ? `by ${p.owner.display_name}` : 'Spotify Playlist',
        trackCount: p.tracks?.total ?? null,
        thumbnail: p.images?.[0]?.url || null,
        provider: 'spotify',
      }));
    return { ok: true, playlists };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : 'Could not load Spotify playlists' };
  }
}

async function fetchSpotifyPlaylistTracks(playlistId) {
  if (!accounts.spotify?.spDc) return { ok: false, error: 'Not signed in to Spotify' };
  try {
    const token = await getSpotifyWebToken(accounts.spotify.spDc);
    const plRes = await fetch(
      `https://api.spotify.com/v1/playlists/${encodeURIComponent(playlistId)}?fields=name,tracks(items(track(name,duration_ms,album(name),artists(name))),next)`,
      { headers: { Authorization: `Bearer ${token}`, 'User-Agent': CHROME_UA } },
    );
    if (!plRes.ok) return { ok: false, error: `Spotify returned HTTP ${plRes.status}` };
    const pl = await plRes.json();
    const tracks = [];
    const pushItems = (items) => {
      for (const entry of items || []) {
        const t = entry?.track;
        if (!t?.name) continue;
        tracks.push({
          title: t.name,
          artist: (t.artists || []).map((a) => a.name).filter(Boolean).join(', '),
          album: t.album?.name || null,
          durationSec: t.duration_ms ? Math.round(t.duration_ms / 1000) : null,
        });
      }
    };
    pushItems(pl.tracks?.items);
    let nextUrl = pl.tracks?.next;
    let pages = 1;
    while (nextUrl && pages < 5) {
      const nextRes = await fetch(nextUrl, {
        headers: { Authorization: `Bearer ${token}`, 'User-Agent': CHROME_UA },
      });
      if (!nextRes.ok) break;
      const nextPage = await nextRes.json();
      pushItems(nextPage.items);
      nextUrl = nextPage.next;
      pages++;
    }
    return { ok: true, title: pl.name || 'Imported Spotify Playlist', tracks };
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
  const read = (name) => nativeImage.createFromPath(join(dir, name));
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
  const buttonFlags = hasTrack ? ['enabled'] : ['disabled'];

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
