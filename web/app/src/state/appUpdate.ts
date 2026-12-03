import { create } from 'zustand';
import { config } from '@/config';
import { isDesktopApp, isInstalledNativeApp } from '@/lib/platform';

const DISMISSED_KEY = 'wavly:dismissed-update-version';
const CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;

/**
 * Semantic version comparison (`1.12.0` > `1.11.1` > `1.1.1`).
 * Strips leading `v` and compares numeric segments left-to-right.
 */
export function isNewerVersion(remote: string, current: string): boolean {
  const parse = (v: string) =>
    (v.trim().replace(/^v/i, '').split('-')[0] ?? '')
      .split('.')
      .map((part) => Number.parseInt(part, 10) || 0);

  const a = parse(remote);
  const b = parse(current);
  const len = Math.max(a.length, b.length);
  for (let i = 0; i < len; i++) {
    const av = a[i] ?? 0;
    const bv = b[i] ?? 0;
    if (av !== bv) return av > bv;
  }
  return false;
}

export function getCurrentAppVersion(): string {
  if (typeof window !== 'undefined' && window.wavlyDesktop?.version) {
    return window.wavlyDesktop.version;
  }
  if (typeof window !== 'undefined' && window.wavlyNative?.version) {
    return window.wavlyNative.version;
  }
  return config.appVersion.windows;
}

function getDismissedVersion(): string | null {
  try {
    return localStorage.getItem(DISMISSED_KEY);
  } catch {
    return null;
  }
}

export interface UpdateState {
  currentVersion: string;
  latestVersion: string | null;
  publishedAt: string | null;
  checking: boolean;
  updateAvailable: boolean;
  dismissed: boolean;
  lastCheckedAt: number | null;
  error: string | null;
  checkForUpdates: (force?: boolean) => Promise<void>;
  dismissUpdate: () => void;
  openDownloadPortal: () => void;
}

export const useAppUpdate = create<UpdateState>((set, get) => ({
  currentVersion: getCurrentAppVersion(),
  latestVersion: null,
  publishedAt: null,
  checking: false,
  updateAvailable: false,
  dismissed: false,
  lastCheckedAt: null,
  error: null,

  checkForUpdates: async (force = false) => {
    const state = get();
    if (state.checking) return;
    if (!force && state.lastCheckedAt && Date.now() - state.lastCheckedAt < CHECK_INTERVAL_MS) return;

    const currentVersion = getCurrentAppVersion();
    set({ checking: true, currentVersion, error: null });

    try {
      let data: { version?: string; publishedAt?: string | null };
      if (isDesktopApp() && window.wavlyDesktop?.checkUpdate) {
        const res = await window.wavlyDesktop.checkUpdate();
        if (!res.ok) throw new Error(res.error || 'Unable to check updates');
        data = { version: res.version, publishedAt: res.publishedAt ?? null };
      } else {
        const endpoint = isInstalledNativeApp() ? config.downloadInfoApiUrl : '/api/download?info=1';
        const res = await fetch(endpoint, { cache: 'no-store' });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        data = (await res.json()) as { version?: string; publishedAt?: string | null };
      }
      const remoteVersion = (data.version ?? '').trim();
      const newer = remoteVersion.length > 0 && isNewerVersion(remoteVersion, currentVersion);
      const dismissedBefore = !force && getDismissedVersion() === remoteVersion;

      set({
        checking: false,
        currentVersion,
        latestVersion: remoteVersion || currentVersion,
        publishedAt: data.publishedAt ?? null,
        updateAvailable: newer,
        dismissed: dismissedBefore,
        lastCheckedAt: Date.now(),
        error: null,
      });
    } catch (err) {
      set({
        checking: false,
        lastCheckedAt: Date.now(),
        error: err instanceof Error ? err.message : 'Unable to check updates',
      });
    }
  },

  dismissUpdate: () => {
    const latest = get().latestVersion;
    if (latest) {
      try {
        localStorage.setItem(DISMISSED_KEY, latest);
      } catch {
        // Ignore storage errors
      }
    }
    set({ dismissed: true });
  },

  openDownloadPortal: () => {
    const url = config.downloadPortalUrl;
    if (typeof window !== 'undefined' && window.wavlyDesktop?.openExternal) {
      void window.wavlyDesktop.openExternal(url);
      return;
    }
    if (typeof window !== 'undefined' && window.wavlyNative?.openExternal) {
      window.wavlyNative.openExternal(url);
      return;
    }
    if (typeof window !== 'undefined') {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  },
}));

/** Starts periodic background update polling (once on launch + every 6 hours). */
export function startAppUpdatePolling(): () => void {
  const timer = window.setTimeout(() => {
    void useAppUpdate.getState().checkForUpdates(false);
  }, 4_000);
  const interval = window.setInterval(() => {
    void useAppUpdate.getState().checkForUpdates(false);
  }, CHECK_INTERVAL_MS);
  return () => {
    window.clearTimeout(timer);
    window.clearInterval(interval);
  };
}
