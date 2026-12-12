import { create } from 'zustand';
import type { LocalPlaylist } from '@/state/localLibrary';
import {
  getCloudListeningPeersSnapshot,
  sanitizeListeningPeers,
  type CloudListeningPeer,
} from '@/state/listeningStats';
import type { Track } from '@/data/music/types';

export const SUPABASE_URL = 'https://rfzbapbrsirnvddklzuk.supabase.co';
export const SUPABASE_PUBLISHABLE_KEY = 'sb_publishable_mtjapOuo9DQK55r9a7Jd-Q_ar9JBPTO';

const SESSION_KEY = 'wavly:supabase:session:v1';
const PKCE_VERIFIER_KEY = 'wavly:supabase:pkce-verifier';
const LAST_UPDATED_AT_KEY = 'wavly:supabase:last-updated-at:v1';

function readLastCloudUpdatedAt(): string | null {
  try {
    return typeof localStorage !== 'undefined' ? localStorage.getItem(LAST_UPDATED_AT_KEY) : null;
  } catch {
    return null;
  }
}

function saveLastCloudUpdatedAt(ts: string | null) {
  try {
    if (typeof localStorage === 'undefined') return;
    if (ts) localStorage.setItem(LAST_UPDATED_AT_KEY, ts);
    else localStorage.removeItem(LAST_UPDATED_AT_KEY);
  } catch {
    // Ignore storage errors
  }
}

export interface SupabaseUserSession {
  accessToken: string;
  refreshToken: string;
  expiresAt: number;
  userId: string;
  email: string;
  name: string;
  avatarUrl: string | null;
}

export interface CloudLibrarySnapshot {
  liked: Track[];
  history: Track[];
  playlists: LocalPlaylist[];
  likedAt?: Record<string, number>;
  unlikedAt?: Record<string, number>;
  deletedPlaylistIds?: Record<string, number>;
  listeningPeers?: Record<string, CloudListeningPeer>;
}

function base64Url(bytes: Uint8Array): string {
  let str = '';
  for (const b of bytes) str += String.fromCharCode(b);
  return btoa(str).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

async function createPkcePair(): Promise<{ verifier: string; challenge: string }> {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  const verifier = base64Url(bytes);
  const hashBuf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier));
  const challenge = base64Url(new Uint8Array(hashBuf));
  return { verifier, challenge };
}

function loadSavedSession(): SupabaseUserSession | null {
  try {
    if (typeof localStorage === 'undefined') return null;
    const raw = localStorage.getItem(SESSION_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<SupabaseUserSession>;
    if (!parsed.refreshToken || !parsed.userId) return null;
    return {
      accessToken: parsed.accessToken ?? '',
      refreshToken: parsed.refreshToken,
      expiresAt: parsed.expiresAt ?? 0,
      userId: parsed.userId,
      email: parsed.email ?? '',
      name: parsed.name ?? parsed.email?.split('@')[0] ?? 'Wavly Listener',
      avatarUrl: parsed.avatarUrl ?? null,
    };
  } catch {
    return null;
  }
}

function persistSession(session: SupabaseUserSession | null) {
  try {
    if (typeof localStorage === 'undefined') return;
    if (session) {
      localStorage.setItem(SESSION_KEY, JSON.stringify(session));
    } else {
      localStorage.removeItem(SESSION_KEY);
    }
  } catch {
    // Ignore quota errors
  }
}

function parseAuthPayload(data: Record<string, unknown>, fallbackRefresh?: string): SupabaseUserSession | null {
  const accessToken = typeof data.access_token === 'string' ? data.access_token : '';
  const refreshToken = typeof data.refresh_token === 'string' ? data.refresh_token : (fallbackRefresh ?? '');
  if (!accessToken || !refreshToken) return null;
  const expiresIn = typeof data.expires_in === 'number' ? data.expires_in : 3600;
  const user = (data.user as Record<string, unknown> | undefined) ?? {};
  const userId = typeof user.id === 'string' ? user.id : '';
  if (!userId) return null;
  const email = typeof user.email === 'string' ? user.email : '';
  const meta = (user.user_metadata as Record<string, unknown> | undefined) ?? {};
  const name =
    (typeof meta.full_name === 'string' && meta.full_name.trim()) ||
    (typeof meta.name === 'string' && meta.name.trim()) ||
    email.split('@')[0] ||
    'Wavly Listener';
  const avatarUrl =
    (typeof meta.avatar_url === 'string' && meta.avatar_url.trim()) ||
    (typeof meta.picture === 'string' && meta.picture.trim()) ||
    null;

  return {
    accessToken,
    refreshToken,
    expiresAt: Math.floor(Date.now() / 1000) + Math.max(60, expiresIn - 60),
    userId,
    email,
    name,
    avatarUrl,
  };
}

interface SupabaseAuthStore {
  session: SupabaseUserSession | null;
  busy: boolean;
  syncing: boolean;
  lastSyncedAt: number | null;
  syncStatus: string | null;
  error: string | null;
  signInWithGoogle: () => Promise<void>;
  signOut: () => void;
  setSyncStatus: (status: string | null) => void;
  setSession: (session: SupabaseUserSession | null) => void;
}

export const useSupabaseAuth = create<SupabaseAuthStore>((set) => ({
  session: loadSavedSession(),
  busy: false,
  syncing: false,
  lastSyncedAt: null,
  syncStatus: null,
  error: null,

  signInWithGoogle: async () => {
    set({ busy: true, error: null });
    try {
      const { verifier, challenge } = await createPkcePair();
      sessionStorage.setItem(PKCE_VERIFIER_KEY, verifier);
      localStorage.setItem(PKCE_VERIFIER_KEY, verifier);

      const desktopBridge = (
        window as unknown as {
          wavlyDesktop?: {
            isDesktopApp?: boolean;
            openExternal?: (url: string) => Promise<boolean>;
          };
        }
      ).wavlyDesktop;

      const isDesktopLoopback =
        Boolean(desktopBridge?.isDesktopApp) &&
        (window.location.hostname === '127.0.0.1' || window.location.hostname === 'localhost');

      const redirectTo = isDesktopLoopback
        ? `${window.location.origin}/auth/callback`
        : `${window.location.origin}/profile`;

      const params = new URLSearchParams({
        provider: 'google',
        redirect_to: redirectTo,
        code_challenge: challenge,
        code_challenge_method: 's256',
      });
      const authorizeUrl = `${SUPABASE_URL}/auth/v1/authorize?${params.toString()}`;

      if (isDesktopLoopback && desktopBridge?.openExternal) {
        await desktopBridge.openExternal(authorizeUrl);
        return;
      }

      window.location.assign(authorizeUrl);
    } catch (e) {
      set({ busy: false, error: e instanceof Error ? e.message : 'Google sign-in failed' });
    }
  },

  signOut: () => {
    persistSession(null);
    saveLastCloudUpdatedAt(null);
    set({ session: null, syncing: false, lastSyncedAt: null, syncStatus: null, error: null });
  },

  setSyncStatus: (syncStatus) => set({ syncStatus }),

  setSession: (session) => {
    persistSession(session);
    set({ session });
  },
}));

export async function ensureFreshSession(): Promise<SupabaseUserSession | null> {
  const cur = useSupabaseAuth.getState().session;
  if (!cur) return null;
  const nowSec = Math.floor(Date.now() / 1000);
  if (cur.accessToken && nowSec < cur.expiresAt) return cur;

  try {
    const res = await fetch(`${SUPABASE_URL}/auth/v1/token?grant_type=refresh_token`, {
      method: 'POST',
      headers: {
        apikey: SUPABASE_PUBLISHABLE_KEY,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({ refresh_token: cur.refreshToken }),
    });
    if (!res.ok) {
      if (res.status === 400 || res.status === 401) {
        useSupabaseAuth.getState().signOut();
      }
      return null;
    }
    const payload = (await res.json()) as Record<string, unknown>;
    const fresh = parseAuthPayload(payload, cur.refreshToken);
    if (fresh) {
      useSupabaseAuth.getState().setSession(fresh);
      return fresh;
    }
    return null;
  } catch {
    return null;
  }
}

let oauthHandledOnce = false;

/**
 * Exchanges a Supabase PKCE authorization `code` for a session (used by both
 * web redirect callbacks and the desktop browser loopback `/auth/callback`).
 */
export async function completeSupabasePkceCode(code: string): Promise<boolean> {
  const verifier = sessionStorage.getItem(PKCE_VERIFIER_KEY) || localStorage.getItem(PKCE_VERIFIER_KEY) || '';
  sessionStorage.removeItem(PKCE_VERIFIER_KEY);
  localStorage.removeItem(PKCE_VERIFIER_KEY);
  if (!code || !verifier) {
    useSupabaseAuth.setState({ busy: false, error: 'Missing PKCE verifier — please try signing in again.' });
    return false;
  }

  useSupabaseAuth.setState({ busy: true, error: null });
  try {
    const res = await fetch(`${SUPABASE_URL}/auth/v1/token?grant_type=pkce`, {
      method: 'POST',
      headers: {
        apikey: SUPABASE_PUBLISHABLE_KEY,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({ auth_code: code, code_verifier: verifier }),
    });
    const data = (await res.json()) as Record<string, unknown>;
    const session = parseAuthPayload(data);
    if (!session) {
      const msg =
        (typeof data.error_description === 'string' && data.error_description) ||
        (typeof data.msg === 'string' && data.msg) ||
        'Could not complete Google sign-in';
      useSupabaseAuth.setState({ busy: false, error: msg });
      return false;
    }
    useSupabaseAuth.getState().setSession(session);
    useSupabaseAuth.setState({ busy: false, syncStatus: 'Signed in · Syncing…', error: null });
    return true;
  } catch (e) {
    useSupabaseAuth.setState({
      busy: false,
      error: e instanceof Error ? e.message : 'Google sign-in failed',
    });
    return false;
  }
}

/**
 * Completes the Supabase Google OAuth PKCE redirect (`?code=...`) if present on page load.
 */
export async function completeSupabaseOAuthCallback(): Promise<boolean> {
  if (oauthHandledOnce || typeof window === 'undefined') return false;
  const params = new URLSearchParams(window.location.search);
  const code = params.get('code');
  const errDesc = params.get('error_description') || params.get('error');
  if (!code && !errDesc) return false;
  oauthHandledOnce = true;

  const cleanUrl = new URL(window.location.href);
  cleanUrl.searchParams.delete('code');
  cleanUrl.searchParams.delete('error');
  cleanUrl.searchParams.delete('error_description');
  window.history.replaceState({}, '', cleanUrl.pathname + cleanUrl.search + cleanUrl.hash);

  if (errDesc) {
    useSupabaseAuth.setState({ busy: false, error: errDesc });
    return false;
  }
  return completeSupabasePkceCode(code!);
}

function sanitizeTimestampMap(raw: unknown): Record<string, number> {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {};
  const out: Record<string, number> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === 'number' && Number.isFinite(v) && v > 0) {
      out[k] = v;
    }
  }
  return out;
}

export type CloudLibraryPullResult =
  | { status: 'unchanged' }
  | { status: 'empty' }
  | { status: 'error' }
  | { status: 'data'; snapshot: CloudLibrarySnapshot; updatedAt: string | null };

/**
 * Fetches `user_libraries` with conditional `updated_at` pre-check (~60 bytes vs ~35 KB full JSON)
 * so idle polling cuts Supabase egress by >95%.
 */
export async function pullCloudLibrary(options?: { ifChangedOnly?: boolean }): Promise<CloudLibraryPullResult> {
  const session = await ensureFreshSession();
  if (!session) return { status: 'error' };
  const authHeaders = {
    apikey: SUPABASE_PUBLISHABLE_KEY,
    Authorization: `Bearer ${session.accessToken}`,
  };
  try {
    const cachedTs = readLastCloudUpdatedAt();
    if (options?.ifChangedOnly && cachedTs) {
      const headRes = await fetch(
        `${SUPABASE_URL}/rest/v1/user_libraries?user_id=eq.${encodeURIComponent(session.userId)}&select=updated_at&limit=1`,
        { headers: authHeaders },
      );
      if (headRes.ok) {
        const headRows = (await headRes.json()) as Array<{ updated_at?: string }>;
        const remoteTs = headRows[0]?.updated_at ?? null;
        if (!remoteTs) {
          useSupabaseAuth.setState({ syncStatus: 'Cloud synced', lastSyncedAt: Date.now() });
          return { status: 'empty' };
        }
        if (remoteTs === cachedTs) {
          useSupabaseAuth.setState({ syncStatus: 'Cloud synced', lastSyncedAt: Date.now() });
          return { status: 'unchanged' };
        }
      }
    }

    const res = await fetch(
      `${SUPABASE_URL}/rest/v1/user_libraries?user_id=eq.${encodeURIComponent(session.userId)}&select=data,updated_at&limit=1`,
      { headers: authHeaders },
    );
    if (!res.ok) return { status: 'error' };
    const rows = (await res.json()) as Array<{ data?: Partial<CloudLibrarySnapshot>; updated_at?: string }>;
    const row = rows[0];
    const remote = row?.data;
    if (!remote) {
      useSupabaseAuth.setState({ syncStatus: 'Cloud synced', lastSyncedAt: Date.now() });
      return { status: 'empty' };
    }
    const updatedAt = typeof row?.updated_at === 'string' ? row.updated_at : null;
    if (updatedAt) saveLastCloudUpdatedAt(updatedAt);
    useSupabaseAuth.setState({ syncStatus: 'Cloud synced', lastSyncedAt: Date.now() });
    return {
      status: 'data',
      updatedAt,
      snapshot: {
        liked: Array.isArray(remote.liked) ? remote.liked : [],
        history: Array.isArray(remote.history) ? remote.history : [],
        playlists: Array.isArray(remote.playlists) ? remote.playlists : [],
        likedAt: sanitizeTimestampMap(remote.likedAt),
        unlikedAt: sanitizeTimestampMap(remote.unlikedAt),
        deletedPlaylistIds: sanitizeTimestampMap(remote.deletedPlaylistIds),
        listeningPeers: sanitizeListeningPeers(remote.listeningPeers),
      },
    };
  } catch {
    return { status: 'error' };
  }
}

let cloudPushTimer: ReturnType<typeof setTimeout> | null = null;
let pendingCloudSnapshot: CloudLibrarySnapshot | null = null;

export function scheduleCloudLibraryPush(snapshot: CloudLibrarySnapshot) {
  if (!useSupabaseAuth.getState().session) return;
  pendingCloudSnapshot = snapshot;
  if (cloudPushTimer !== null) clearTimeout(cloudPushTimer);
  cloudPushTimer = setTimeout(() => {
    void pushCloudLibraryNow();
  }, 600);
}

export async function pushCloudLibraryNow(explicit?: CloudLibrarySnapshot): Promise<boolean> {
  if (cloudPushTimer !== null) {
    clearTimeout(cloudPushTimer);
    cloudPushTimer = null;
  }
  const snapshot = explicit ?? pendingCloudSnapshot;
  pendingCloudSnapshot = null;
  if (!snapshot) return false;
  const session = await ensureFreshSession();
  if (!session) return false;
  try {
    const payloadData: CloudLibrarySnapshot = {
      ...snapshot,
      listeningPeers: snapshot.listeningPeers ?? getCloudListeningPeersSnapshot(),
    };
    const nowIso = new Date().toISOString();
    const res = await fetch(`${SUPABASE_URL}/rest/v1/user_libraries?on_conflict=user_id&select=updated_at`, {
      method: 'POST',
      headers: {
        apikey: SUPABASE_PUBLISHABLE_KEY,
        Authorization: `Bearer ${session.accessToken}`,
        'Content-Type': 'application/json',
        Prefer: 'return=representation,resolution=merge-duplicates',
      },
      body: JSON.stringify({
        user_id: session.userId,
        data: payloadData,
        updated_at: nowIso,
      }),
    });
    if (res.ok) {
      const rows = (await res.json().catch(() => [])) as Array<{ updated_at?: string }>;
      saveLastCloudUpdatedAt(rows[0]?.updated_at ?? nowIso);
      useSupabaseAuth.setState({ syncStatus: 'Cloud synced', lastSyncedAt: Date.now(), error: null });
      return true;
    }
    const errText = await res.text().catch(() => '');
    if (res.status === 401 || res.status === 403 || errText.includes('42501')) {
      useSupabaseAuth.setState({
        syncStatus: null,
        error: 'Izin tabel Supabase belum diberikan (jalankan GRANT di social_schema.sql).',
      });
    }
    return false;
  } catch {
    return false;
  }
}
