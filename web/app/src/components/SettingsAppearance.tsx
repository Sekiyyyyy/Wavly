import { Check, RotateCcw } from 'lucide-react';
import { EQ_LABELS, EQ_PRESETS, useAudioEq, type EqPresetId } from '@/playback/audioEq';
import { WAVLY_THEMES, useTheme } from '@/state/theme';
import { usePreferences } from '@/state/preferences';
import { useUi } from '@/state/ui';
import { Toggle } from '@/pages/IntegrationSettings';
import { settingsUi } from '@/pages/settingsStyles';
import { Segmented } from './Segmented';
import { SettingRow } from './SettingsSections';

const PRESET_LIST: Exclude<EqPresetId, 'custom'>[] = ['flat', 'bass', 'vocal', 'night', 'electronic', 'acoustic'];

function formatDb(value: number): string {
  if (Math.abs(value) < 0.1) return '0';
  return value > 0 ? `+${value % 1 === 0 ? value : value.toFixed(1)}` : `${value % 1 === 0 ? value : value.toFixed(1)}`;
}

/** The four looks, each with a small picture of itself, and how everything is drawn. */
export function AppearanceSection() {
  const { theme, setTheme, surface, setSurface } = useTheme();
  const { coverWall, artwork, reduceMotion, customCssOn, customCss, change } = usePreferences();
  const sidebarCollapsed = useUi((s) => s.sidebarCollapsed);
  const setSidebarCollapsed = useUi((s) => s.setSidebarCollapsed);

  return (
    <>
      <h2 className={settingsUi.sectionHeader}>Appearance</h2>
      <div className="mb-2 grid grid-cols-2 gap-3 max-md:grid-cols-1">
        {WAVLY_THEMES.map((meta) => {
          const active = theme === meta.id;
          return (
            <button
              key={meta.id}
              type="button"
              onClick={() => setTheme(meta.id)}
              aria-pressed={active}
              className={`flex cursor-pointer items-center gap-4 rounded-[18px] bg-quinary p-3 text-left transition-colors hover:bg-quaternary ${
                active ? 'shadow-[inset_0_0_0_2px_var(--keyColor)]' : 'shadow-[inset_0_0_0_1px_var(--panel-stroke)]'
              }`}
            >
              {/* The window in small: sidebar, page, player. */}
              <span
                className="grid h-[60px] w-[84px] flex-none grid-cols-[18px_50px] grid-rows-[32px_12px] gap-1 rounded-[10px] p-1.5"
                style={{ background: meta.frameBg }}
                aria-hidden="true"
              >
                <span className="row-span-2 rounded-[5px]" style={{ background: meta.panelBg }} />
                <span className="rounded-[5px]" style={{ background: meta.panelBg }} />
                <span className="flex items-center rounded-full px-[5px]" style={{ background: meta.panelBg }}>
                  <span className="h-[2.5px] w-6 rounded-full" style={{ background: meta.accentSwatch }} />
                </span>
              </span>
              <span className="min-w-0 flex-1">
                <span className="block type-[600_14px/20px] text-primary">{meta.name}</span>
                <span className="block type-body-tall text-secondary">{meta.description}</span>
              </span>
              {active && <Check size={18} strokeWidth={2.4} className="mr-1 flex-none self-start text-key" />}
            </button>
          );
        })}
      </div>
      <section className={settingsUi.group}>
        <SettingRow label="Surfaces">
          <Segmented
            label="Surfaces"
            value={surface}
            options={[
              { value: 'glass', label: 'Liquid Glass' },
              { value: 'solid', label: 'Solid' },
            ]}
            onChange={setSurface}
          />
        </SettingRow>
        <p data-note className={settingsUi.note}>
          {surface === 'solid' ? 'Opaque panels. The lightest choice for your graphics card.' : 'Panels let what is behind them shine through.'}
        </p>
        <Toggle label="Blurred artwork" checked={coverWall} onChange={(on) => change({ coverWall: on })} />
        <SettingRow label="Artwork quality">
          <Segmented
            label="Artwork quality"
            value={artwork}
            options={[
              { value: 'low', label: 'Low' },
              { value: 'default', label: 'Default' },
              { value: 'highest', label: 'Highest' },
            ]}
            onChange={(value) => change({ artwork: value })}
          />
        </SettingRow>
        <p data-note className={settingsUi.note}>
          {artwork === 'low'
            ? 'Loads smaller covers. Saves traffic and memory, but looks soft.'
            : artwork === 'highest'
              ? 'Loads large covers wherever they are shown.'
              : 'Loads covers as large as they are shown.'}
        </p>
        <Toggle label="Reduce motion" checked={reduceMotion} onChange={(on) => change({ reduceMotion: on })} />
        <Toggle label="Narrow sidebar" checked={sidebarCollapsed} onChange={setSidebarCollapsed} />
        <Toggle label="Custom CSS" checked={customCssOn} onChange={(on) => change({ customCssOn: on })} />
        {customCssOn && (
          <textarea
            value={customCss}
            onChange={(e) => change({ customCss: e.currentTarget.value })}
            spellCheck={false}
            aria-label="Custom CSS"
            placeholder={':root {\n  --keyColor: #cba6f7;\n}'}
            className="min-h-[140px] resize-y px-[15px] py-3 font-mono text-[12.5px] leading-[1.55] text-primary outline-none placeholder:text-tertiary"
          />
        )}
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
      <h2 className={settingsUi.sectionHeader}>Equalizer</h2>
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

        <div className="px-4 py-4">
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
