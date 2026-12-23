import { create } from 'zustand';

export type WavlyThemeId = 'dynamic' | 'obsidian' | 'vinyl' | 'pearl';

export interface WavlyThemeMeta {
  id: WavlyThemeId;
  name: string;
  description: string;
  dark: boolean;
  frameBg: string;
  panelBg: string;
  stageGradient: string;
  dockGradient: string;
  accentSwatch: string;
}

export const WAVLY_THEMES: WavlyThemeMeta[] = [
  {
    id: 'dynamic',
    name: 'Dynamic Cover',
    description: 'Cover-derived wash over deep matte panels.',
    dark: true,
    frameBg: '#070709',
    panelBg: '#121216',
    stageGradient: 'linear-gradient(180deg, rgba(62, 106, 152, 0.42) 0%, #121216 74%)',
    dockGradient: 'linear-gradient(180deg, rgba(62, 106, 152, 0.28) 0%, #121216 78%)',
    accentSwatch: '#fa2d55',
  },
  {
    id: 'obsidian',
    name: 'Obsidian',
    description: 'Pure OLED black with zero background tint.',
    dark: true,
    frameBg: '#000000',
    panelBg: '#0d0d10',
    stageGradient: '#0d0d10',
    dockGradient: '#0d0d10',
    accentSwatch: '#fa2d55',
  },
  {
    id: 'vinyl',
    name: 'Warm Vinyl',
    description: 'Espresso charcoal with soft amber accents.',
    dark: true,
    frameBg: '#0e0b09',
    panelBg: '#171310',
    stageGradient: 'linear-gradient(180deg, rgba(229, 169, 106, 0.22) 0%, #171310 74%)',
    dockGradient: 'linear-gradient(180deg, rgba(229, 169, 106, 0.14) 0%, #171310 78%)',
    accentSwatch: '#e5a96a',
  },
  {
    id: 'pearl',
    name: 'Pearl Light',
    description: 'Warm-paper daylight surfaces without glare.',
    dark: false,
    frameBg: '#e7e5e0',
    panelBg: '#faf9f6',
    stageGradient: 'linear-gradient(180deg, rgba(198, 72, 98, 0.08) 0%, #faf9f6 74%)',
    dockGradient: '#faf9f6',
    accentSwatch: '#c82348',
  },
];

export const THEME_STORAGE_KEY = 'wavly:theme';
const SURFACE_STORAGE_KEY = 'wavly:surface';

/** Liquid Glass lets the blurred cover through the panels; Solid paints them opaque. */
export type WavlySurface = 'glass' | 'solid';

const VALID_THEMES = new Set<WavlyThemeId>(['dynamic', 'obsidian', 'vinyl', 'pearl']);

function readInitialTheme(): WavlyThemeId {
  try {
    const raw = localStorage.getItem(THEME_STORAGE_KEY) as WavlyThemeId | null;
    if (raw && VALID_THEMES.has(raw)) return raw;
  } catch {
    // Ignore storage access errors.
  }
  return 'dynamic';
}

function readInitialSurface(): WavlySurface {
  try {
    const raw = localStorage.getItem(SURFACE_STORAGE_KEY);
    if (raw === 'solid' || raw === 'glass') return raw;
    return window.matchMedia('(prefers-reduced-transparency: reduce)').matches ? 'solid' : 'glass';
  } catch {
    return 'glass';
  }
}

export function applyThemeToDom(theme: WavlyThemeId, surface: WavlySurface = 'glass'): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.surface = surface;
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) {
    const bg = WAVLY_THEMES.find((t) => t.id === theme)?.frameBg ?? '#070709';
    meta.setAttribute('content', bg);
  }
}

export function applyDynamicCoverRgb(rgb: [number, number, number] | null): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  if (!rgb) {
    root.style.removeProperty('--cover-r');
    root.style.removeProperty('--cover-g');
    root.style.removeProperty('--cover-b');
    return;
  }
  root.style.setProperty('--cover-r', String(rgb[0]));
  root.style.setProperty('--cover-g', String(rgb[1]));
  root.style.setProperty('--cover-b', String(rgb[2]));
}

interface ThemeState {
  theme: WavlyThemeId;
  surface: WavlySurface;
  setTheme: (theme: WavlyThemeId) => void;
  setSurface: (surface: WavlySurface) => void;
}

export const useTheme = create<ThemeState>()((set, get) => ({
  theme: readInitialTheme(),
  surface: readInitialSurface(),
  setTheme: (theme) => {
    try {
      localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Ignore storage access errors.
    }
    applyThemeToDom(theme, get().surface);
    set({ theme });
  },
  setSurface: (surface) => {
    try {
      localStorage.setItem(SURFACE_STORAGE_KEY, surface);
    } catch {
      // Ignore storage access errors.
    }
    applyThemeToDom(get().theme, surface);
    set({ surface });
  },
}));
