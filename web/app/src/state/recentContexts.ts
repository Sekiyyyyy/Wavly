import { create } from 'zustand';

export interface RecentContext {
  key: string;
  kind: 'playlist' | 'album';
  id: string;
  title: string;
  subtitle: string;
  href: string;
  artworkUrl: string | null;
  playedAt: number;
}

const STORAGE_KEY = 'wavly:recent-contexts:v1';
const MAX_ITEMS = 12;

function loadRecentContexts(): RecentContext[] {
  try {
    if (typeof localStorage === 'undefined') return [];
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (x): x is RecentContext =>
          x &&
          typeof x === 'object' &&
          (x.kind === 'playlist' || x.kind === 'album') &&
          typeof x.id === 'string' &&
          typeof x.title === 'string' &&
          typeof x.href === 'string',
      )
      .slice(0, MAX_ITEMS);
  } catch {
    return [];
  }
}

function saveRecentContexts(items: RecentContext[]): void {
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(items));
    }
  } catch {
    // Ignore storage quota errors.
  }
}

interface RecentContextsState {
  items: RecentContext[];
  record: (ctx: Omit<RecentContext, 'key' | 'playedAt'>) => void;
  clear: () => void;
}

export const useRecentContexts = create<RecentContextsState>()((set, get) => ({
  items: loadRecentContexts(),
  record: (ctx) => {
    if (!ctx.id || !ctx.title.trim()) return;
    const key = `${ctx.kind}:${ctx.id}`;
    const entry: RecentContext = {
      ...ctx,
      key,
      playedAt: Date.now(),
    };
    const next = [entry, ...get().items.filter((x) => x.key !== key)].slice(0, MAX_ITEMS);
    saveRecentContexts(next);
    set({ items: next });
  },
  clear: () => {
    saveRecentContexts([]);
    set({ items: [] });
  },
}));
