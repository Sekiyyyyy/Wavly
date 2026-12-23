// The Spotify web player asks for the library and its lists. This tells the app what it was
// answered, and asks for the rest of a long list the way the player just did.
(() => {
  if (window !== window.top || location.hostname !== 'open.spotify.com' || window.__wavly) return;
  window.__wavly = true;
  const LIST = __LIST__;
  const ask = window.fetch.bind(window);
  const post = (data) => window.chrome.webview.postMessage(JSON.stringify(data));
  const lists = ['fetchPlaylistContents', 'fetchPlaylist', 'fetchLibraryTracks'];
  const content = (d) => d?.data?.playlistV2?.content ?? d?.data?.me?.library?.tracks;
  let going = false;

  async function rest(url, init, from, total) {
    const page = url.includes('fetchLibraryTracks') || String(init.body).includes('fetchLibraryTracks') ? 50 : 100;
    for (let n = 0; n < 40 && from < total; n++) {
      let next = url, body = init.body;
      if (typeof body === 'string') {
        const b = JSON.parse(body);
        b.variables = { ...b.variables, offset: from, limit: page };
        body = JSON.stringify(b);
      } else {
        const u = new URL(url);
        u.searchParams.set('variables', JSON.stringify({ ...JSON.parse(u.searchParams.get('variables') || '{}'), offset: from, limit: page }));
        next = u.toString();
      }
      const r = await ask(next, { ...init, body });
      if (!r.ok) break;
      const d = await r.json();
      post(d);
      const count = content(d)?.items?.length ?? 0;
      if (!count) break;
      from += count;
    }
    post({ done: true });
  }

  window.fetch = async (...args) => {
    const [req, given = {}] = args;
    const url = typeof req === 'string' ? req : (req?.url ?? String(req));
    const res = await ask(...args);
    if (url.includes('api-partner.spotify.com/pathfinder')) {
      const headers = {};
      new Headers(given.headers ?? req?.headers ?? {}).forEach((v, k) => { headers[k] = v; });
      const init = { method: given.method ?? req?.method ?? 'GET', headers, credentials: 'include', body: typeof given.body === 'string' ? given.body : undefined };
      const op = lists.find((l) => url.includes(l) || String(init.body).includes(l));
      res.clone().json().then((d) => {
        post(d);
        const c = content(d);
        if (LIST && op && !going && c?.items?.length && typeof c.totalCount === 'number') {
          going = true;
          rest(url, init, c.items.length, Math.min(c.totalCount, 4000)).catch(() => post({ done: true }));
        }
      }).catch(() => {});
    }
    return res;
  };
})();
