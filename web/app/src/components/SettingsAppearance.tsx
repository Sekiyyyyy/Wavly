import { Check, RotateCcw } from 'lucide-react';
import { EQ_LABELS, EQ_PRESETS, useAudioEq, type EqPresetId } from '@/playback/audioEq';
import { WAVLY_THEMES, useTheme } from '@/state/theme';
import { settingsUi } from '@/pages/settingsStyles';

const PRESET_LIST: Exclude<EqPresetId, 'custom'>[] = ['flat', 'bass', 'vocal', 'night', 'electronic', 'acoustic'];

function formatDb(value: number): string {
  if (Math.abs(value) < 0.1) return '0';
  return value > 0 ? `+${value % 1 === 0 ? value : value.toFixed(1)}` : `${value % 1 === 0 ? value : value.toFixed(1)}`;
}

/** Clean 2x2 theme gallery rendered exclusively inside Settings (never crowding Home/TopBar). */
export function AppearanceSection() {
  const theme = useTheme((s) => s.theme);
  const setTheme = useTheme((s) => s.setTheme);
  const surface = useTheme((s) => s.surface);
  const setSurface = useTheme((s) => s.setSurface);

  return (
    <>
      <h2 className={settingsUi.sectionHeader}>Appearance</h2>
      <div className="grid grid-cols-2 gap-2.5 max-sm:grid-cols-1">
        {WAVLY_THEMES.map((meta) => {
          const active = theme === meta.id;
          return (
            <button
              key={meta.id}
              type="button"
              onClick={() => setTheme(meta.id)}
              aria-pressed={active}
              className={`group flex cursor-pointer flex-col items-stretch rounded-[12px] border p-3 text-left transition-colors ${
                active
                  ? 'border-key bg-nav-selected'
                  : 'border-(--panel-stroke) bg-quinary hover:bg-quaternary'
              }`}
            >
              {/* Crisp miniature inset-panel preview */}
              <div
                className="mb-2.5 grid h-[64px] flex-none grid-cols-[34px_1fr_42px] gap-1.5 rounded-[8px] border border-divider/60 p-1.5"
                style={{ background: meta.frameBg }}
                aria-hidden="true"
              >
                <span className="rounded-[4px] border border-black/10" style={{ background: meta.panelBg }} />
                <span className="relative overflow-hidden rounded-[4px] border border-black/10" style={{ background: meta.stageGradient }}>
                  <span
                    className="absolute bottom-1.5 left-1.5 h-[3px] w-7 rounded-full"
                    style={{ background: meta.accentSwatch }}
                  />
                </span>
                <span className="rounded-[4px] border border-black/10" style={{ background: meta.dockGradient }} />
              </div>

              <div className="flex items-center justify-between gap-2">
                <span className="type-body-emphasized text-primary">{meta.name}</span>
                {active && (
                  <span className="grid size-5 flex-none place-items-center rounded-full bg-key text-white">
                    <Check size={12} strokeWidth={3} />
                  </span>
                )}
              </div>
              <p className="mt-1 type-caption-1 leading-snug text-secondary">{meta.description}</p>
            </button>
          );
        })}
      </div>
      <section className={`${settingsUi.group} mt-2.5`}>
        <label className={settingsUi.controlRow}>
          <span className={settingsUi.rowText}>
            <span>Liquid Glass</span>
            <span className={settingsUi.rowDetail}>The blurred cover shines through the panels. Off is solid, and lighter.</span>
          </span>
          <input
            type="checkbox"
            className={settingsUi.switch}
            checked={surface === 'glass'}
            onChange={(e) => setSurface(e.target.checked ? 'glass' : 'solid')}
          />
        </label>
      </section>
    </>
  );
}

/** Real 10-band Web Audio equalizer wired lazily into playback master output. */
export function EqualizerSection() {
  const enabled = useAudioEq((s) => s.enabled);
  const preset = useAudioEq((s) => s.preset);
  const gains = useAudioEq((s) => s.gains);
  const setEnabled = useAudioEq((s) => s.setEnabled);
  const setPreset = useAudioEq((s) => s.setPreset);
  const setBand = useAudioEq((s) => s.setBand);
  const reset = useAudioEq((s) => s.reset);

  return (
    <>
      <h2 className={settingsUi.sectionHeader}>Audio Equalizer</h2>
      <section className={settingsUi.group}>
        <label className={settingsUi.controlRow}>
          <span className={settingsUi.rowText}>
            <span>10-Band Equalizer</span>
            <span className={settingsUi.rowDetail}>
              Real-time Web Audio shaping (active for direct &amp; offline streams).
            </span>
          </span>
          <input
            type="checkbox"
            className={settingsUi.switch}
            checked={enabled}
            onChange={(e) => setEnabled(e.target.checked)}
          />
        </label>

        <div className="border-t border-divider px-4 py-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="EQ presets">
              {PRESET_LIST.map((id) => (
                <button
                  key={id}
                  type="button"
                  onClick={() => setPreset(id)}
                  className={`h-7 cursor-pointer rounded-pill px-2.5 type-caption-1 font-semibold transition-colors ${
                    preset === id && (enabled || id === 'flat')
                      ? 'bg-pill-bg text-pill'
                      : 'bg-quaternary text-secondary hover:text-primary'
                  }`}
                >
                  {EQ_PRESETS[id].label}
                </button>
              ))}
            </div>
            <button
              type="button"
              onClick={reset}
              className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-pill px-2.5 type-caption-1 text-secondary transition-colors hover:bg-quaternary hover:text-primary"
              title="Reset equalizer to flat"
            >
              <RotateCcw size={12} />
              <span>Reset</span>
            </button>
          </div>

          <div
            className={`relative mt-5 grid grid-cols-10 items-center justify-items-center gap-1.5 transition-opacity max-sm:gap-0.5 ${
              enabled ? 'opacity-100' : 'opacity-45'
            }`}
          >
            {/* Subtle 0 dB center hairline */}
            <div
              className="pointer-events-none absolute right-2 left-2 top-[72px] h-px bg-divider"
              aria-hidden="true"
            />
            {EQ_LABELS.map((label, idx) => {
              const value = gains[idx] ?? 0;
              return (
                <div key={label} className="relative z-1 flex flex-col items-center gap-1.5">
                  <span className="h-3.5 tabular-nums type-caption-2 text-tertiary">{formatDb(value)}</span>
                  <input
                    type="range"
                    min={-12}
                    max={12}
                    step={0.5}
                    value={value}
                    aria-label={`${label} Hz gain`}
                    onChange={(e) => setBand(idx, Number(e.target.value))}
                    className="wavly-eq-slider"
                  />
                  <span className="tabular-nums type-caption-2 text-secondary">{label}</span>
                </div>
              );
            })}
          </div>
        </div>
      </section>
    </>
  );
}
