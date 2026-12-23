import fs from 'node:fs';
import https from 'node:https';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = 'Sekiyyyyy/Wavly';
const CACHE_TTL_MS = 2 * 60 * 1000;

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LOCAL_RELEASE_DIR = path.resolve(__dirname, '../../desktop/release');
const LOCAL_APK_DIRS = [
  path.resolve(__dirname, '../../app/build/outputs/apk/prod/release'),
  path.resolve(__dirname, '../../app/build/outputs/apk/prod/debug'),
];
const LOCAL_IPA_DIRS = [
  path.resolve(__dirname, '../../dist-release'),
  path.resolve(__dirname, '../../ios/release'),
];

let cachedRelease = null;
let cachedAt = 0;

function fetchJson(url) {
  return new Promise((resolve, reject) => {
    const req = https.get(
      url,
      {
        headers: {
          'User-Agent': 'Wavly-Download-Portal/1.0',
          Accept: 'application/vnd.github+json',
        },
        timeout: 10_000,
      },
      (res) => {
        const chunks = [];
        res.on('data', (c) => chunks.push(c));
        res.on('end', () => {
          const text = Buffer.concat(chunks).toString('utf8');
          if (res.statusCode && res.statusCode >= 200 && res.statusCode < 300) {
            try {
              resolve(JSON.parse(text));
            } catch (e) {
              reject(e);
            }
          } else {
            resolve(null);
          }
        });
      },
    );
    req.on('error', reject);
    req.on('timeout', () => {
      req.destroy(new Error('Timeout'));
    });
  });
}

function resolveDirectCdnUrl(downloadUrl) {
  return new Promise((resolve) => {
    try {
      const req = https.request(
        downloadUrl,
        {
          method: 'HEAD',
          headers: { 'User-Agent': 'Wavly-Download-Portal/1.0' },
          timeout: 8_000,
        },
        (res) => {
          res.resume();
          if (res.statusCode && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
            resolve(res.headers.location);
          } else {
            resolve(downloadUrl);
          }
        },
      );
      req.on('error', () => resolve(downloadUrl));
      req.on('timeout', () => {
        req.destroy();
        resolve(downloadUrl);
      });
      req.end();
    } catch {
      resolve(downloadUrl);
    }
  });
}

function findLocalFile(kind) {
  try {
    if (kind === 'windows-setup' || kind === 'windows-portable') {
      if (!fs.existsSync(LOCAL_RELEASE_DIR)) return null;
      const entries = fs.readdirSync(LOCAL_RELEASE_DIR);
      const match = entries.find((name) => {
        const low = name.toLowerCase();
        if (!low.endsWith('.exe')) return false;
        if (kind === 'windows-portable') return low.includes('portable');
        return low.includes('setup') || (!low.includes('portable') && !low.includes('uninstaller'));
      });
      if (!match) return null;
      const fullPath = path.join(LOCAL_RELEASE_DIR, match);
      const stat = fs.statSync(fullPath);
      return { name: match, size: stat.size, localPath: fullPath };
    }
    if (kind === 'android-apk' || kind === 'android-apk-universal') {
      for (const dir of LOCAL_APK_DIRS) {
        if (!fs.existsSync(dir)) continue;
        const entries = fs.readdirSync(dir);
        const match =
          kind === 'android-apk-universal'
            ? entries.find((n) => n.toLowerCase().includes('universal') && n.toLowerCase().endsWith('.apk'))
            : entries.find((n) => n.toLowerCase().includes('arm64') && n.toLowerCase().endsWith('.apk')) ||
              entries.find((n) => n.toLowerCase().includes('universal') && n.toLowerCase().endsWith('.apk')) ||
              entries.find((n) => n.toLowerCase().endsWith('.apk'));
        if (!match) continue;
        const fullPath = path.join(dir, match);
        const stat = fs.statSync(fullPath);
        return { name: match, size: stat.size, localPath: fullPath };
      }
      return null;
    }
    if (kind === 'ios-ipa') {
      for (const dir of LOCAL_IPA_DIRS) {
        if (!fs.existsSync(dir)) continue;
        const entries = fs.readdirSync(dir);
        const match =
          entries.find((n) => /^wavly.*ios.*\.ipa$/i.test(n)) ||
          entries.find((n) => n.toLowerCase().endsWith('.ipa'));
        if (!match) continue;
        const fullPath = path.join(dir, match);
        const stat = fs.statSync(fullPath);
        return { name: match, size: stat.size, localPath: fullPath };
      }
      return null;
    }
  } catch {
    return null;
  }
  return null;
}

function matchAsset(assets, kind) {
  if (!Array.isArray(assets)) return null;
  if (kind === 'windows-setup') {
    return (
      assets.find((a) => /^wavly.*setup.*\.exe$/i.test(a.name)) ||
      assets.find((a) => /\.exe$/i.test(a.name) && !/portable|uninstaller/i.test(a.name)) ||
      null
    );
  }
  if (kind === 'windows-portable') {
    return assets.find((a) => /portable.*\.exe$|-windows-x86_64\.exe$/i.test(a.name)) || null;
  }
  if (kind === 'android-apk') {
    return (
      assets.find((a) => /^wavly-android\.apk$/i.test(a.name)) ||
      assets.find((a) => /^wavly.*arm64.*\.apk$/i.test(a.name)) ||
      assets.find((a) => /^wavly.*\.apk$/i.test(a.name) && !/universal/i.test(a.name)) ||
      assets.find((a) => /\.apk$/i.test(a.name)) ||
      null
    );
  }
  if (kind === 'android-apk-universal') {
    return (
      assets.find((a) => /universal.*\.apk$/i.test(a.name)) ||
      null
    );
  }
  if (kind === 'ios-ipa') {
    return (
      assets.find((a) => /^wavly-ios\.ipa$/i.test(a.name)) ||
      assets.find((a) => /^wavly.*ios.*\.ipa$/i.test(a.name)) ||
      assets.find((a) => /\.ipa$/i.test(a.name)) ||
      null
    );
  }
  return null;
}

function parseTagVersion(tag) {
  if (!tag || typeof tag !== 'string') return null;
  return tag.replace(/^(?:win|android|ios|native)-/i, '').replace(/^v/i, '');
}

export function compareSemverDesc(a, b) {
  const pa = (parseTagVersion(a?.tag_name) || '0.0.0').split('.').map((n) => parseInt(n, 10) || 0);
  const pb = (parseTagVersion(b?.tag_name) || '0.0.0').split('.').map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < 3; i++) {
    const diff = (pb[i] || 0) - (pa[i] || 0);
    if (diff !== 0) return diff;
  }
  const ta = Date.parse(a?.published_at || '') || 0;
  const tb = Date.parse(b?.published_at || '') || 0;
  return tb - ta;
}

async function getRecentReleases() {
  const now = Date.now();
  if (cachedRelease && now - cachedAt < CACHE_TTL_MS) {
    return cachedRelease;
  }
  try {
    const list = await fetchJson(`https://api.github.com/repos/${REPO}/releases?per_page=15`);
    if (Array.isArray(list) && list.length > 0) {
      const valid = list
        .filter((r) => r && !r.draft && Array.isArray(r.assets))
        .sort(compareSemverDesc);
      if (valid.length > 0) {
        cachedRelease = valid;
        cachedAt = now;
        return valid;
      }
    }
    const latest = await fetchJson(`https://api.github.com/repos/${REPO}/releases/latest`);
    if (latest && Array.isArray(latest.assets)) {
      cachedRelease = [latest];
      cachedAt = now;
      return [latest];
    }
  } catch {
    // Fall back to local files when running offline/locally.
  }
  return [];
}

function buildFileEntry(kind, releases) {
  if (Array.isArray(releases)) {
    for (const rel of releases) {
      const asset = matchAsset(rel.assets, kind);
      if (asset) {
        return {
          ready: true,
          name: asset.name,
          size: asset.size,
          url: `/api/download?file=${kind}`,
          source: 'cloud',
          downloadUrl: asset.browser_download_url,
          version: parseTagVersion(rel.tag_name),
          publishedAt: rel.published_at || null,
        };
      }
    }
  }
  const local = findLocalFile(kind);
  if (local) {
    return {
      ready: true,
      name: local.name,
      size: local.size,
      url: `/api/download?file=${kind}`,
      source: 'local',
      localPath: local.localPath,
      version: null,
      publishedAt: null,
    };
  }
  return {
    ready: false,
    name: null,
    size: 0,
    url: null,
    source: null,
    version: null,
    publishedAt: null,
  };
}

/** What `/api/download?info=1` answers. `releases` are sorted, newest version first. */
export function portalInfo(releases) {
  const windowsSetup = buildFileEntry('windows-setup', releases);
  // The last Tauri app, which has features the Rust app still lacks. Until it has them all,
  // installed Windows apps are not told of the Rust one: they compare `version` with their own.
  const windowsPrevious = buildFileEntry(
    'windows-setup',
    releases.filter((r) => !/^native-/i.test(r.tag_name)),
  );
  const windowsPortable = buildFileEntry('windows-portable', releases);
  const androidApk = buildFileEntry('android-apk', releases);
  const androidApkUniversal = buildFileEntry('android-apk-universal', releases);
  const iosIpa = buildFileEntry('ios-ipa', releases);

  const primaryVersion =
    windowsPrevious.version ||
    parseTagVersion(releases[0]?.tag_name) ||
    '1.16.6';
  const primaryPublishedAt =
    windowsSetup.publishedAt ||
    releases[0]?.published_at ||
    null;

  return {
    version: primaryVersion,
    versions: {
      windows: windowsSetup.version || primaryVersion,
      android: androidApk.version || '1.16.3',
      ios: iosIpa.version || '1.16.3',
    },
    publishedAt: primaryPublishedAt,
    files: {
      windowsSetup: { ready: windowsSetup.ready, name: windowsSetup.name, size: windowsSetup.size, url: windowsSetup.url },
      windowsPortable: {
        ready: windowsPortable.ready,
        name: windowsPortable.name,
        size: windowsPortable.size,
        url: windowsPortable.url,
      },
      windowsPrevious: {
        ready: windowsPrevious.source === 'cloud' && windowsPrevious.version !== windowsSetup.version,
        name: windowsPrevious.name,
        size: windowsPrevious.size,
        url: windowsPrevious.downloadUrl ?? null,
        version: windowsPrevious.version,
      },
      androidApk: { ready: androidApk.ready, name: androidApk.name, size: androidApk.size, url: androidApk.url },
      androidApkUniversal: {
        ready: androidApkUniversal.ready,
        name: androidApkUniversal.name,
        size: androidApkUniversal.size,
        url: androidApkUniversal.url,
      },
      iosIpa: { ready: iosIpa.ready, name: iosIpa.name, size: iosIpa.size, url: iosIpa.url },
    },
  };
}

/**
 * Shared Node HTTP / Vercel Serverless handler for `/api/download`:
 * - GET /api/download?info=1 -> JSON metadata & ready status for all installers
 * - GET /api/download?file=windows-setup|windows-portable|android-apk -> direct binary download
 */
export async function handleWavlyDownload(req, res, next) {
  const rawUrl = req.url || '';
  if (!rawUrl.startsWith('/api/download')) {
    return next ? next() : undefined;
  }

  // Allow packaged Electron Desktop (.exe on http://127.0.0.1:PORT) to poll update metadata without CORS blocks.
  res.setHeader('Access-Control-Allow-Origin', '*');
  res.setHeader('Access-Control-Allow-Methods', 'GET, HEAD, OPTIONS');
  res.setHeader('Access-Control-Allow-Headers', 'Content-Type');
  if (req.method === 'OPTIONS') {
    res.statusCode = 204;
    res.end();
    return;
  }

  const parsed = new URL(rawUrl, 'http://localhost');
  const fileKind = parsed.searchParams.get('file');
  const releases = await getRecentReleases();

  if (!fileKind || parsed.searchParams.get('info') === '1') {
    const payload = portalInfo(releases);
    // The iPhone app asks here too, and a new Windows app is no update for it.
    if (/iPhone|iPad/i.test(req.headers?.['user-agent'] ?? '')) payload.version = payload.versions.ios;
    res.setHeader('Vary', 'User-Agent');
    res.statusCode = 200;
    res.setHeader('Content-Type', 'application/json');
    res.setHeader('Cache-Control', 'public, max-age=60, s-maxage=120, stale-while-revalidate=300');
    res.end(JSON.stringify(payload));
    return;
  }

  if (
    fileKind !== 'windows-setup' &&
    fileKind !== 'windows-portable' &&
    fileKind !== 'android-apk' &&
    fileKind !== 'android-apk-universal' &&
    fileKind !== 'ios-ipa'
  ) {
    res.statusCode = 400;
    res.setHeader('Content-Type', 'text/plain');
    res.end('Unknown download target');
    return;
  }

  const entry = buildFileEntry(fileKind, releases);
  if (!entry.ready) {
    res.statusCode = 404;
    res.setHeader('Content-Type', 'application/json');
    res.end(JSON.stringify({ ready: false, message: 'Installer sedang disiapkan di server build.' }));
    return;
  }

  if (entry.source === 'cloud' && entry.downloadUrl) {
    const cdnUrl = await resolveDirectCdnUrl(entry.downloadUrl);
    res.statusCode = 302;
    res.setHeader('Location', cdnUrl);
    res.setHeader('Cache-Control', 'no-store');
    res.end();
    return;
  }

  if (entry.source === 'local' && entry.localPath && fs.existsSync(entry.localPath)) {
    const stat = fs.statSync(entry.localPath);
    res.statusCode = 200;
    res.setHeader('Content-Type', 'application/octet-stream');
    res.setHeader('Content-Length', String(stat.size));
    res.setHeader('Content-Disposition', `attachment; filename="${entry.name}"`);
    await new Promise((resolve) => {
      const stream = fs.createReadStream(entry.localPath);
      stream.once('error', () => {
        if (!res.writableEnded) res.end();
        resolve();
      });
      res.once('finish', resolve);
      res.once('close', () => {
        stream.destroy();
        resolve();
      });
      stream.pipe(res);
    });
    return;
  }

  res.statusCode = 404;
  res.end('Not found');
}
