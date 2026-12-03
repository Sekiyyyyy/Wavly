import {
  CheckCircle2,
  FileUp,
  Heart,
  Link2,
  ListMusic,
  Loader2,
  Sparkles,
  Upload,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import {
  detectPlaylistSource,
  importPlaylistFromUrl,
  matchRawTracksToWavly,
  parsePlaylistFile,
  type RawImportTrack,
} from '@/data/import/playlistImporter';
import { useConnectedAccounts, type RemoteUserPlaylist } from '@/state/connectedAccounts';
import { useLocalLibrary } from '@/state/localLibrary';

type ImportTab = 'link' | 'file' | 'accounts';

const PLATFORM_CHIPS = [
  { id: 'spotify', name: 'Spotify', color: '#1DB954' },
  { id: 'apple-music', name: 'Apple Music', color: '#FA2D48' },
  { id: 'youtube-music', name: 'YouTube Music', color: '#FF0033' },
  { id: 'deezer', name: 'Deezer', color: '#A238FF' },
  { id: 'soundcloud', name: 'SoundCloud', color: '#FF5500' },
] as const;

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
  const lastFm = useConnectedAccounts((s) => s.lastFm);
  const desktop = useConnectedAccounts((s) => s.desktop);
  const deezer = useConnectedAccounts((s) => s.deezer);
  const listenBrainz = useConnectedAccounts((s) => s.listenBrainz);

  const [tab, setTab] = useState<ImportTab>(initialTab);
  const [url, setUrl] = useState('');
  const [busy, setBusy] = useState(false);
  const [stageText, setStageText] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [unmatched, setUnmatched] = useState<RawImportTrack[] | null>(null);
  const [importedId, setImportedId] = useState<string | null>(null);
  const [importedCount, setImportedCount] = useState(0);

  const [remotePlaylists, setRemotePlaylists] = useState<RemoteUserPlaylist[]>([]);
  const [loadingRemote, setLoadingRemote] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const detected = useMemo(() => detectPlaylistSource(url), [url]);

  const hasAnyConnectedAccount =
    desktop.youtubeMusic.connected ||
    desktop.spotify.connected ||
    Boolean(deezer) ||
    Boolean(listenBrainz) ||
    Boolean(lastFm);

  useEffect(() => {
    if (tab !== 'accounts') return;
    let active = true;
    setLoadingRemote(true);
    void fetchConnectedPlaylists()
      .then((list) => {
        if (active) setRemotePlaylists(list);
      })
      .finally(() => {
        if (active) setLoadingRemote(false);
      });
    return () => {
      active = false;
    };
  }, [tab, fetchConnectedPlaylists]);

  const finishImport = (title: string, tracks: Parameters<typeof createPlaylistWithTracks>[1], missed: RawImportTrack[]) => {
    if (tracks.length === 0) {
      setError('Tidak ada lagu yang berhasil dicocokkan ke katalog musik.');
      return;
    }
    const created = createPlaylistWithTracks(title, tracks);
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
    setBusy(true);
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText('Mengambil daftar lagu dari link…');
    try {
      const result = await importPlaylistFromUrl(url.trim(), (stage, done, total) => {
        if (stage === 'fetching') {
          setStageText('Mengambil daftar lagu…');
        } else {
          setStageText(`Mencocokkan lagu ${done} / ${total}…`);
          setProgress({ done, total });
        }
      });
      finishImport(result.title, result.tracks, result.unmatched);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mengimpor playlist.');
    } finally {
      setBusy(false);
      setStageText(null);
    }
  };

  const handleFileChange = async (file: File | undefined) => {
    if (!file || busy) return;
    setBusy(true);
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText(`Membaca file ${file.name}…`);
    try {
      const text = await file.text();
      const extracted = parsePlaylistFile(file.name, text);
      if (extracted.rawTracks.length === 0) {
        throw new Error('Tidak ditemukan daftar lagu valid di file ini. Gunakan CSV (Exportify/TuneMyMusic), M3U, atau TXT.');
      }
      setStageText(`Mencocokkan 0 / ${extracted.rawTracks.length} lagu…`);
      const { tracks, unmatched: missed } = await matchRawTracksToWavly(extracted.rawTracks, (done, total) => {
        setStageText(`Mencocokkan lagu ${done} / ${total}…`);
        setProgress({ done, total });
      });
      finishImport(extracted.title, tracks, missed);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal membaca file playlist.');
    } finally {
      setBusy(false);
      setStageText(null);
      if (fileRef.current) fileRef.current.value = '';
    }
  };

  const handleImportRemote = async (pl: RemoteUserPlaylist) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText(`Mengambil playlist "${pl.title}"…`);
    try {
      if (pl.provider === 'spotify' && window.wavlyDesktop?.fetchSpotifyPlaylistTracks) {
        const res = await window.wavlyDesktop.fetchSpotifyPlaylistTracks(pl.id);
        if (res.ok && res.tracks && res.tracks.length > 0) {
          const { tracks, unmatched: missed } = await matchRawTracksToWavly(res.tracks, (done, total) => {
            setStageText(`Mencocokkan lagu ${done} / ${total}…`);
            setProgress({ done, total });
          });
          finishImport(res.title || pl.title, tracks, missed);
          return;
        }
      }
      if (pl.provider === 'listenbrainz') {
        const resp = await fetch(
          `/__wavly_proxy?url=${encodeURIComponent(`https://api.listenbrainz.org/1/playlist/${encodeURIComponent(pl.id)}`)}`,
        );
        if (!resp.ok) throw new Error(`ListenBrainz returned HTTP ${resp.status}`);
        const data = (await resp.json()) as {
          playlist?: { title?: string; track?: Array<{ title?: string; creator?: string; album?: string }> };
        };
        const rawTracks: RawImportTrack[] = (data.playlist?.track ?? [])
          .filter((t) => t.title)
          .map((t) => ({ title: t.title!.trim(), artist: t.creator?.trim() ?? '', album: t.album?.trim() ?? null }));
        const { tracks, unmatched: missed } = await matchRawTracksToWavly(rawTracks, (done, total) => {
          setStageText(`Mencocokkan lagu ${done} / ${total}…`);
          setProgress({ done, total });
        });
        finishImport(data.playlist?.title || pl.title, tracks, missed);
        return;
      }
      if (pl.importUrl) {
        const result = await importPlaylistFromUrl(pl.importUrl, (stage, done, total) => {
          if (stage === 'fetching') setStageText(`Mengambil "${pl.title}"…`);
          else {
            setStageText(`Mencocokkan lagu ${done} / ${total}…`);
            setProgress({ done, total });
          }
        });
        finishImport(result.title || pl.title, result.tracks, result.unmatched);
        return;
      }
      throw new Error('Playlist ini tidak dapat diimpor langsung.');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mengimpor playlist.');
    } finally {
      setBusy(false);
      setStageText(null);
    }
  };

  const handleImportLastFmLoved = async () => {
    if (!lastFm || busy) return;
    setBusy(true);
    setError(null);
    setUnmatched(null);
    setProgress(null);
    setStageText(`Mengambil Last.fm Loved Tracks (${lastFm.username})…`);
    try {
      const { title, tracks: rawTracks } = await fetchLastFmLovedTracks(lastFm.username);
      const { tracks, unmatched: missed } = await matchRawTracksToWavly(rawTracks, (done, total) => {
        setStageText(`Mencocokkan lagu ${done} / ${total}…`);
        setProgress({ done, total });
      });
      finishImport(title, tracks, missed);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mengambil Last.fm Loved Tracks.');
    } finally {
      setBusy(false);
      setStageText(null);
    }
  };

  return (
    <div
      className="fixed inset-0 z-[calc(var(--z-web-chrome)+30)] grid place-items-center bg-black/65 p-4 backdrop-blur-md"
      onClick={() => !busy && onClose()}
    >
      <div
        className="wavly-sonic-card relative flex max-h-[86vh] w-full max-w-[540px] flex-col overflow-hidden rounded-[22px] border border-divider shadow-[0_24px_70px_rgba(0,0,0,0.65)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-divider px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="grid size-8 place-items-center rounded-[10px] wavly-gradient-bg text-white">
              <Sparkles size={16} />
            </div>
            <div>
              <h2 className="type-title-3-emphasized text-primary">Import Playlist</h2>
              <p className="type-caption-1 text-secondary">Spotify, Apple Music, YouTube Music, Deezer, SoundCloud &amp; CSV/M3U</p>
            </div>
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            aria-label="Close"
            className="grid size-8 cursor-pointer place-items-center rounded-full text-secondary hover:bg-quinary hover:text-primary disabled:opacity-40"
          >
            <X size={16} />
          </button>
        </div>

        {/* Mode Switcher */}
        <div className="flex gap-1.5 border-b border-divider px-5 py-2.5">
          {[
            { id: 'link' as const, label: 'Paste Link', Icon: Link2 },
            { id: 'file' as const, label: 'CSV / M3U File', Icon: FileUp },
            { id: 'accounts' as const, label: 'Connected Accounts', Icon: ListMusic },
          ].map(({ id, label, Icon }) => (
            <button
              key={id}
              type="button"
              disabled={busy}
              onClick={() => {
                setTab(id);
                setError(null);
              }}
              className={`inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-pill px-3 type-caption-1 font-semibold transition-colors ${
                tab === id
                  ? 'wavly-gradient-bg text-white'
                  : 'border border-divider bg-quinary text-secondary hover:text-primary'
              }`}
            >
              <Icon size={13} />
              <span>{label}</span>
            </button>
          ))}
        </div>

        <div className="flex-1 overflow-y-auto px-5 py-4">
          {unmatched ? (
            <div className="space-y-3">
              <div className="flex items-center gap-2 rounded-[12px] border border-green/35 bg-green/10 px-3.5 py-2.5 text-primary">
                <CheckCircle2 size={17} className="flex-none text-green" />
                <span className="type-callout">
                  Berhasil mengimpor <strong>{importedCount} lagu</strong>! ({unmatched.length} lagu tidak ditemukan di katalog)
                </span>
              </div>
              <div className="max-h-[180px] space-y-1.5 overflow-y-auto rounded-[12px] border border-divider bg-quinary p-3">
                {unmatched.map((t, i) => (
                  <p key={`${t.title}-${i}`} className="truncate type-caption-1 text-secondary">
                    {t.title} {t.artist ? `· ${t.artist}` : ''}
                  </p>
                ))}
              </div>
              <div className="flex justify-end gap-2 pt-1">
                <button
                  type="button"
                  onClick={() => {
                    onClose();
                    if (importedId) navigate(`/library/playlist/${encodeURIComponent(importedId)}`);
                  }}
                  className="inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-pill wavly-gradient-bg px-4 type-callout-emphasized text-white"
                >
                  Buka Playlist
                </button>
              </div>
            </div>
          ) : tab === 'link' ? (
            <form onSubmit={handleImportLink} className="space-y-4">
              <div className="flex flex-wrap gap-1.5">
                {PLATFORM_CHIPS.map((p) => {
                  const active = detected?.platform === p.id;
                  return (
                    <span
                      key={p.id}
                      className={`inline-flex items-center gap-1.5 rounded-pill border px-2.5 py-0.5 type-caption-2 font-medium transition-colors ${
                        active ? 'border-key bg-nav-selected text-primary' : 'border-divider bg-quinary text-secondary'
                      }`}
                    >
                      <span className="size-2 rounded-full" style={{ backgroundColor: p.color }} />
                      {p.name}
                    </span>
                  );
                })}
              </div>

              <div>
                <input
                  type="url"
                  value={url}
                  disabled={busy}
                  onChange={(e) => {
                    setUrl(e.target.value);
                    setError(null);
                  }}
                  placeholder="Tempel link playlist Spotify / Apple Music / Deezer / YT Music / SoundCloud…"
                  className="h-10 w-full rounded-[12px] border border-divider bg-quinary px-3.5 type-body-reduced text-primary placeholder:text-tertiary focus:border-key"
                />
                {detected && (
                  <p className="mt-1.5 type-caption-1 text-green">
                    Terdeteksi: {detected.label} ({detected.kind})
                  </p>
                )}
              </div>

              <button
                type="submit"
                disabled={busy || !url.trim()}
                className="inline-flex h-10 w-full cursor-pointer items-center justify-center gap-2 rounded-[12px] wavly-gradient-bg px-4 type-body-emphasized text-white shadow-[var(--wavly-glow-shadow)] disabled:cursor-not-allowed disabled:opacity-50"
              >
                {busy ? <Loader2 size={16} className="animate-spin" /> : <Upload size={16} />}
                <span>{busy ? 'Mengimpor…' : 'Impor ke Playlist Wavly'}</span>
              </button>
            </form>
          ) : tab === 'file' ? (
            <div className="space-y-3">
              <p className="type-callout text-secondary">
                Cocok untuk playlist private Spotify (via Exportify CSV), Tidal, Qobuz, Joox, Amazon Music (via TuneMyMusic /
                Soundiiz CSV), file <code className="text-primary">.m3u</code>, atau daftar <code className="text-primary">Artist - Title</code> (<code className="text-primary">.txt</code>).
              </p>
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
                className="flex w-full cursor-pointer flex-col items-center justify-center gap-2 rounded-[16px] border border-dashed border-divider bg-quinary px-4 py-8 text-center transition-colors hover:border-key/50 hover:bg-quaternary disabled:opacity-50"
              >
                {busy ? <Loader2 size={24} className="animate-spin text-key" /> : <FileUp size={24} className="text-key" />}
                <span className="type-body-emphasized text-primary">Pilih file .CSV, .M3U, atau .TXT</span>
                <span className="type-caption-1 text-secondary">Diproses lokal langsung di perangkatmu</span>
              </button>
            </div>
          ) : (
            <div className="space-y-3">
              {!hasAnyConnectedAccount ? (
                <div className="rounded-[14px] border border-divider bg-quinary p-4 text-center">
                  <p className="type-callout text-secondary">
                    Belum ada akun musik yang terhubung. Hubungkan YouTube Music, Spotify, Deezer, ListenBrainz, atau Last.fm di
                    Settings.
                  </p>
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      navigate('/settings');
                    }}
                    className="mt-3 inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-pill wavly-gradient-bg px-4 type-caption-1 font-semibold text-white"
                  >
                    Buka Connected Accounts
                  </button>
                </div>
              ) : (
                <>
                  {lastFm && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void handleImportLastFmLoved()}
                      className="flex w-full cursor-pointer items-center gap-3 rounded-[12px] border border-divider bg-quinary px-3.5 py-2.5 text-left transition-colors hover:border-key/40 hover:bg-quaternary disabled:opacity-50"
                    >
                      <div className="grid size-9 flex-none place-items-center rounded-[10px] bg-[#D51007] text-white">
                        <Heart size={16} />
                      </div>
                      <div className="min-w-0 flex-1">
                        <p className="truncate type-callout-emphasized text-primary">Last.fm Loved Tracks</p>
                        <p className="truncate type-caption-1 text-secondary">Akun @{lastFm.username}</p>
                      </div>
                      <span className="rounded-pill bg-nav-selected px-2.5 py-1 type-caption-2 font-semibold text-key">
                        Import
                      </span>
                    </button>
                  )}

                  {loadingRemote ? (
                    <div className="flex items-center justify-center gap-2 py-6 text-secondary">
                      <Loader2 size={16} className="animate-spin" />
                      <span className="type-callout">Memuat playlist dari akun terhubung…</span>
                    </div>
                  ) : remotePlaylists.length === 0 ? (
                    <p className="py-4 text-center type-callout text-secondary">
                      Tidak ada playlist publik/akun yang ditemukan. Coba tempel link langsung di tab Paste Link.
                    </p>
                  ) : (
                    <div className="max-h-[260px] space-y-2 overflow-y-auto pr-1">
                      {remotePlaylists.map((pl) => (
                        <button
                          key={`${pl.provider}-${pl.id}`}
                          type="button"
                          disabled={busy}
                          onClick={() => void handleImportRemote(pl)}
                          className="flex w-full cursor-pointer items-center gap-3 rounded-[12px] border border-divider bg-quinary px-3 py-2 text-left transition-colors hover:border-key/40 hover:bg-quaternary disabled:opacity-50"
                        >
                          <div className="grid size-10 flex-none place-items-center overflow-hidden rounded-[8px] bg-quaternary">
                            {pl.thumbnail ? (
                              <img src={pl.thumbnail} alt="" className="size-full object-cover" referrerPolicy="no-referrer" />
                            ) : (
                              <ListMusic size={17} className="text-tertiary" />
                            )}
                          </div>
                          <div className="min-w-0 flex-1">
                            <p className="truncate type-callout-emphasized text-primary">{pl.title}</p>
                            <p className="truncate type-caption-1 text-secondary">
                              {pl.subtitle ?? pl.provider}
                              {pl.trackCount != null ? ` · ${pl.trackCount} tracks` : ''}
                            </p>
                          </div>
                          <span className="rounded-pill bg-nav-selected px-2.5 py-1 type-caption-2 font-semibold text-key">
                            Import
                          </span>
                        </button>
                      ))}
                    </div>
                  )}
                </>
              )}
            </div>
          )}

          {stageText && (
            <div className="mt-4 space-y-1.5 rounded-[12px] border border-key/25 bg-nav-selected px-3.5 py-2.5">
              <div className="flex items-center gap-2 type-caption-1 text-primary">
                <Loader2 size={13} className="animate-spin text-key" />
                <span>{stageText}</span>
              </div>
              {progress && progress.total > 0 && (
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                  <div
                    className="h-full wavly-gradient-bg transition-all duration-150"
                    style={{ width: `${Math.min(100, Math.round((progress.done / progress.total) * 100))}%` }}
                  />
                </div>
              )}
            </div>
          )}

          {error && (
            <p className="mt-3 rounded-[10px] border border-red/30 bg-red/10 px-3 py-2 type-caption-1 text-red">{error}</p>
          )}
        </div>
      </div>
    </div>
  );
}
