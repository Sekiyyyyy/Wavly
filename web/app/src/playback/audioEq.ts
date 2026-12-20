import { create } from 'zustand';

export const EQ_FREQUENCIES = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;

export const EQ_LABELS = ['32', '64', '125', '250', '500', '1k', '2k', '4k', '8k', '16k'] as const;

export type EqPresetId = 'flat' | 'bass' | 'vocal' | 'night' | 'electronic' | 'acoustic' | 'custom';

export const EQ_PRESETS: Record<Exclude<EqPresetId, 'custom'>, { label: string; gains: number[] }> = {
  flat: { label: 'Flat', gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  bass: { label: 'Bass Boost', gains: [6, 5, 3.5, 1.5, 0, -0.5, 0, 1, 1.5, 1] },
  vocal: { label: 'Vocal', gains: [-2, -1.5, -0.5, 1, 3, 4, 3.5, 2, 0.5, -0.5] },
  night: { label: 'Late Night', gains: [3.5, 2.5, 1, 0, -1, -1.5, -0.5, -2, -3, -3.5] },
  electronic: { label: 'Electronic', gains: [4.5, 4, 2, 0, -1.5, 0, 1.5, 3, 4, 4.5] },
  acoustic: { label: 'Acoustic', gains: [2, 1.5, 0.5, 1, 1.5, 1, 2, 3, 2.5, 1.5] },
};

const STORAGE_KEY = 'wavly:eq:v1';

interface PersistedEq {
  enabled: boolean;
  preset: EqPresetId;
  gains: number[];
}

function clampGain(v: number): number {
  if (!Number.isFinite(v)) return 0;
  return Math.max(-12, Math.min(12, Math.round(v * 2) / 2));
}

function loadEq(): PersistedEq {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { enabled: false, preset: 'flat', gains: [...EQ_PRESETS.flat.gains] };
    const parsed = JSON.parse(raw) as Partial<PersistedEq>;
    const gains =
      Array.isArray(parsed.gains) && parsed.gains.length === 10
        ? parsed.gains.map((g) => clampGain(Number(g)))
        : [...EQ_PRESETS.flat.gains];
    const preset: EqPresetId =
      parsed.preset && (parsed.preset === 'custom' || parsed.preset in EQ_PRESETS) ? parsed.preset : 'custom';
    return { enabled: Boolean(parsed.enabled), preset, gains };
  } catch {
    return { enabled: false, preset: 'flat', gains: [...EQ_PRESETS.flat.gains] };
  }
}

function saveEq(next: PersistedEq): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Ignore quota errors.
  }
}

export function isEqFlat(gains: number[]): boolean {
  return gains.every((g) => Math.abs(g) < 0.01);
}

/** 10-band cascaded Web Audio BiquadFilterNode chain placed between master gain and destination. */
export class MasterEqChain {
  readonly input: BiquadFilterNode;
  readonly output: BiquadFilterNode;
  private readonly filters: BiquadFilterNode[];

  constructor(private readonly ctx: BaseAudioContext) {
    this.filters = EQ_FREQUENCIES.map((freq, idx) => {
      const type: BiquadFilterType =
        idx === 0 ? 'lowshelf' : idx === EQ_FREQUENCIES.length - 1 ? 'highshelf' : 'peaking';
      return new BiquadFilterNode(ctx, {
        type,
        frequency: freq,
        ...(type === 'peaking' ? { Q: 1.4 } : {}),
        gain: 0,
      });
    });
    for (let i = 0; i < this.filters.length - 1; i++) {
      this.filters[i]!.connect(this.filters[i + 1]!);
    }
    this.input = this.filters[0]!;
    this.output = this.filters[this.filters.length - 1]!;
  }

  apply(enabled: boolean, gains: number[]): void {
    const now = this.ctx.currentTime;
    this.filters.forEach((filter, idx) => {
      const target = enabled ? clampGain(gains[idx] ?? 0) : 0;
      try {
        filter.gain.setTargetAtTime(target, now, 0.025);
      } catch {
        filter.gain.value = target;
      }
    });
  }
}

interface EqState extends PersistedEq {
  setEnabled: (enabled: boolean) => void;
  setPreset: (preset: Exclude<EqPresetId, 'custom'>) => void;
  setBand: (index: number, db: number) => void;
  reset: () => void;
}

const initial = loadEq();
let onEqChangeHook: ((enabled: boolean, gains: number[]) => void) | null = null;

/** Registered once by player.ts so EQ changes lazily wake/update the shared Web Audio master EQ. */
export function registerEqListener(fn: (enabled: boolean, gains: number[]) => void): void {
  onEqChangeHook = fn;
}

export const useAudioEq = create<EqState>()((set, get) => ({
  ...initial,
  setEnabled: (enabled) => {
    const next = { enabled, preset: get().preset, gains: get().gains };
    saveEq(next);
    set(next);
    onEqChangeHook?.(next.enabled, next.gains);
  },
  setPreset: (preset) => {
    const gains = [...EQ_PRESETS[preset].gains];
    const enabled = preset === 'flat' ? get().enabled : true;
    const next: PersistedEq = { enabled, preset, gains };
    saveEq(next);
    set(next);
    onEqChangeHook?.(next.enabled, next.gains);
  },
  setBand: (index, db) => {
    const gains = [...get().gains];
    gains[index] = clampGain(db);
    const next: PersistedEq = { enabled: true, preset: 'custom', gains };
    saveEq(next);
    set(next);
    onEqChangeHook?.(next.enabled, next.gains);
  },
  reset: () => {
    const next: PersistedEq = { enabled: false, preset: 'flat', gains: [...EQ_PRESETS.flat.gains] };
    saveEq(next);
    set(next);
    onEqChangeHook?.(next.enabled, next.gains);
  },
}));
