import crypto from 'node:crypto';
import http from 'node:http';
import https from 'node:https';

/**
 * Built-in Wavly Direct Proxy middleware (Electron Desktop).
 *
 * Supports optional authenticated YouTube Music session injection (when the
 * user signs in via Wavly Desktop's native Google/YT Music login window) plus
 * allowlisted multi-platform playlist import & scrobble hosts.
 */

const ALLOWED_EXACT_HOSTS = new Set([
  'music.youtube.com',
  'www.youtube.com',
  'youtube.com',
  'jnn-pa.googleapis.com',
  'translate.googleapis.com',
  'open.spotify.com',
  'api-partner.spotify.com',
  'music.apple.com',
  'api.deezer.com',
  'www.deezer.com',
  'deezer.com',
  'soundcloud.com',
  'api.listenbrainz.org',
  'www.last.fm',
  'ws.audioscrobbler.com',
  'wavly-web.vercel.app',
]);

let ytMusicAuth = null;

/** Sets or clears the signed-in YouTube Music cookie session for desktop proxy requests. */
export function setYoutubeMusicAuth(auth) {
  ytMusicAuth = auth && auth.cookie ? auth : null;
}

function extractSapisid(cookieHeader) {
  if (!cookieHeader) return null;
  const jar = new Map();
  for (const entry of cookieHeader.split(';')) {
    const idx = entry.indexOf('=');
    if (idx <= 0) continue;
    const name = entry.slice(0, idx).trim();
    const value = entry.slice(idx + 1).trim();
    if (name && value) jar.set(name, value);
  }
  return jar.get('SAPISID') || jar.get('__Secure-3PAPISID') || jar.get('__Secure-1PAPISID') || null;
}

export function buildSapisidHash(sapisid, origin = 'https://music.youtube.com') {
  const ts = Math.floor(Date.now() / 1000);
  const digest = crypto.createHash('sha1').update(`${ts} ${sapisid} ${origin}`).digest('hex');
  return `SAPISIDHASH ${ts}_${digest}`;
}

const MAX_HEADER_SIZE = 256 * 1024;
const MAX_REDIRECTS = 5;

function isAllowedHost(hostname) {
  const host = hostname.toLowerCase();
  if (ALLOWED_EXACT_HOSTS.has(host)) return true;
  if (host.endsWith('.googlevideo.com') || host === 'googlevideo.com') return true;
  return false;
}

function buildUpstreamHeaders(targetUrl, reqHeaders, bodyLength) {
  const headers = {};
  const host = targetUrl.hostname.toLowerCase();

  for (const key of ['range', 'accept', 'accept-language', 'accept-encoding', 'content-type', 'x-goog-api-key', 'x-user-agent', 'authorization', 'app-platform']) {
    const val = reqHeaders[key];
    if (typeof val === 'string' && val.length > 0) {
      headers[key] = val;
    }
  }

  headers['user-agent'] =
    typeof reqHeaders['user-agent'] === 'string' && reqHeaders['user-agent']
      ? reqHeaders['user-agent']
      : 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36';

  if (bodyLength !== undefined) {
    headers['content-length'] = String(bodyLength);
  }

  if (host === 'music.youtube.com') {
    headers['origin'] = 'https://music.youtube.com';
    headers['referer'] = 'https://music.youtube.com/';
    headers['x-origin'] = 'https://music.youtube.com';
    if (ytMusicAuth?.cookie) {
      headers['cookie'] = ytMusicAuth.cookie;
      headers['x-goog-authuser'] = ytMusicAuth.authUser || '0';
      if (ytMusicAuth.pageId) {
        headers['x-goog-pageid'] = ytMusicAuth.pageId;
      }
      const sapisid = extractSapisid(ytMusicAuth.cookie);
      if (sapisid) {
        headers['authorization'] = buildSapisidHash(sapisid, 'https://music.youtube.com');
      }
    }
  } else if (host === 'www.youtube.com' || host === 'youtube.com' || host === 'jnn-pa.googleapis.com') {
    headers['origin'] = 'https://www.youtube.com';
    headers['referer'] = 'https://www.youtube.com/';
    headers['x-origin'] = 'https://www.youtube.com';
  } else if (host.endsWith('.googlevideo.com') || host === 'googlevideo.com') {
    // Rule 7 parity: VISIONOS direct URLs must carry NO Origin or Referer (403 otherwise)
    const isVisionOs = targetUrl.searchParams.get('c') === 'VISIONOS';
    if (!isVisionOs) {
      headers['origin'] = 'https://www.youtube.com';
      headers['referer'] = 'https://www.youtube.com/';
    }
  }

  return headers;
}

async function readBody(req) {
  const chunks = [];
  for await (const chunk of req) {
    chunks.push(typeof chunk === 'string' ? Buffer.from(chunk) : chunk);
  }
  return chunks.length ? Buffer.concat(chunks) : undefined;
}

const HOP_BY_HOP = new Set([
  'connection',
  'keep-alive',
  'proxy-authenticate',
  'proxy-authorization',
  'te',
  'trailers',
  'transfer-encoding',
  'upgrade',
  'set-cookie',
]);

function requestUpstream(targetUrl, method, reqHeaders, body, redirectsLeft = MAX_REDIRECTS) {
  return new Promise((resolve, reject) => {
    let settled = false;
    const client = targetUrl.protocol === 'https:' ? https : http;
    const headers = buildUpstreamHeaders(targetUrl, reqHeaders, body ? body.length : undefined);

    const upstreamReq = client.request(
      targetUrl,
      {
        method,
        headers,
        maxHeaderSize: MAX_HEADER_SIZE,
      },
      (upstreamRes) => {
        const status = upstreamRes.statusCode || 502;
        const location = upstreamRes.headers.location;
        if (
          redirectsLeft > 0 &&
          location &&
          (status === 301 || status === 302 || status === 303 || status === 307 || status === 308)
        ) {
          upstreamRes.resume();
          let nextUrl;
          try {
            nextUrl = new URL(location, targetUrl);
          } catch (e) {
            if (!settled) {
              settled = true;
              reject(e);
            }
            return;
          }
          if (!isAllowedHost(nextUrl.hostname)) {
            if (!settled) {
              settled = true;
              reject(new Error(`Redirect to disallowed host: ${nextUrl.hostname}`));
            }
            return;
          }
          const nextMethod = status === 303 ? 'GET' : method;
          const nextBody = status === 303 ? undefined : body;
          requestUpstream(nextUrl, nextMethod, reqHeaders, nextBody, redirectsLeft - 1).then(
            (v) => {
              if (!settled) {
                settled = true;
                resolve(v);
              }
            },
            (e) => {
              if (!settled) {
                settled = true;
                reject(e);
              }
            },
          );
          return;
        }
        if (!settled) {
          settled = true;
          resolve({ upstreamReq, upstreamRes });
        }
      },
    );

    upstreamReq.on('error', (err) => {
      if (!settled) {
        settled = true;
        reject(err);
      }
    });
    upstreamReq.setTimeout(30_000, () => {
      upstreamReq.destroy(new Error('Upstream timeout'));
    });
    if (body) upstreamReq.write(body);
    upstreamReq.end();
  });
}

/**
 * Connect/Node HTTP middleware handling:
 * - GET /__wavly_proxy/health
 * - GET|POST|HEAD|OPTIONS /__wavly_proxy?url=<encoded>
 */
export async function handleWavlyProxy(req, res, next) {
  const rawUrl = req.url || '';
  if (!rawUrl.startsWith('/__wavly_proxy')) {
    return next();
  }

  res.setHeader('Access-Control-Allow-Origin', '*');
  res.setHeader('Access-Control-Allow-Methods', 'GET, POST, HEAD, OPTIONS');
  res.setHeader('Access-Control-Allow-Headers', '*');
  res.setHeader('Access-Control-Expose-Headers', '*');

  if (req.method === 'OPTIONS') {
    res.statusCode = 204;
    res.end();
    return;
  }

  const parsed = new URL(rawUrl, 'http://localhost');

  if (parsed.pathname === '/__wavly_proxy/health') {
    res.statusCode = 200;
    res.setHeader('Content-Type', 'application/json');
    res.setHeader('Cache-Control', 'no-store');
    res.end(JSON.stringify({ ok: true, mode: 'direct-proxy' }));
    return;
  }

  const targetParam = parsed.searchParams.get('url');
  if (!targetParam) {
    res.statusCode = 400;
    res.end('Missing url parameter');
    return;
  }

  let targetUrl;
  try {
    targetUrl = new URL(targetParam);
  } catch {
    res.statusCode = 400;
    res.end('Invalid target URL');
    return;
  }

  if ((targetUrl.protocol !== 'https:' && targetUrl.protocol !== 'http:') || !isAllowedHost(targetUrl.hostname)) {
    res.statusCode = 403;
    res.end(`Host not allowed: ${targetUrl.hostname}`);
    return;
  }

  try {
    const method = (req.method || 'GET').toUpperCase();
    const body = method !== 'GET' && method !== 'HEAD' ? await readBody(req) : undefined;
    const { upstreamReq, upstreamRes } = await requestUpstream(targetUrl, method, req.headers, body);

    const cleanup = () => {
      if (!upstreamReq.destroyed) upstreamReq.destroy();
      if (!upstreamRes.destroyed) upstreamRes.destroy();
    };
    res.on('close', () => {
      if (!res.writableEnded) cleanup();
    });
    res.on('error', cleanup);
    upstreamReq.on('error', () => {
      if (!res.writableEnded) res.end();
    });

    res.statusCode = upstreamRes.statusCode || 200;
    for (const [key, value] of Object.entries(upstreamRes.headers)) {
      if (value === undefined) continue;
      const low = key.toLowerCase();
      if (HOP_BY_HOP.has(low) || low.startsWith('access-control-')) continue;
      res.setHeader(key, value);
    }

    if (method === 'HEAD') {
      upstreamRes.resume();
      res.end();
      return;
    }

    await new Promise((resolve) => {
      const done = () => resolve();
      res.once('finish', done);
      res.once('close', done);
      upstreamRes.once('error', () => {
        if (!res.writableEnded) res.end();
        done();
      });
      upstreamRes.pipe(res);
    });
  } catch (err) {
    if (!res.headersSent) {
      res.statusCode = 502;
      res.setHeader('Content-Type', 'text/plain');
      res.end(`Wavly proxy error: ${err instanceof Error ? err.message : String(err)}`);
    } else if (!res.writableEnded) {
      res.end();
    }
  }
}

/** Vite plugin that attaches Wavly Direct Proxy to both `vite dev` and `vite preview`. */
export function wavlyDirectProxyPlugin() {
  return {
    name: 'wavly-direct-proxy',
    configureServer(server) {
      server.middlewares.use(handleWavlyProxy);
    },
    configurePreviewServer(server) {
      server.middlewares.use(handleWavlyProxy);
    },
  };
}
