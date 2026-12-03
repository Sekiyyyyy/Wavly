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

// Inject a lightweight read-only fetch observer into open.spotify.com's main world
// so Wavly can read Spotify's own live Pathfinder responses without triggering api.spotify.com 429 blocks.
void webFrame.executeJavaScript(`
(function () {
  if (window.__wavlyPfHooked) return;
  window.__wavlyPfHooked = true;
  const origFetch = window.fetch;
  window.fetch = async function (...args) {
    const res = await origFetch.apply(this, args);
    try {
      const reqUrl = typeof args[0] === 'string' ? args[0] : (args[0] && args[0].url) || '';
      if (reqUrl.includes('api-partner.spotify.com/pathfinder')) {
        let op = '';
        try {
          const body = args[1] && args[1].body;
          if (typeof body === 'string') op = JSON.parse(body).operationName || '';
        } catch {}
        if (!op) {
          try { op = new URL(reqUrl).searchParams.get('operationName') || ''; } catch {}
        }
        res.clone().json().then((data) => {
          window.postMessage({ ${MARKER}: true, op, data }, '*');
        }).catch(() => {});
      }
    } catch {}
    return res;
  };
})();
`);
