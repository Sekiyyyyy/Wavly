import { app, BrowserWindow, ipcMain, nativeImage, nativeTheme, shell } from 'electron';
import { createServer } from 'node:http';
import { createReadStream, existsSync, statSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { handleWavlyProxy } from './proxy.mjs';

const HERE = fileURLToPath(new URL('.', import.meta.url));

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

/** Updates Windows Taskbar hover preview thumbnail buttons (Spotify-style media controls). */
function updateTaskbarControls({ hasTrack = false, playing = false, liked = false, title = '', artist = '' } = {}) {
  if (!mainWindow || mainWindow.isDestroyed()) return;

  if (hasTrack && title) {
    mainWindow.setTitle(`${title}${artist ? ` — ${artist}` : ''} · Wavly`);
  } else {
    mainWindow.setTitle('Wavly — Music, effortlessly fluid.');
  }

  if (process.platform !== 'win32') return;
  const icons = loadThumbarIcons();
  const disabledFlag = hasTrack ? [] : ['disabled'];

  mainWindow.setThumbarButtons([
    {
      tooltip: liked ? 'Remove from Liked Songs' : 'Add to Liked Songs',
      icon: liked ? icons.liked : icons.like,
      flags: disabledFlag,
      click: () => mainWindow?.webContents.send('wavly:media-command', 'toggle-like'),
    },
    {
      tooltip: 'Previous',
      icon: icons.prev,
      flags: disabledFlag,
      click: () => mainWindow?.webContents.send('wavly:media-command', 'previous'),
    },
    {
      tooltip: playing ? 'Pause' : 'Play',
      icon: playing ? icons.pause : icons.play,
      flags: disabledFlag,
      click: () => mainWindow?.webContents.send('wavly:media-command', 'play-pause'),
    },
    {
      tooltip: 'Next',
      icon: icons.next,
      flags: disabledFlag,
      click: () => mainWindow?.webContents.send('wavly:media-command', 'next'),
    },
  ]);
}

async function createWindow() {
  nativeTheme.themeSource = 'dark';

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
      preload: join(HERE, 'preload.mjs'),
      contextIsolation: true,
      nodeIntegration: false,
      spellcheck: false,
      backgroundThrottling: false,
    },
  });

  mainWindow.once('ready-to-show', () => {
    mainWindow?.show();
    updateTaskbarControls();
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

ipcMain.on('wavly:player-state', (_event, state) => {
  updateTaskbarControls(state);
});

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
