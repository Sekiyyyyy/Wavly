'use strict';

const { ipcRenderer, webFrame } = require('electron');

const MARKER = '__wavlySpotifyPf';

window.addEventListener('message', (event) => {
  if (event.source !== window) return;
  const payload = event.data;
  if (!payload || payload[MARKER] !== true) return;
  ipcRenderer.send('wavly:spotify-pf', {
    op: typeof payload.op === 'string' ? payload.op : '',
    data: payload.data,
  });
});

// Inject a lightweight read-only Pathfinder observer & live-token paginator into open.spotify.com's main world.
// Capturing Spotify Web Player's own live Pathfinder request templates (Authorization + client-token + persistedQuery hash)
// lets Wavly paginate playlists of 100..2,000+ tracks cleanly without hitting api.spotify.com HTTP 429 blocks.
void webFrame.executeJavaScript(`
(function () {
  if (window.__wavlyPfHooked) return;
  window.__wavlyPfHooked = true;
  const origFetch = window.fetch.bind(window);
  window.__wavlyPfTemplates = {};

  function normalizeHeaders(raw) {
    const out = {};
    if (!raw) return out;
    if (typeof Headers !== 'undefined' && raw instanceof Headers) {
      raw.forEach((v, k) => { out[k] = v; });
      return out;
    }
    if (Array.isArray(raw)) {
      for (const pair of raw) {
        if (pair && pair.length >= 2) out[String(pair[0])] = String(pair[1]);
      }
      return out;
    }
    if (typeof raw === 'object') {
      for (const [k, v] of Object.entries(raw)) {
        if (v !== undefined && v !== null) out[k] = String(v);
      }
    }
    return out;
  }

  window.fetch = async function (...args) {
    const req0 = args[0];
    const reqInit = args[1] || {};
    const reqUrl = typeof req0 === 'string' ? req0 : (req0 && req0.url) || '';
    const method = (reqInit.method || (req0 && req0.method) || 'GET').toUpperCase();
    const bodyStr = typeof reqInit.body === 'string' ? reqInit.body : null;
    const headers = Object.assign(
      {},
      req0 && typeof req0 === 'object' && req0.headers ? normalizeHeaders(req0.headers) : {},
      normalizeHeaders(reqInit.headers)
    );

    const res = await origFetch(...args);
    try {
      if (reqUrl.includes('api-partner.spotify.com/pathfinder')) {
        let op = '';
        if (bodyStr) {
          try { op = JSON.parse(bodyStr).operationName || ''; } catch {}
        }
        if (!op) {
          try { op = new URL(reqUrl).searchParams.get('operationName') || ''; } catch {}
        }
        if (op) {
          window.__wavlyPfTemplates[op] = { url: reqUrl, method, headers, body: bodyStr };
        }
        res.clone().json().then((data) => {
          window.postMessage({ ${MARKER}: true, op, data }, '*');
        }).catch(() => {});
      }
    } catch {}
    return res;
  };

  window.__wavlyFetchSpotifyPage = async function (preferredOps, offset, limit) {
    const templates = window.__wavlyPfTemplates || {};
    let tpl = null;
    let pickedOp = '';
    for (const name of preferredOps) {
      if (templates[name]) {
        tpl = templates[name];
        pickedOp = name;
        break;
      }
    }
    if (!tpl) return { ok: false, error: 'no-template' };

    try {
      let nextUrl = tpl.url;
      let nextBody = tpl.body;
      if (tpl.method === 'POST' && tpl.body) {
        const parsed = JSON.parse(tpl.body);
        parsed.variables = Object.assign({}, parsed.variables || {}, { offset, limit });
        nextBody = JSON.stringify(parsed);
      } else {
        const u = new URL(tpl.url);
        const varsRaw = u.searchParams.get('variables');
        const vars = varsRaw ? JSON.parse(varsRaw) : {};
        vars.offset = offset;
        vars.limit = limit;
        u.searchParams.set('variables', JSON.stringify(vars));
        nextUrl = u.toString();
      }

      const init = {
        method: tpl.method,
        headers: Object.assign({}, tpl.headers),
        credentials: 'include',
      };
      if (tpl.method === 'POST' && nextBody) {
        init.body = nextBody;
      }
      const r = await origFetch(nextUrl, init);
      if (!r.ok) return { ok: false, status: r.status, op: pickedOp };
      const data = await r.json();
      return { ok: true, op: pickedOp, data };
    } catch (err) {
      return { ok: false, error: String(err && err.message ? err.message : err), op: pickedOp };
    }
  };
})();
`);
