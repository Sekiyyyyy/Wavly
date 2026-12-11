import { create } from 'zustand';
import type { Track } from '@/data/music/types';
import { useLocalLibrary, type LocalPlaylist } from '@/state/localLibrary';
import {
  ensureFreshSession,
  SUPABASE_PUBLISHABLE_KEY,
  SUPABASE_URL,
  useSupabaseAuth,
} from '@/state/supabaseSync';

export const PUBLIC_WEB_ORIGIN = 'https://wavly-web.vercel.app';

export interface UserProfile {
  userId: string;
  username: string;
  displayName: string;
  bio: string;
  avatarUrl: string | null;
  bannerUrl: string | null;
  isPublic: boolean;
  updatedAt: string;
}

export interface FollowStats {
  followersCount: number;
  followingCount: number;
  isFollowing: boolean;
}

export interface SharedPlaylistRecord {
  id: string;
  ownerId: string;
  sourcePlaylistId: string;
  name: string;
  description: string;
  coverImage: string | null;
  tracks: Track[];
  isPublic: boolean;
  updatedAt: string;
  owner: UserProfile | null;
}

interface SocialStore {
  myProfile: UserProfile | null;
  loadingMyProfile: boolean;
  schemaMissing: boolean;
  setMyProfile: (profile: UserProfile | null) => void;
  setSchemaMissing: (missing: boolean) => void;
}

export const useSocialStore = create<SocialStore>((set) => ({
  myProfile: null,
  loadingMyProfile: false,
  schemaMissing: false,
  setMyProfile: (myProfile) => set({ myProfile }),
  setSchemaMissing: (schemaMissing) => set({ schemaMissing }),
}));

export function normalizeUsername(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/^@+/, '')
    .replace(/[^a-z0-9._]/g, '')
    .slice(0, 24);
}

export function isValidUsername(username: string): boolean {
  return /^[a-z0-9._]{3,24}$/.test(username);
}

function defaultUsernameFromSession(name: string, email: string, userId: string): string {
  const fromEmail = normalizeUsername(email.split('@')[0] ?? '');
  if (fromEmail.length >= 3) return fromEmail;
  const fromName = normalizeUsername(name.replace(/\s+/g, '.'));
  if (fromName.length >= 3) return fromName;
  return `wavly_${userId.replace(/-/g, '').slice(0, 8)}`;
}

function randomShareId(): string {
  const alphabet = 'abcdefghjkmnpqrstuvwxyz23456789';
  const bytes = new Uint8Array(10);
  crypto.getRandomValues(bytes);
  let out = '';
  for (const b of bytes) out += alphabet[b % alphabet.length];
  return out;
}

function parseProfileRow(row: Record<string, unknown>): UserProfile | null {
  const userId = typeof row.user_id === 'string' ? row.user_id : '';
  const username = typeof row.username === 'string' ? row.username : '';
  if (!userId || !username) return null;
  return {
    userId,
    username,
    displayName: typeof row.display_name === 'string' && row.display_name.trim() ? row.display_name : username,
    bio: typeof row.bio === 'string' ? row.bio : '',
    avatarUrl: typeof row.avatar_url === 'string' && row.avatar_url.trim() ? row.avatar_url : null,
    bannerUrl: typeof row.banner_url === 'string' && row.banner_url.trim() ? row.banner_url : null,
    isPublic: row.is_public !== false,
    updatedAt: typeof row.updated_at === 'string' ? row.updated_at : new Date().toISOString(),
  };
}

async function restHeaders(includeAuth: boolean): Promise<Record<string, string>> {
  const headers: Record<string, string> = {
    apikey: SUPABASE_PUBLISHABLE_KEY,
  };
  if (includeAuth) {
    const session = await ensureFreshSession();
    if (session?.accessToken) {
      headers.Authorization = `Bearer ${session.accessToken}`;
    }
  }
  return headers;
}

function checkMissingTable(status: number, bodyText: string): boolean {
  if (status === 404 || bodyText.includes('PGRST205') || bodyText.includes('does not exist')) {
    useSocialStore.getState().setSchemaMissing(true);
    return true;
  }
  return false;
}

/**
 * Loads (or auto-creates on first visit) the signed-in user's public Wavly profile.
 */
export async function ensureMyProfile(): Promise<UserProfile | null> {
  const session = await ensureFreshSession();
  if (!session) {
    useSocialStore.getState().setMyProfile(null);
    return null;
  }

  useSocialStore.setState({ loadingMyProfile: true });
  try {
    const existing = await fetchProfileById(session.userId, true);
    if (existing) {
      useSocialStore.setState({ myProfile: existing, loadingMyProfile: false, schemaMissing: false });
      return existing;
    }
    if (useSocialStore.getState().schemaMissing) {
      useSocialStore.setState({ loadingMyProfile: false });
      return null;
    }

    // Bootstrap new profile row with a unique username.
    const base = defaultUsernameFromSession(session.name, session.email, session.userId);
    const suffix = session.userId.replace(/-/g, '').slice(0, 4);
    const candidates = [base, `${base.slice(0, 19)}_${suffix}`];

    for (const candidate of candidates) {
      const res = await fetch(`${SUPABASE_URL}/rest/v1/user_profiles?on_conflict=user_id`, {
        method: 'POST',
        headers: {
          apikey: SUPABASE_PUBLISHABLE_KEY,
          Authorization: `Bearer ${session.accessToken}`,
          'Content-Type': 'application/json',
          Prefer: 'return=representation,resolution=merge-duplicates',
        },
        body: JSON.stringify({
          user_id: session.userId,
          username: candidate,
          display_name: session.name || candidate,
          bio: '',
          avatar_url: session.avatarUrl,
          banner_url: null,
          is_public: true,
          updated_at: new Date().toISOString(),
        }),
      });
      if (res.ok) {
        const rows = (await res.json()) as Record<string, unknown>[];
        const parsed = rows[0] ? parseProfileRow(rows[0]) : null;
        if (parsed) {
          useSocialStore.setState({ myProfile: parsed, loadingMyProfile: false, schemaMissing: false });
          return parsed;
        }
      } else {
        const errText = await res.text().catch(() => '');
        if (checkMissingTable(res.status, errText)) {
          useSocialStore.setState({ loadingMyProfile: false });
          return null;
        }
      }
    }
    useSocialStore.setState({ loadingMyProfile: false });
    return null;
  } catch {
    useSocialStore.setState({ loadingMyProfile: false });
    return null;
  }
}

export async function updateMyProfile(patch: {
  displayName?: string;
  username?: string;
  bio?: string;
  avatarUrl?: string | null;
  bannerUrl?: string | null;
  isPublic?: boolean;
}): Promise<{ ok: boolean; profile?: UserProfile; error?: string }> {
  const session = await ensureFreshSession();
  if (!session) return { ok: false, error: 'Silakan login dengan akun Wavly terlebih dahulu.' };

  const cur = useSocialStore.getState().myProfile;
  const nextUsername = patch.username !== undefined ? normalizeUsername(patch.username) : (cur?.username ?? '');
  if (!isValidUsername(nextUsername)) {
    return {
      ok: false,
      error: 'Username harus 3–24 karakter (huruf kecil, angka, titik, atau underscore).',
    };
  }
  const nextDisplay = (patch.displayName !== undefined ? patch.displayName : (cur?.displayName ?? session.name)).trim();
  if (!nextDisplay) {
    return { ok: false, error: 'Nama tampilan tidak boleh kosong.' };
  }

  const body = {
    user_id: session.userId,
    username: nextUsername,
    display_name: nextDisplay.slice(0, 48),
    bio: (patch.bio !== undefined ? patch.bio : (cur?.bio ?? '')).trim().slice(0, 220),
    avatar_url: patch.avatarUrl !== undefined ? patch.avatarUrl : (cur?.avatarUrl ?? session.avatarUrl),
    banner_url: patch.bannerUrl !== undefined ? patch.bannerUrl : (cur?.bannerUrl ?? null),
    is_public: patch.isPublic !== undefined ? patch.isPublic : (cur?.isPublic ?? true),
    updated_at: new Date().toISOString(),
  };

  try {
    const res = await fetch(`${SUPABASE_URL}/rest/v1/user_profiles?on_conflict=user_id`, {
      method: 'POST',
      headers: {
        apikey: SUPABASE_PUBLISHABLE_KEY,
        Authorization: `Bearer ${session.accessToken}`,
        'Content-Type': 'application/json',
        Prefer: 'return=representation,resolution=merge-duplicates',
      },
      body: JSON.stringify(body),
    });
    if (!res.ok) {
      const errText = await res.text().catch(() => '');
      if (checkMissingTable(res.status, errText)) {
        return { ok: false, error: 'Tabel profil belum dibuat di Supabase (jalankan social_schema.sql).' };
      }
      if (res.status === 401 || res.status === 403 || errText.includes('42501')) {
        return { ok: false, error: `Izin akses Supabase ditolak (HTTP ${res.status}) — jalankan SQL GRANT di Supabase.` };
      }
      if (res.status === 409 || errText.includes('23505') || errText.includes('username')) {
        return { ok: false, error: `Username @${nextUsername} sudah dipakai orang lain.` };
      }
      return { ok: false, error: `Gagal menyimpan profil (HTTP ${res.status}).` };
    }
    const rows = (await res.json()) as Record<string, unknown>[];
    const parsed = rows[0] ? parseProfileRow(rows[0]) : null;
    if (parsed) {
      useSocialStore.setState({ myProfile: parsed, schemaMissing: false });
      return { ok: true, profile: parsed };
    }
    return { ok: false, error: 'Profil tersimpan tetapi tidak bisa dibaca balik.' };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : 'Koneksi gagal.' };
  }
}

export async function fetchProfileById(userId: string, withAuth = false): Promise<UserProfile | null> {
  if (!userId) return null;
  try {
    const headers = await restHeaders(withAuth || Boolean(useSupabaseAuth.getState().session));
    const res = await fetch(
      `${SUPABASE_URL}/rest/v1/user_profiles?user_id=eq.${encodeURIComponent(userId)}&select=*&limit=1`,
      { headers },
    );
    if (!res.ok) {
      const txt = await res.text().catch(() => '');
      checkMissingTable(res.status, txt);
      return null;
    }
    const rows = (await res.json()) as Record<string, unknown>[];
    return rows[0] ? parseProfileRow(rows[0]) : null;
  } catch {
    return null;
  }
}

export async function fetchProfileByUsername(rawUsername: string): Promise<UserProfile | null> {
  const handle = normalizeUsername(rawUsername);
  if (!handle) return null;
  try {
    const headers = await restHeaders(Boolean(useSupabaseAuth.getState().session));
    const res = await fetch(
      `${SUPABASE_URL}/rest/v1/user_profiles?username=ilike.${encodeURIComponent(handle)}&select=*&limit=1`,
      { headers },
    );
    if (!res.ok) {
      const txt = await res.text().catch(() => '');
      checkMissingTable(res.status, txt);
      return null;
    }
    const rows = (await res.json()) as Record<string, unknown>[];
    return rows[0] ? parseProfileRow(rows[0]) : null;
  } catch {
    return null;
  }
}

export async function searchProfiles(rawQuery: string, limit = 12): Promise<UserProfile[]> {
  const q = rawQuery.trim().replace(/^@+/, '').replace(/[,*()]/g, '');
  if (!q) return [];
  try {
    const headers = await restHeaders(Boolean(useSupabaseAuth.getState().session));
    const filter = `or=(username.ilike.*${q}*,display_name.ilike.*${q}*)`;
    const res = await fetch(
      `${SUPABASE_URL}/rest/v1/user_profiles?${filter}&is_public=eq.true&select=*&order=updated_at.desc&limit=${limit}`,
      { headers },
    );
    if (!res.ok) {
      const txt = await res.text().catch(() => '');
      checkMissingTable(res.status, txt);
      return [];
    }
    const rows = (await res.json()) as Record<string, unknown>[];
    return rows.map(parseProfileRow).filter((p): p is UserProfile => p !== null);
  } catch {
    return [];
  }
}

export async function fetchSuggestedProfiles(limit = 8): Promise<UserProfile[]> {
  try {
    const headers = await restHeaders(Boolean(useSupabaseAuth.getState().session));
    const res = await fetch(
      `${SUPABASE_URL}/rest/v1/user_profiles?is_public=eq.true&select=*&order=updated_at.desc&limit=${limit}`,
      { headers },
    );
    if (!res.ok) {
      const txt = await res.text().catch(() => '');
      checkMissingTable(res.status, txt);
      return [];
    }
    const rows = (await res.json()) as Record<string, unknown>[];
    return rows.map(parseProfileRow).filter((p): p is UserProfile => p !== null);
  } catch {
    return [];
  }
}

export async function fetchFollowStats(targetUserId: string): Promise<FollowStats> {
  const headers = await restHeaders(Boolean(useSupabaseAuth.getState().session));
  const myId = useSupabaseAuth.getState().session?.userId ?? null;
  try {
    const [followersRes, followingRes, relationRes] = await Promise.all([
      fetch(
        `${SUPABASE_URL}/rest/v1/user_follows?following_id=eq.${encodeURIComponent(targetUserId)}&select=follower_id`,
        { headers },
      ),
      fetch(
        `${SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${encodeURIComponent(targetUserId)}&select=following_id`,
        { headers },
      ),
      myId && myId !== targetUserId
        ? fetch(
            `${SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${encodeURIComponent(myId)}&following_id=eq.${encodeURIComponent(targetUserId)}&select=follower_id`,
            { headers },
          )
        : Promise.resolve(null),
    ]);

    const followers = followersRes.ok ? ((await followersRes.json()) as unknown[]).length : 0;
    const following = followingRes.ok ? ((await followingRes.json()) as unknown[]).length : 0;
    const isFollowing = relationRes && relationRes.ok ? ((await relationRes.json()) as unknown[]).length > 0 : false;
    return { followersCount: followers, followingCount: following, isFollowing };
  } catch {
    return { followersCount: 0, followingCount: 0, isFollowing: false };
  }
}

export async function listFollowProfiles(
  targetUserId: string,
  kind: 'followers' | 'following',
): Promise<UserProfile[]> {
  try {
    const headers = await restHeaders(Boolean(useSupabaseAuth.getState().session));
    const url =
      kind === 'followers'
        ? `${SUPABASE_URL}/rest/v1/user_follows?following_id=eq.${encodeURIComponent(targetUserId)}&select=follower_id&limit=100`
        : `${SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${encodeURIComponent(targetUserId)}&select=following_id&limit=100`;
    const res = await fetch(url, { headers });
    if (!res.ok) return [];
    const rows = (await res.json()) as Array<Record<string, string>>;
    const ids = rows
      .map((r) => (kind === 'followers' ? r.follower_id : r.following_id))
      .filter((id): id is string => Boolean(id));
    if (!ids.length) return [];

    const inList = ids.map((id) => `"${id}"`).join(',');
    const profRes = await fetch(
      `${SUPABASE_URL}/rest/v1/user_profiles?user_id=in.(${encodeURIComponent(inList)})&select=*`,
      { headers },
    );
    if (!profRes.ok) return [];
    const profRows = (await profRes.json()) as Record<string, unknown>[];
    return profRows.map(parseProfileRow).filter((p): p is UserProfile => p !== null);
  } catch {
    return [];
  }
}

export async function toggleFollowUser(
  targetUserId: string,
  currentlyFollowing: boolean,
): Promise<{ ok: boolean; isFollowing: boolean; error?: string }> {
  const session = await ensureFreshSession();
  if (!session) return { ok: false, isFollowing: currentlyFollowing, error: 'Login dengan akun Wavly untuk follow.' };
  if (session.userId === targetUserId) return { ok: false, isFollowing: false };

  try {
    if (currentlyFollowing) {
      const res = await fetch(
        `${SUPABASE_URL}/rest/v1/user_follows?follower_id=eq.${encodeURIComponent(session.userId)}&following_id=eq.${encodeURIComponent(targetUserId)}`,
        {
          method: 'DELETE',
          headers: {
            apikey: SUPABASE_PUBLISHABLE_KEY,
            Authorization: `Bearer ${session.accessToken}`,
          },
        },
      );
      if (!res.ok) return { ok: false, isFollowing: true, error: 'Gagal unfollow.' };
      return { ok: true, isFollowing: false };
    }

    const res = await fetch(`${SUPABASE_URL}/rest/v1/user_follows`, {
      method: 'POST',
      headers: {
        apikey: SUPABASE_PUBLISHABLE_KEY,
        Authorization: `Bearer ${session.accessToken}`,
        'Content-Type': 'application/json',
        Prefer: 'resolution=ignore-duplicates',
      },
      body: JSON.stringify({
        follower_id: session.userId,
        following_id: targetUserId,
      }),
    });
    if (!res.ok) {
      const txt = await res.text().catch(() => '');
      checkMissingTable(res.status, txt);
      return { ok: false, isFollowing: false, error: 'Gagal follow pengguna.' };
    }
    return { ok: true, isFollowing: true };
  } catch {
    return { ok: false, isFollowing: currentlyFollowing, error: 'Koneksi bermasalah.' };
  }
}

function parseSharedPlaylistRow(row: Record<string, unknown>, owner: UserProfile | null): SharedPlaylistRecord | null {
  const id = typeof row.id === 'string' ? row.id : '';
  const ownerId = typeof row.owner_id === 'string' ? row.owner_id : '';
  const name = typeof row.name === 'string' ? row.name : '';
  if (!id || !name) return null;
  return {
    id,
    ownerId,
    sourcePlaylistId: typeof row.source_playlist_id === 'string' ? row.source_playlist_id : id,
    name,
    description: typeof row.description === 'string' ? row.description : '',
    coverImage: typeof row.cover_image === 'string' && row.cover_image.trim() ? row.cover_image : null,
    tracks: Array.isArray(row.tracks) ? (row.tracks as Track[]) : [],
    isPublic: row.is_public !== false,
    updatedAt: typeof row.updated_at === 'string' ? row.updated_at : new Date().toISOString(),
    owner,
  };
}

/**
 * Publishes or updates a local playlist into Supabase `shared_playlists` so anyone can open
 * `https://wavly-web.vercel.app/p/<shareId>` or `wavly://playlist/<shareId>` Spotify-style.
 */
export async function publishSharedPlaylist(
  playlist: LocalPlaylist,
): Promise<{ ok: boolean; shareId?: string; shareUrl?: string; error?: string }> {
  const session = await ensureFreshSession();
  if (!session) {
    return { ok: false, error: 'Login dengan akun Wavly terlebih dahulu untuk membuat link share playlist.' };
  }

  // Ensure owner has a public profile so the shared playlist shows their creator badge.
  if (!useSocialStore.getState().myProfile) {
    await ensureMyProfile();
  }

  try {
    // 1. Check if this playlist already has a published share row (keeps URL stable across devices).
    let existingId: string | null = null;
    const lookupRes = await fetch(
      `${SUPABASE_URL}/rest/v1/shared_playlists?owner_id=eq.${encodeURIComponent(session.userId)}&source_playlist_id=eq.${encodeURIComponent(playlist.id)}&select=id&limit=1`,
      {
        headers: {
          apikey: SUPABASE_PUBLISHABLE_KEY,
          Authorization: `Bearer ${session.accessToken}`,
        },
      },
    );
    if (lookupRes.ok) {
      const existingRows = (await lookupRes.json()) as Array<{ id?: string }>;
      if (existingRows[0]?.id) existingId = existingRows[0].id;
    } else {
      const txt = await lookupRes.text().catch(() => '');
      if (checkMissingTable(lookupRes.status, txt)) {
        return { ok: false, error: 'Tabel shared_playlists belum siap di Supabase (jalankan social_schema.sql).' };
      }
      if (lookupRes.status === 401 || lookupRes.status === 403 || txt.includes('42501')) {
        return { ok: false, error: 'Izin tabel shared_playlists belum di-GRANT di Supabase SQL Editor.' };
      }
    }

    const shareId = existingId || playlist.shareId?.trim() || randomShareId();
    const res = existingId
      ? await fetch(`${SUPABASE_URL}/rest/v1/shared_playlists?id=eq.${encodeURIComponent(existingId)}`, {
          method: 'PATCH',
          headers: {
            apikey: SUPABASE_PUBLISHABLE_KEY,
            Authorization: `Bearer ${session.accessToken}`,
            'Content-Type': 'application/json',
            Prefer: 'return=representation',
          },
          body: JSON.stringify({
            name: playlist.name,
            description: playlist.description ?? '',
            cover_image: playlist.coverImage ?? null,
            tracks: playlist.tracks,
            is_public: true,
            updated_at: new Date().toISOString(),
          }),
        })
      : await fetch(`${SUPABASE_URL}/rest/v1/shared_playlists`, {
          method: 'POST',
          headers: {
            apikey: SUPABASE_PUBLISHABLE_KEY,
            Authorization: `Bearer ${session.accessToken}`,
            'Content-Type': 'application/json',
            Prefer: 'return=representation',
          },
          body: JSON.stringify({
            id: shareId,
            owner_id: session.userId,
            source_playlist_id: playlist.id,
            name: playlist.name,
            description: playlist.description ?? '',
            cover_image: playlist.coverImage ?? null,
            tracks: playlist.tracks,
            is_public: true,
            updated_at: new Date().toISOString(),
          }),
        });

    if (!res.ok) {
      const txt = await res.text().catch(() => '');
      if (checkMissingTable(res.status, txt)) {
        return { ok: false, error: 'Tabel shared_playlists belum dibuat di Supabase (jalankan social_schema.sql).' };
      }
      if (res.status === 401 || res.status === 403 || txt.includes('42501')) {
        return { ok: false, error: 'Izin akses tabel Supabase ditolak (HTTP 403) — jalankan SQL GRANT di Supabase.' };
      }
      return { ok: false, error: `Gagal mempublikasikan playlist (HTTP ${res.status}).` };
    }
    const rows = (await res.json()) as Array<Record<string, unknown>>;
    const finalId = (typeof rows[0]?.id === 'string' && rows[0].id) || shareId;
    useLocalLibrary.getState().updatePlaylist(playlist.id, { shareId: finalId, isPublic: true });
    return {
      ok: true,
      shareId: finalId,
      shareUrl: `${PUBLIC_WEB_ORIGIN}/p/${encodeURIComponent(finalId)}`,
    };
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : 'Koneksi gagal.' };
  }
}

export async function fetchSharedPlaylist(shareId: string): Promise<SharedPlaylistRecord | null> {
  if (!shareId) return null;
  try {
    const headers = await restHeaders(Boolean(useSupabaseAuth.getState().session));
    const res = await fetch(
      `${SUPABASE_URL}/rest/v1/shared_playlists?id=eq.${encodeURIComponent(shareId)}&select=*&limit=1`,
      { headers },
    );
    if (!res.ok) {
      const txt = await res.text().catch(() => '');
      checkMissingTable(res.status, txt);
      return null;
    }
    const rows = (await res.json()) as Record<string, unknown>[];
    const row = rows[0];
    if (!row) return null;
    const ownerId = typeof row.owner_id === 'string' ? row.owner_id : '';
    const owner = ownerId ? await fetchProfileById(ownerId) : null;
    return parseSharedPlaylistRow(row, owner);
  } catch {
    return null;
  }
}

export async function fetchPublicPlaylistsByOwner(ownerId: string): Promise<SharedPlaylistRecord[]> {
  if (!ownerId) return [];
  try {
    const headers = await restHeaders(Boolean(useSupabaseAuth.getState().session));
    const res = await fetch(
      `${SUPABASE_URL}/rest/v1/shared_playlists?owner_id=eq.${encodeURIComponent(ownerId)}&is_public=eq.true&select=*&order=updated_at.desc&limit=30`,
      { headers },
    );
    if (!res.ok) return [];
    const rows = (await res.json()) as Record<string, unknown>[];
    return rows
      .map((r) => parseSharedPlaylistRow(r, null))
      .filter((p): p is SharedPlaylistRecord => p !== null);
  } catch {
    return [];
  }
}

/**
 * Compresses an uploaded image file (Avatar or Banner) to a crisp, lightweight WebP/JPEG data URL
 * so custom profile photos work out-of-the-box in Supabase `user_profiles` with zero bucket setup.
 */
export async function compressProfileImageFile(
  file: File,
  maxWidth: number,
  maxHeight: number,
  quality = 0.84,
): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error('Gagal membaca file gambar.'));
    reader.onload = () => {
      const img = new Image();
      img.onerror = () => reject(new Error('Format gambar tidak valid.'));
      img.onload = () => {
        const ratio = Math.min(maxWidth / img.width, maxHeight / img.height, 1);
        const w = Math.max(1, Math.round(img.width * ratio));
        const h = Math.max(1, Math.round(img.height * ratio));
        const canvas = document.createElement('canvas');
        canvas.width = w;
        canvas.height = h;
        const ctx = canvas.getContext('2d');
        if (!ctx) {
          reject(new Error('Canvas tidak tersedia.'));
          return;
        }
        ctx.drawImage(img, 0, 0, w, h);
        const webp = canvas.toDataURL('image/webp', quality);
        if (webp.startsWith('data:image/webp')) {
          resolve(webp);
        } else {
          resolve(canvas.toDataURL('image/jpeg', quality));
        }
      };
      img.src = String(reader.result);
    };
    reader.readAsDataURL(file);
  });
}
