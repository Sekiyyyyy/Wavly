import { app, BrowserWindow, nativeTheme, shell } from 'electron';
import { createServer } from 'node:http';
import { createReadStream, existsSync, statSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { handleWavlyProxy } from './proxy.mjs';

const HERE = fileURLToPath(new URL('.', import.meta.url));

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

async function createWindow() {
  nativeTheme.themeSource = 'dark';

  const devUrl = process.env.WAVLY_DEV_URL;
  let targetUrl = devUrl;

  if (!targetUrl) {
    const distDir = resolveDistDir();
    if (!existsSync(join(distDir, 'index.html'))) {
      throw new Error(
        `Wavly web build not found at ${distDir}. Run "pnpm --dir web --filter @wavly/app build" first.`,
      );
    }
    const started = await startEmbeddedServer(distDir);
    embeddedServer = started.server;
    targetUrl = started.url;
  }

  mainWindow = new BrowserWindow({
    title: 'Wavly — Music, effortlessly fluid.',
    width: 1320,
    height: 840,
    minWidth: 900,
    minHeight: 600,
    backgroundColor: '#09090D',
    icon: join(HERE, 'resources', process.platform === 'win32' ? 'icon.ico' : 'icon.png'),
    autoHideMenuBar: true,
    show: false,
    webPreferences: {
      preload: join(HERE, 'preload.mjs'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });

  mainWindow.once('ready-to-show', () => {
    mainWindow?.show();
  });

  // Open external links (GitHub, Releases, etc.) in the user's default OS browser
  mainWindow.webContents.setWindowOpenHandler(({ url }) => {
    if (url.startsWith('http://127.0.0.1:') || url.startsWith('http://localhost:')) {
      return { action: 'allow' };
    }
    void shell.openExternal(url);
    return { action: 'deny' };
  });

  await mainWindow.loadURL(`${targetUrl}/home`);
}

app.whenReady().then(() => {
  void createWindow();

  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) void createWindow();
  });
});

app.on('window-all-closed', () => {
  embeddedServer?.close();
  if (process.platform !== 'darwin') app.quit();
});
