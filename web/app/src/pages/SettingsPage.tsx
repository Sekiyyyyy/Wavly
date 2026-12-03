import { ChevronRight, Download, HardDrive, HardDriveDownload, Trash2, Users, Waves } from 'lucide-react';
import { lazy, Suspense, useState, type ComponentType, type ReactNode } from 'react';
import { PageHeader } from '@/components/PageHeader';
import { PrefetchLink } from '@/components/PrefetchLink';
import { Select } from '@/components/Select';
import { useDirectProxy } from '@/lib/directProxy';
import { isDesktopApp } from '@/lib/platform';
import { useParty } from '@/party/useParty';
import { AUTOMIX_BARS } from '@/playback/automix/choices';
import { useLocalLibrary } from '@/state/localLibrary';
import { formatBytes, useOfflineLibrary } from '@/state/offlineLibrary';
import { CROSSFADE_CHOICES, usePlayer } from '@/state/player';
import { Toggle } from './IntegrationSettings';
import { settingsUi } from './settingsStyles';

const LyricsSettings = lazy(() => import('@/shell/LyricsSettings').then((m) => ({ default: m.LyricsSettings })));

function Glyph({ Icon, color, ink }: { Icon: ComponentType<{ size?: number }>; color: string; ink?: string }) {
  return (
    <span className={settingsUi.integrationIcon} style={{ backgroundColor: color, ...(ink && { color: ink }) }}>
      <Icon size={15} />
    </span>
  );
}

function LinkRow({ to, icon, title, value }: { to: string; icon?: ReactNode; title: string; value?: string | null }) {
  return (
    <PrefetchLink to={to} className={`${icon ? settingsUi.integration : settingsUi.integrationPlain} ${settingsUi.linkRow}`}>
      {icon}
      <span className={settingsUi.integrationName}>{title}</span>
      <span className={settingsUi.value}>
        {value}
        <ChevronRight size={16} />
      </span>
    </PrefetchLink>
  );
}

/** Wavly Settings — clean standalone configuration with zero extension dependencies. */
export default function SettingsPage() {
  const directProxy = useDirectProxy();
  const party = useParty();
  const likedCount = useLocalLibrary((s) => s.liked.length);
  const historyCount = useLocalLibrary((s) => s.history.length);
  const playlistCount = useLocalLibrary((s) => s.playlists.length);
  const clearAll = useLocalLibrary((s) => s.clearAll);
  const offlineItems = useOfflineLibrary((s) => s.items);
  const offlineBytes = offlineItems.reduce((sum, i) => sum + i.sizeBytes, 0);
  const desktopApp = isDesktopApp();

  const autoplay = usePlayer((s) => s.autoplay);
  const crossfadeSec = usePlayer((s) => s.crossfadeSec);
  const automix = usePlayer((s) => s.automix);
  const automixBars = usePlayer((s) => s.automixBars);
  const showNerdStats = usePlayer((s) => s.showNerdStats);
  const { setAutoplay, setCrossfade, setAutomix, setAutomixBars, setShowNerdStats } = usePlayer.getState();
  const [lyrics, setLyrics] = useState(false);

  return (
    <div className={settingsUi.centered}>
      <PageHeader title="Settings" />
      <div className={settingsUi.body}>
        <h2 className={settingsUi.sectionHeader}>Wavly Engine</h2>
        <section className={settingsUi.group}>
          <div className={settingsUi.integration}>
            <Glyph Icon={Waves} color="#fa2d55" />
            <span className={settingsUi.integrationName}>Direct Stream Mode</span>
            <span className={settingsUi.value}>
              {directProxy.checking ? 'Checking…' : directProxy.available ? 'Active (No extension needed)' : 'Offline'}
            </span>
          </div>
          <LinkRow
            to="/listen-together"
            icon={<Glyph Icon={Users} color="#7c3aed" />}
            title="Listen Together"
            value={party.code ? `In party ${party.code}` : 'Listen in sync with friends'}
          />
        </section>

        <h2 className={settingsUi.sectionHeader}>Local Library (On-Device)</h2>
        <section className={settingsUi.group}>
          <div className={settingsUi.integration}>
            <Glyph Icon={HardDrive} color="#242430" />
            <span className={settingsUi.integrationName}>Saved Locally</span>
            <span className={settingsUi.value}>
              {likedCount} liked · {playlistCount} playlists · {historyCount} played
            </span>
          </div>
          <LinkRow
            to="/library/downloads"
            icon={<Glyph Icon={HardDriveDownload} color="#22c55e" />}
            title="Offline Downloads"
            value={
              offlineItems.length > 0
                ? `${offlineItems.length} tracks · ${formatBytes(offlineBytes)}`
                : 'No offline tracks'
            }
          />
          <button
            type="button"
            className={`${settingsUi.integration} ${settingsUi.linkRow}`}
            onClick={() => {
              if (window.confirm('Clear all local Liked Songs, Playlists, and Recently Played history?')) {
                clearAll();
              }
            }}
          >
            <Glyph Icon={Trash2} color="#ff3b30" />
            <span className={settingsUi.integrationName}>Clear Local Library Data</span>
            <span className={settingsUi.value}>Reset</span>
          </button>
        </section>
        <p className={settingsUi.footer}>
          Stored privately in your browser (no database or account required).
        </p>

        <h2 className={settingsUi.sectionHeader}>Playback</h2>
        <section className={settingsUi.group}>
          <Toggle
            label="AutoPlay"
            detail="When the queue ends, keep playing similar music."
            checked={autoplay}
            onChange={setAutoplay}
          />
          <label className={settingsUi.controlRow}>
            <span>Crossfade</span>
            <Select<number | 'automix'>
              label="Crossfade"
              value={automix ? 'automix' : crossfadeSec}
              options={[
                ...CROSSFADE_CHOICES.map((seconds) => ({ value: seconds, label: seconds === 0 ? 'Off' : `${seconds} seconds` })),
                { value: 'automix', label: 'Automix' },
              ]}
              onChange={(value) => (value === 'automix' ? setAutomix(true) : setCrossfade(value))}
            />
          </label>
          {automix && (
            <label className={settingsUi.controlRow}>
              <span>Blend Length</span>
              <Select
                label="Blend Length"
                value={automixBars}
                options={AUTOMIX_BARS.map((bars) => ({ value: bars, label: `Up to ${bars} bars` }))}
                onChange={setAutomixBars}
              />
            </label>
          )}
          <Toggle
            label="Show Stats for Nerds"
            detail="Codec, bitrate and sample rate under the artist in the full-screen player, and what Automix is doing."
            checked={showNerdStats}
            onChange={setShowNerdStats}
          />
        </section>
        {automix && (
          <p className={settingsUi.footer}>
            Automix finds each song’s tempo, key and phrases, then blends on the beat: the next song is time-stretched to match, and
            the bass swaps over halfway. Based on AutoMix by David Finnegan (AGPL-3.0).
          </p>
        )}

        <h2 className={settingsUi.sectionHeader}>Lyrics</h2>
        <section className={settingsUi.group}>
          <button className={`${settingsUi.integrationPlain} ${settingsUi.linkRow}`} onClick={() => setLyrics(true)}>
            <span className={settingsUi.integrationName}>Lyric Sources</span>
            <span className={settingsUi.value}>
              Order, sources, syllable timing
              <ChevronRight size={16} />
            </span>
          </button>
        </section>

        {!desktopApp && (
          <>
            <h2 className={settingsUi.sectionHeader}>Wavly Apps</h2>
            <section className={settingsUi.group}>
              <LinkRow
                to="/download"
                icon={<Glyph Icon={Download} color="#fa2d55" />}
                title="Download Portal"
                value="Windows .exe · Android .apk"
              />
            </section>
          </>
        )}
        <p className={settingsUi.footer}>
          Wavly — Obsidian &amp; Sonic Glass Music Player · Open-source under GPLv3.
        </p>
      </div>
      {lyrics && (
        <Suspense fallback={null}>
          <LyricsSettings onClose={() => setLyrics(false)} />
        </Suspense>
      )}
    </div>
  );
}
