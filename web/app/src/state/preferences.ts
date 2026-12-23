import { create } from 'zustand';

/** Choices of the Settings page that have no store of their own. */
interface Values {
  /** The blurred cover behind the glass panels. */
  coverWall: boolean;
  artwork: 'low' | 'default' | 'highest';
  /** The smallest audio stream there is, for a metered connection. */
  dataSaver: boolean;
  reduceMotion: boolean;
  customCssOn: boolean;
  customCss: string;
  /** 0 small, 1 normal, 2 large. */
  lyricSize: number;
  /** Words light up as they are sung, where the lyrics are timed by word. */
  lyricSweep: boolean;
  /** How much earlier the lyrics run than the song. */
  lyricOffsetMs: number;
}

interface PreferencesState extends Values {
  change: (values: Partial<Values>) => void;
}

const KEY = 'wavly:preferences';
export const LYRIC_OFFSET_LIMIT = 5000;
const DEFAULTS: Values = {
  coverWall: true,
  artwork: 'default',
  dataSaver: false,
  reduceMotion: false,
  customCssOn: false,
  customCss: '',
  lyricSize: 1,
  lyricSweep: true,
  lyricOffsetMs: 0,
};

/** Only what is known and of the right kind: the file is the listener's, and may be from another version. */
export function readPreferences(raw: string | null): Values {
  const values = { ...DEFAULTS };
  try {
    const saved = JSON.parse(raw ?? '{}') as Record<string, unknown>;
    for (const key of Object.keys(DEFAULTS) as (keyof Values)[]) {
      if (typeof saved[key] === typeof DEFAULTS[key]) Object.assign(values, { [key]: saved[key] });
    }
  } catch {
    // Unreadable: the defaults.
  }
  if (!['low', 'default', 'highest'].includes(values.artwork)) values.artwork = 'default';
  values.lyricSize = Math.min(2, Math.max(0, Math.round(values.lyricSize) || 0));
  values.lyricOffsetMs = Math.min(LYRIC_OFFSET_LIMIT, Math.max(-LYRIC_OFFSET_LIMIT, Math.round(values.lyricOffsetMs) || 0));
  return values;
}

function load(): Values {
  try {
    return readPreferences(localStorage.getItem(KEY));
  } catch {
    return { ...DEFAULTS };
  }
}

function applyToDom({ reduceMotion, customCssOn, customCss, lyricSize }: Values): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  root.toggleAttribute('data-reduce-motion', reduceMotion);
  root.style.setProperty('--lyric-scale', ['0.84', '1', '1.18'][lyricSize]!);
  let style = document.getElementById('wavly-custom-css');
  if (customCssOn && customCss) {
    if (!style) {
      style = document.createElement('style');
      style.id = 'wavly-custom-css';
      document.head.append(style);
    }
    style.textContent = customCss;
  } else {
    style?.remove();
  }
}

export const usePreferences = create<PreferencesState>()((set, get) => ({
  ...load(),
  change: (values) => {
    set(values);
    const { change: _, ...all } = get();
    try {
      localStorage.setItem(KEY, JSON.stringify(all));
    } catch {
      // Ignore storage access errors.
    }
    applyToDom(all);
  },
}));

applyToDom(usePreferences.getState());

const systemMotion = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;

/** Less motion, asked for in Settings or by the system. */
export function reducedMotion(): boolean {
  return usePreferences.getState().reduceMotion || (systemMotion?.matches ?? false);
}

export function onReducedMotion(changed: () => void): () => void {
  const unsubscribe = usePreferences.subscribe(changed);
  systemMotion?.addEventListener('change', changed);
  return () => {
    unsubscribe();
    systemMotion?.removeEventListener('change', changed);
  };
}
