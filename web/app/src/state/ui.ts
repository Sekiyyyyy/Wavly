import { create } from 'zustand';
import type { Track } from '@/data/music/types';

export type SidePanel = 'up-next' | 'lyrics' | null;

export interface CreatePlaylistModalOptions {
  initialTrack?: Track;
  defaultName?: string;
  /** Navigate to the newly created playlist immediately (default: true). */
  navigateAfter?: boolean;
}

export interface ConfirmDialogOptions {
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
}

interface PendingConfirm extends ConfirmDialogOptions {
  resolve: (accepted: boolean) => void;
}

interface UiState {
  /** The right-hand glass panel (Up Next or Lyrics). */
  sidePanel: SidePanel;
  prevSidePanel: Exclude<SidePanel, null> | null;
  toggleSidePanel: (panel: Exclude<SidePanel, null>) => void;
  closeSidePanel: () => void;
  /** The full-screen player: artwork, controls and lyrics over the living liquid backdrop. */
  fullScreen: boolean;
  setFullScreen: (open: boolean) => void;
  /** The sidebar as a drawer, below 484px where it's otherwise hidden. */
  drawerOpen: boolean;
  setDrawerOpen: (open: boolean) => void;
  /** Desktop sidebar minimized to a compact 72px icon rail. */
  sidebarCollapsed: boolean;
  toggleSidebar: () => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  /** Spotify-inspired right Now-Playing dock on desktop. */
  rightDockOpen: boolean;
  toggleRightDock: () => void;
  setRightDockOpen: (open: boolean) => void;
  /** Global Create Playlist modal (works in Web, Mobile, and Electron where window.prompt is unsupported). */
  createPlaylistModal: CreatePlaylistModalOptions | null;
  openCreatePlaylistModal: (opts?: CreatePlaylistModalOptions) => void;
  closeCreatePlaylistModal: () => void;
  /** Global Edit Playlist modal (name, description, custom cover image). */
  editPlaylistId: string | null;
  openEditPlaylistModal: (playlistId: string) => void;
  closeEditPlaylistModal: () => void;
  /** Global Aesthetic Music Share Card studio modal. */
  shareMusicTrack: Track | null;
  openShareMusicModal: (track: Track) => void;
  closeShareMusicModal: () => void;
  /** Global Confirm Dialog (replaces window.confirm across Web, Electron, and iOS). */
  confirmDialog: PendingConfirm | null;
  confirm: (opts: ConfirmDialogOptions) => Promise<boolean>;
  resolveConfirm: (accepted: boolean) => void;
  /** The extension install banner, dismissed for this tab only. */
  installBannerDismissed: boolean;
  dismissInstallBanner: () => void;
}

const BANNER_KEY = 'wavly:install-banner-dismissed';
const SIDEBAR_KEY = 'wavly:sidebar-collapsed';
const RIGHT_DOCK_KEY = 'wavly:right-dock-open';

function readBool(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key);
    if (raw === null) return fallback;
    return raw === '1';
  } catch {
    return fallback;
  }
}

function writeBool(key: string, value: boolean): void {
  try {
    localStorage.setItem(key, value ? '1' : '0');
  } catch {
    // Ignore storage errors in restricted environments.
  }
}

export const useUi = create<UiState>()((set, get) => ({
  sidePanel: null,
  prevSidePanel: null,
  toggleSidePanel: (panel) =>
    set((s) => {
      if (s.sidePanel === panel) {
        if (panel === 'up-next' && s.prevSidePanel === 'lyrics') {
          return { sidePanel: 'lyrics', prevSidePanel: null };
        }
        return { sidePanel: null, prevSidePanel: null };
      }
      return {
        sidePanel: panel,
        prevSidePanel: panel === 'up-next' && s.sidePanel === 'lyrics' ? 'lyrics' : null,
      };
    }),
  closeSidePanel: () =>
    set((s) =>
      s.sidePanel === 'up-next' && s.prevSidePanel === 'lyrics'
        ? { sidePanel: 'lyrics', prevSidePanel: null }
        : { sidePanel: null, prevSidePanel: null },
    ),
  fullScreen: false,
  setFullScreen: (fullScreen) => set({ fullScreen }),
  drawerOpen: false,
  setDrawerOpen: (drawerOpen) => set({ drawerOpen }),
  sidebarCollapsed: readBool(SIDEBAR_KEY, false),
  toggleSidebar: () =>
    set((s) => {
      const next = !s.sidebarCollapsed;
      writeBool(SIDEBAR_KEY, next);
      return { sidebarCollapsed: next };
    }),
  setSidebarCollapsed: (sidebarCollapsed) => {
    writeBool(SIDEBAR_KEY, sidebarCollapsed);
    set({ sidebarCollapsed });
  },
  // Open by default on wide desktop screens so the Now Playing dock shines immediately.
  rightDockOpen: readBool(RIGHT_DOCK_KEY, typeof window === 'undefined' ? true : window.innerWidth >= 1180),
  toggleRightDock: () =>
    set((s) => {
      const next = !s.rightDockOpen;
      writeBool(RIGHT_DOCK_KEY, next);
      return { rightDockOpen: next, ...(next ? { sidePanel: null } : {}) };
    }),
  setRightDockOpen: (rightDockOpen) => {
    writeBool(RIGHT_DOCK_KEY, rightDockOpen);
    set({ rightDockOpen });
  },
  createPlaylistModal: null,
  openCreatePlaylistModal: (opts = {}) => set({ createPlaylistModal: opts }),
  closeCreatePlaylistModal: () => set({ createPlaylistModal: null }),
  editPlaylistId: null,
  openEditPlaylistModal: (playlistId) => set({ editPlaylistId: playlistId }),
  closeEditPlaylistModal: () => set({ editPlaylistId: null }),
  shareMusicTrack: null,
  openShareMusicModal: (track) => set({ shareMusicTrack: track }),
  closeShareMusicModal: () => set({ shareMusicTrack: null }),
  confirmDialog: null,
  confirm: (opts) =>
    new Promise<boolean>((resolve) => {
      const prev = get().confirmDialog;
      if (prev) prev.resolve(false);
      set({ confirmDialog: { ...opts, resolve } });
    }),
  resolveConfirm: (accepted) => {
    const cur = get().confirmDialog;
    set({ confirmDialog: null });
    cur?.resolve(accepted);
  },
  installBannerDismissed: sessionStorage.getItem(BANNER_KEY) === '1',
  dismissInstallBanner: () => {
    sessionStorage.setItem(BANNER_KEY, '1');
    set({ installBannerDismissed: true });
  },
}));

if (import.meta.env.DEV) Object.assign(window, { __bcUi: useUi });
