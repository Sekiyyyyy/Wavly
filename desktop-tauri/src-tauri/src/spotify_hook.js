(function () {
  if (window.__wavlySpotifyHooked) return;
  window.__wavlySpotifyHooked = true;

  const ENDPOINT = '__ENDPOINT__';
  const AUTO_PAGINATE = __AUTO_PAGINATE__;
  const IS_LIKED = __IS_LIKED__;
  const MAX_TRACKS = 2000;

  const origFetch = window.fetch.bind(window);
  const templates = {};
  let paginating = false;

  function normalizeHeaders(raw) {
    const out = {};
    if (!raw) return out;
    if (typeof Headers !== 'undefined' && raw instanceof Headers) {
      raw.forEach((v, k) => {
        out[k] = v;
      });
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

  function postPacket(op, data) {
    try {
      return origFetch(ENDPOINT, {
        method: 'POST',
        mode: 'cors',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ op, data }),
      }).catch(() => {});
    } catch {
      return Promise.resolve();
    }
  }

  async function fetchPage(preferredOps, offset, limit) {
    let tpl = null;
    for (const name of preferredOps) {
      if (templates[name]) {
        tpl = templates[name];
        break;
      }
    }
    if (!tpl) return null;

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
    if (tpl.method === 'POST' && nextBody) init.body = nextBody;

    const r = await origFetch(nextUrl, init);
    if (!r.ok) return null;
    return await r.json();
  }

  async function runPagination(initialCount, totalCount) {
    if (paginating) return;
    paginating = true;
    const preferredOps = IS_LIKED
      ? ['fetchLibraryTracks']
      : ['fetchPlaylistContents', 'fetchPlaylist'];
    const pageSize = IS_LIKED ? 50 : 100;
    const target = Math.min(totalCount, MAX_TRACKS);
    let offset = initialCount;

    try {
      for (let page = 0; page < 30 && offset < target; page++) {
        const pageData = await fetchPage(preferredOps, offset, pageSize);
        if (!pageData) break;
        await postPacket('__wavly_page__', pageData);
        const items = IS_LIKED
          ? pageData?.data?.me?.library?.tracks?.items
          : pageData?.data?.playlistV2?.content?.items;
        const count = Array.isArray(items) ? items.length : 0;
        if (count <= 0) break;
        offset += count;
      }
    } catch {
      // Fall through to completion sentinel
    }

    await postPacket('__wavly_done__', { offset, total: target });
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
          try {
            op = JSON.parse(bodyStr).operationName || '';
          } catch {}
        }
        if (!op) {
          try {
            op = new URL(reqUrl).searchParams.get('operationName') || '';
          } catch {}
        }
        if (op) {
          templates[op] = { url: reqUrl, method, headers, body: bodyStr };
        }
        res
          .clone()
          .json()
          .then((data) => {
            void postPacket(op, data);
            if (AUTO_PAGINATE && !paginating) {
              const container = IS_LIKED
                ? data?.data?.me?.library?.tracks
                : data?.data?.playlistV2?.content;
              const items = container?.items;
              const total = container?.totalCount;
              if (Array.isArray(items) && items.length > 0 && typeof total === 'number') {
                if (items.length >= total || items.length >= MAX_TRACKS) {
                  paginating = true;
                  setTimeout(() => void postPacket('__wavly_done__', { offset: items.length, total }), 150);
                } else {
                  setTimeout(() => void runPagination(items.length, total), 300);
                }
              }
            }
          })
          .catch(() => {});
      }
    } catch {}
    return res;
  };
})();
