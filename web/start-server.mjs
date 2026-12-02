import { createServer } from 'node:http';
import { createReadStream, existsSync, statSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { handleWavlyDownload } from './app/wavlyDownload.mjs';
import { handleWavlyProxy } from './app/wavlyProxy.mjs';

const ROOT = fileURLToPath(new URL('.', import.meta.url));
const DIST = resolve(ROOT, 'app/dist');
const PORT = Number(process.env.PORT || 5173);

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
  '.zip': 'application/zip',
  '.webmanifest': 'application/manifest+json',
};

const server = createServer((req, res) => {
  void handleWavlyDownload(req, res, () => {
    void handleWavlyProxy(req, res, () => {
      const reqPath = (req.url || '/').split('?')[0];
      const clean = reqPath === '/' ? 'index.html' : reqPath.replace(/^\/+/, '');
      let filePath = resolve(DIST, clean);
      if (!filePath.startsWith(DIST) || !existsSync(filePath) || statSync(filePath).isDirectory()) {
        filePath = join(DIST, 'index.html');
      }
      const ext = extname(filePath).toLowerCase();
      res.setHeader('Content-Type', MIME[ext] || 'application/octet-stream');
      if (ext === '.zip') {
        res.setHeader('Content-Disposition', `attachment; filename="${filePath.split(/[\\/]/).pop()}"`);
      }
      createReadStream(filePath).pipe(res);
    });
  });
});

server.listen(PORT, '127.0.0.1', () => {
  console.log(`\n  Wavly Web (Direct Stream Mode) ready at http://localhost:${PORT}\n`);
});
