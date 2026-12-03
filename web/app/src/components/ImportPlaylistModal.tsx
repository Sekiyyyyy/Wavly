import {
  AlertCircle,
  Check,
  FileText,
  Heart,
  Link2,
  Loader2,
  RefreshCw,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { PlatformMark } from '@/components/icons/PlatformIcons';
import {
  detectPlaylistSource,
  importPlaylistFromUrl,
  matchRawTracksToWavly,
  parsePlaylistFile,
  type RawImportTrack,
} from '@/data/import/playlistImporter';
import { useConnectedAccounts, type RemoteUserPlaylist } from '@/state/connectedAccounts';
import { useLocalLibrary } from '@/state/localLibrary';

type ImportTab = 'link' | 'accounts' | 'file';

const PROVIDER_ACCENT: Record<string, string> = {
  spotify: '#1DB954',
  'youtube-music': '#FF3B30',
  'apple-music': '#FA2D55',
  deezer: '#A238FF',
  soundcloud: '#FF6B2B',
  lastfm: '#E53935',
  listenbrainz: '#EB743B',
};

const PROVIDER_LABEL: Record<string, string> = {
  spotify: 'Spotify',
  'youtube-music': 'YouTube Music',
  'apple-music': 'Apple Music',
  deezer: 'Deezer',
  soundcloud: 'SoundCloud',
  lastfm: 'Last.fm',
  listenbrainz: 'ListenBrainz',
};

/**
 * Clean obsidian sheet for importing playlists from URLs, connected accounts, or local files.
 * Follows restrained hardware/Apple-Music typography with zero decorative clutter.
 */
export function ImportPlaylistModal({
  initialTab = 'link',
  onClose,
}: {
  initialTab?: ImportTab;
  onClose: () => void;
}) {
  const navigate = useNavigate();
  const createPlaylistWithTracks = useLocalLibrary((s) => s.createPlaylistWithTracks);
  const fetchConnectedPlaylists = useConnectedAccounts((s) => s.fetchConnectedPlaylists);
  const fetchLastFmLovedTracks = useConnectedAccounts((s) => s.fetchLastFmLovedTracks);
  const remotePlaylists = useConnectedAccounts((s) => s.connectedPlaylists);
  const loadingRemote = useConnectedAccounts((s) => s.playlistsLoading);
  const remoteError = useConnectedAccounts((s) => s.playlistsError);
  const lastFm = useConnectedAccounts((s) => s.lastFm);
  const desktop = useConnectedAccounts((s) => s.desktop);
  const deezer = useConnectedAccounts((s) => s.deezer);
  const listenBrainz = useConnectedAccounts((s) => s.listenBrainz);

  const [tab, setTab] = useState<ImportTab>(initialTab);
  const [url, setUrl] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [stageText, setStageText] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [unmatched, setUnmatched] = useState<RawImportTrack[] | null>(null);
  const [importedId, setImportedId] = useState<string | null>(null);
  const [importedCount, setImportedCount] = useState(0);
  const [dragging, setDragging] = useState(false);

  const fileRef = useRef<HTMLInputElement | null>(null);
  const urlInputRef = useRef<HTMLInputElement | null>(null);

  const busy = busyId !== null;
  const detected = useMemo(() => detectPlaylistSource(url), [url]);

  const hasAnyConnectedAccount =
    desktop.youtubeMusic.connected ||
    desktop.spotify.connected ||
    Boolean(deezer) ||
    Boolean(listenBrainz) ||
    Boolean(lastFm);

  useEffect(() => {
    if (tab === 'link') {
      const t = window.setTimeout(() => urlInputRef.current?.focus(), 30);
      return () => window.clearTimeout(t);
    }
  }, [tab]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !busy) onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [busy, onClose]);

  useEffect(() => {
    if (tab !== 'accounts' || !hasAnyConnectedAccount) return;
    void fetchConnectedPlaylists();
  }, [tab, hasAnyConnectedAccount, fetchConnectedPlaylists]);

  const finishImport = (
    title: string,
    tracks: Parameters<typeof createPlaylistWithTracks>[1],
    missed: RawImportTrack[],
    meta?: { description?: string; coverImage?: string | null },
  ) => {
    if (tracks.length === 0) {
      setError('No matching tracks were found in the catalog.');
      return;
    }
    const created = createPlaylistWithTracks(title, tracks, meta);
    setImportedId(created.id);
    setImportedCount(created.tracks.length);
    if (missed.length === 0) {
      onClose();
      navigate(`/library/playlist/${encodeURIComponent(created.id)}`);
    } else {
      setUnmatched(missed);
    }
  };

  const handleImportLink = async (e?: React.FormEvent) => {
    e?.preventDefault();
    if (!url.trim() || busy) return;
    setBusyId('link');
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText('Reading playlist…');
    try {
      const result = await importPlaylistFromUrl(url.trim(), (stage, done, total) => {
        if (stage === 'fetching') {
          setStageText('Reading playlist…');
        } else {
          setStageText(`Matching ${done} of ${total} tracks…`);
          setProgress({ done, total });
        }
      });
      finishImport(result.title, result.tracks, result.unmatched, {
        description: result.description,
        coverImage: result.coverImage,
      });
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not import playlist from this link.');
    } finally {
      setBusyId(null);
      setStageText(null);
    }
  };

  const handleFileChange = async (file: File | null | undefined) => {
    if (!file || busy) return;
    setBusyId('file');
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText(`Reading ${file.name}…`);
    try {
      const text = await file.text();
      const parsed = parsePlaylistFile(file.name, text);
      if (parsed.rawTracks.length === 0) {
        throw new Error('No readable tracks found in this file.');
      }
      const { tracks, unmatched: missed } = await matchRawTracksToWavly(parsed.rawTracks, (done, total) => {
        setStageText(`Matching ${done} of ${total} tracks…`);
        setProgress({ done, total });
      });
      finishImport(parsed.title, tracks, missed);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not read playlist file.');
    } finally {
      setBusyId(null);
      setStageText(null);
      if (fileRef.current) fileRef.current.value = '';
    }
  };

  const handleImportRemote = async (pl: RemoteUserPlaylist) => {
    if (busy) return;
    const key = `${pl.provider}:${pl.id}`;
    setBusyId(key);
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText(`Fetching "${pl.title}"…`);
    try {
      if (pl.provider === 'spotify' && window.wavlyDesktop?.fetchSpotifyPlaylistTracks) {
        const res = await window.wavlyDesktop.fetchSpotifyPlaylistTracks(pl.id);
        if (!res.ok || !res.tracks) {
          throw new Error(res.error || 'Could not load tracks from Spotify.');
        }
        const { tracks, unmatched: missed } = await matchRawTracksToWavly(res.tracks, (done, total) => {
          setStageText(`Matching ${done} of ${total} tracks…`);
          setProgress({ done, total });
        });
        finishImport(res.title || pl.title, tracks, missed, {
          description: res.description,
          coverImage: res.coverImage || pl.thumbnail || null,
        });
        return;
      }

      if (pl.provider === 'listenbrainz') {
        const res = await fetch(
          `/__wavly_proxy?url=${encodeURIComponent(`https://api.listenbrainz.org/1/playlist/${encodeURIComponent(pl.id)}`)}`,
        );
        if (!res.ok) throw new Error(`ListenBrainz returned HTTP ${res.status}`);
        const json = (await res.json()) as {
          playlist?: { title?: string; track?: Array<{ title?: string; creator?: string; album?: string }> };
        };
        const raw: RawImportTrack[] = (json.playlist?.track ?? [])
          .filter((t) => t.title)
          .map((t) => ({ title: t.title!, artist: t.creator ?? '', album: t.album ?? null }));
        const { tracks, unmatched: missed } = await matchRawTracksToWavly(raw, (done, total) => {
          setStageText(`Matching ${done} of ${total} tracks…`);
          setProgress({ done, total });
        });
        finishImport(json.playlist?.title || pl.title, tracks, missed);
        return;
      }

      if (pl.importUrl) {
        const result = await importPlaylistFromUrl(pl.importUrl, (stage, done, total) => {
          if (stage === 'fetching') {
            setStageText(`Fetching "${pl.title}"…`);
          } else {
            setStageText(`Matching ${done} of ${total} tracks…`);
            setProgress({ done, total });
          }
        });
        finishImport(result.title || pl.title, result.tracks, result.unmatched, {
          description: result.description,
          coverImage: result.coverImage || pl.thumbnail || null,
        });
        return;
      }

      throw new Error('This playlist source cannot be imported directly.');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to import playlist.');
    } finally {
      setBusyId(null);
      setStageText(null);
    }
  };

  const handleImportLastFmLoved = async () => {
    if (!lastFm || busy) return;
    setBusyId('lastfm:loved');
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText(`Loading Last.fm loved tracks…`);
    try {
      const { title, tracks: rawTracks } = await fetchLastFmLovedTracks(lastFm.username);
      const { tracks, unmatched: missed } = await matchRawTracksToWavly(rawTracks, (done, total) => {
        setStageText(`Matching ${done} of ${total} tracks…`);
        setProgress({ done, total });
      });
      finishImport(title, tracks, missed);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not fetch Last.fm loved tracks.');
    } finally {
      setBusyId(null);
      setStageText(null);
    }
  };

  return (
    <div
      className="fixed inset-0 z-[calc(var(--z-web-chrome)+30)] grid place-items-center bg-black/70 p-4 backdrop-blur-sm"
      onClick={() => !busy && onClose()}
      role="dialog"
      aria-modal="true"
      aria-labelledby="wavly-import-heading"
    >
      <div
        className="relative flex max-h-[82vh] w-full max-w-[500px] flex-col overflow-hidden rounded-[18px] border border-white/[0.09] bg-[#111116] shadow-[0_32px_90px_rgba(0,0,0,0.82)]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-5 pt-4 pb-3">
          <h2 id="wavly-import-heading" className="type-title-3-emphasized tracking-[-0.015em] text-primary">
            Import Playlist
          </h2>
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            aria-label="Close"
            className="grid size-7 cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary disabled:opacity-40"
          >
            <X size={15} />
          </button>
        </div>

        {/* Hairline Segmented Control */}
        <div className="px-5 pb-3">
          <div className="grid grid-cols-3 gap-1 rounded-[10px] border border-white/[0.06] bg-white/[0.03] p-1">
            {(
              [
                { id: 'link', label: 'Link' },
                { id: 'accounts', label: 'Accounts' },
                { id: 'file', label: 'File' },
              ] as const
            ).map(({ id, label }) => {
              const active = tab === id;
              return (
                <button
                  key={id}
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setTab(id);
                    setError(null);
                  }}
                  className={`h-8 cursor-pointer rounded-[7px] type-callout-emphasized transition-colors ${
                    active ? 'bg-white/[0.11] text-primary' : 'text-secondary hover:text-primary'
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="h-px bg-white/[0.07]" />

        {/* Body */}
        <div className="flex-1 overflow-y-auto px-5 py-4">
          {unmatched ? (
            <div className="space-y-4">
              <div className="flex items-start gap-2.5 rounded-[12px] border border-white/[0.08] bg-white/[0.03] px-3.5 py-3">
                <Check size={16} className="mt-0.5 flex-none text-green" />
                <div className="min-w-0">
                  <p className="type-body-reduced font-semibold text-primary">
                    Imported {importedCount} {importedCount === 1 ? 'track' : 'tracks'}
                  </p>
                  <p className="mt-0.5 type-caption-1 text-secondary">
                    {unmatched.length} {unmatched.length === 1 ? 'track' : 'tracks'} could not be matched automatically.
                  </p>
                </div>
              </div>
              <div className="max-h-[180px] divide-y divide-white/[0.05] overflow-y-auto rounded-[12px] border border-white/[0.07] bg-white/[0.02]">
                {unmatched.map((t, i) => (
                  <p key={`${t.title}-${i}`} className="truncate px-3.5 py-2 type-caption-1 text-secondary">
                    <span className="text-primary">{t.title}</span>
                    {t.artist ? ` — ${t.artist}` : ''}
                  </p>
                ))}
              </div>
              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  onClick={onClose}
                  className="h-9 cursor-pointer rounded-pill border border-white/[0.09] px-4 type-callout-emphasized text-secondary hover:text-primary"
                >
                  Done
                </button>
                <button
                  type="button"
                  onClick={() => {
                    onClose();
                    if (importedId) navigate(`/library/playlist/${encodeURIComponent(importedId)}`);
                  }}
                  className="h-9 cursor-pointer rounded-pill bg-white px-4 type-callout-emphasized text-[#0B0B10] transition-opacity hover:opacity-90"
                >
                  Open Playlist
                </button>
              </div>
            </div>
          ) : tab === 'link' ? (
            <form onSubmit={handleImportLink} className="space-y-3.5">
              <div className="flex h-11 items-center gap-2.5 rounded-[11px] border border-white/[0.1] bg-white/[0.04] px-3 transition-colors focus-within:border-white/30">
                <span
                  className="grid size-5 flex-none place-items-center"
                  style={{ color: detected ? PROVIDER_ACCENT[detected.platform] ?? '#fff' : undefined }}
                >
                  {detected ? (
                    <PlatformMark provider={detected.platform} size={17} />
                  ) : (
                    <Link2 size={16} className="text-tertiary" />
                  )}
                </span>
                <input
                  ref={urlInputRef}
                  type="url"
                  value={url}
                  disabled={busy}
                  onChange={(e) => {
                    setUrl(e.target.value);
                    setError(null);
                  }}
                  placeholder="Paste playlist or album URL…"
                  className="min-w-0 flex-1 bg-transparent type-body-reduced text-primary placeholder:text-tertiary outline-none"
                />
                {url && !busy && (
                  <button
                    type="button"
                    onClick={() => setUrl('')}
                    aria-label="Clear URL"
                    className="grid size-5 flex-none cursor-pointer place-items-center rounded-full text-tertiary hover:text-primary"
                  >
                    <X size={13} />
                  </button>
                )}
              </div>

              <p className="type-caption-1 text-tertiary">
                {detected
                  ? `Detected ${detected.label} ${detected.kind}`
                  : 'Supports Spotify, Apple Music, YouTube Music, Deezer, and SoundCloud.'}
              </p>

              <div className="flex justify-end pt-1">
                <button
                  type="submit"
                  disabled={busy || !url.trim()}
                  className="inline-flex h-9 cursor-pointer items-center gap-2 rounded-pill bg-white px-4 type-callout-emphasized text-[#0B0B10] transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-35"
                >
                  {busy && <Loader2 size={14} className="animate-spin" />}
                  <span>{busy ? 'Importing…' : 'Import'}</span>
                </button>
              </div>
            </form>
          ) : tab === 'accounts' ? (
            <div className="space-y-3">
              {!hasAnyConnectedAccount ? (
                <div className="rounded-[12px] border border-white/[0.07] bg-white/[0.02] px-4 py-6 text-center">
                  <p className="type-body-reduced font-medium text-primary">No accounts connected</p>
                  <p className="mt-1 type-caption-1 text-secondary">
                    Sign in to Spotify, YouTube Music, Deezer, ListenBrainz, or Last.fm in Settings to sync playlists directly.
                  </p>
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      navigate('/settings');
                    }}
                    className="mt-4 inline-flex h-8 cursor-pointer items-center rounded-pill bg-white px-4 type-caption-1 font-semibold text-[#0B0B10] hover:opacity-90"
                  >
                    Open Settings
                  </button>
                </div>
              ) : (
                <>
                  <div className="flex items-center justify-between">
                    <span className="type-caption-1 text-secondary">
                      {loadingRemote
                        ? 'Loading playlists…'
                        : `${remotePlaylists.length + (lastFm ? 1 : 0)} available to import`}
                    </span>
                    <button
                      type="button"
                      disabled={loadingRemote || busy}
                      onClick={() => void fetchConnectedPlaylists()}
                      className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-pill border border-white/[0.08] px-2.5 type-caption-1 text-secondary transition-colors hover:bg-white/[0.06] hover:text-primary disabled:opacity-40"
                    >
                      <RefreshCw size={12} className={loadingRemote ? 'animate-spin' : undefined} />
                      <span>Refresh</span>
                    </button>
                  </div>

                  {remoteError && (
                    <div className="flex items-start gap-2 rounded-[10px] border border-red/25 bg-red/10 px-3 py-2.5 type-caption-1 text-red">
                      <AlertCircle size={14} className="mt-0.5 flex-none" />
                      <span className="flex-1">{remoteError}</span>
                    </div>
                  )}

                  {loadingRemote && remotePlaylists.length === 0 ? (
                    <div className="flex items-center justify-center gap-2 py-8 text-secondary">
                      <Loader2 size={16} className="animate-spin" />
                      <span className="type-callout">Fetching playlists from your connected accounts…</span>
                    </div>
                  ) : (
                    <div className="max-h-[300px] divide-y divide-white/[0.06] overflow-y-auto rounded-[12px] border border-white/[0.07] bg-white/[0.02]">
                      {lastFm && (
                        <div className="flex items-center gap-3 px-3 py-2.5">
                          <div className="grid size-10 flex-none place-items-center rounded-[8px] bg-white/[0.06] text-[#E53935]">
                            <Heart size={16} fill="currentColor" />
                          </div>
                          <div className="min-w-0 flex-1">
                            <p className="truncate type-callout-emphasized text-primary">Loved Tracks</p>
                            <p className="truncate type-caption-1 text-secondary">Last.fm · @{lastFm.username}</p>
                          </div>
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => void handleImportLastFmLoved()}
                            className="h-7 flex-none cursor-pointer rounded-pill border border-white/[0.12] bg-white/[0.06] px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-white/[0.14] disabled:opacity-40"
                          >
                            {busyId === 'lastfm:loved' ? 'Syncing…' : 'Import'}
                          </button>
                        </div>
                      )}

                      {remotePlaylists.map((pl) => {
                        const rowKey = `${pl.provider}:${pl.id}`;
                        const isThisBusy = busyId === rowKey;
                        return (
                          <div key={rowKey} className="flex items-center gap-3 px-3 py-2.5">
                            {pl.thumbnail ? (
                              <img
                                src={pl.thumbnail}
                                alt=""
                                className="size-10 flex-none rounded-[8px] object-cover"
                                referrerPolicy="no-referrer"
                              />
                            ) : (
                              <div
                                className="grid size-10 flex-none place-items-center rounded-[8px] bg-white/[0.06]"
                                style={{ color: PROVIDER_ACCENT[pl.provider] ?? '#fff' }}
                              >
                                <PlatformMark provider={pl.provider} size={17} />
                              </div>
                            )}
                            <div className="min-w-0 flex-1">
                              <p className="truncate type-callout-emphasized text-primary">{pl.title}</p>
                              <p className="flex items-center gap-1.5 truncate type-caption-1 text-secondary">
                                <span
                                  className="inline-flex flex-none"
                                  style={{ color: PROVIDER_ACCENT[pl.provider] ?? undefined }}
                                >
                                  <PlatformMark provider={pl.provider} size={11} />
                                </span>
                                <span className="truncate">
                                  {PROVIDER_LABEL[pl.provider] ?? pl.provider}
                                  {pl.trackCount != null ? ` · ${pl.trackCount} tracks` : pl.subtitle ? ` · ${pl.subtitle}` : ''}
                                </span>
                              </p>
                            </div>
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => void handleImportRemote(pl)}
                              className="h-7 flex-none cursor-pointer rounded-pill border border-white/[0.12] bg-white/[0.06] px-3 type-caption-1 font-medium text-primary transition-colors hover:bg-white/[0.14] disabled:opacity-40"
                            >
                              {isThisBusy ? 'Syncing…' : 'Import'}
                            </button>
                          </div>
                        );
                      })}

                      {!loadingRemote && remotePlaylists.length === 0 && !lastFm && (
                        <p className="px-4 py-6 text-center type-caption-1 text-secondary">
                          No playlists found yet. Try clicking Refresh or reconnect your account in Settings.
                        </p>
                      )}
                    </div>
                  )}
                </>
              )}
            </div>
          ) : (
            <div className="space-y-3">
              <input
                ref={fileRef}
                type="file"
                accept=".csv,.m3u,.m3u8,.txt"
                disabled={busy}
                className="hidden"
                onChange={(e) => void handleFileChange(e.target.files?.[0])}
              />
              <button
                type="button"
                disabled={busy}
                onClick={() => fileRef.current?.click()}
                onDragOver={(e) => {
                  e.preventDefault();
                  setDragging(true);
                }}
                onDragLeave={() => setDragging(false)}
                onDrop={(e) => {
                  e.preventDefault();
                  setDragging(false);
                  void handleFileChange(e.dataTransfer.files?.[0]);
                }}
                className={`flex w-full cursor-pointer items-center justify-between gap-3 rounded-[12px] border px-4 py-3.5 text-left transition-colors disabled:opacity-45 ${
                  dragging
                    ? 'border-white/35 bg-white/[0.08]'
                    : 'border-white/[0.1] bg-white/[0.03] hover:border-white/[0.18] hover:bg-white/[0.05]'
                }`}
              >
                <div className="flex min-w-0 items-center gap-3">
                  <div className="grid size-9 flex-none place-items-center rounded-[9px] bg-white/[0.07] text-primary">
                    {busy ? <Loader2 size={16} className="animate-spin" /> : <FileText size={16} />}
                  </div>
                  <div className="min-w-0">
                    <p className="truncate type-callout-emphasized text-primary">Choose or drop a playlist file</p>
                    <p className="truncate type-caption-1 text-secondary">CSV (Exportify, Soundiiz), M3U, M3U8, or TXT</p>
                  </div>
                </div>
                <span className="h-7 flex-none rounded-pill border border-white/[0.12] bg-white/[0.06] px-3 leading-7 type-caption-1 font-medium text-primary">
                  Browse
                </span>
              </button>
              <p className="type-caption-1 text-tertiary">
                Files are parsed locally on your device — ideal for private Spotify playlists or migrating from Tidal, Apple
                Music, and Amazon Music.
              </p>
            </div>
          )}

          {/* Subtle progress bar */}
          {stageText && (
            <div className="mt-4 space-y-2 rounded-[11px] border border-white/[0.07] bg-white/[0.03] px-3.5 py-2.5">
              <div className="flex items-center justify-between gap-2">
                <span className="truncate type-caption-1 text-secondary">{stageText}</span>
                {progress && progress.total > 0 && (
                  <span className="type-caption-2 tabular-nums text-tertiary">
                    {Math.round((progress.done / progress.total) * 100)}%
                  </span>
                )}
              </div>
              {progress && progress.total > 0 && (
                <div className="h-1 w-full overflow-hidden rounded-full bg-white/[0.08]">
                  <div
                    className="h-full rounded-full bg-white transition-[width] duration-150"
                    style={{ width: `${Math.min(100, Math.round((progress.done / progress.total) * 100))}%` }}
                  />
                </div>
              )}
            </div>
          )}

          {error && (
            <div className="mt-3 flex items-start gap-2 rounded-[10px] border border-red/25 bg-red/10 px-3 py-2.5 type-caption-1 text-red">
              <AlertCircle size={14} className="mt-0.5 flex-none" />
              <span>{error}</span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
