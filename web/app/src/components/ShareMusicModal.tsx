import { Check, Copy, Download, Link2, Loader2, Quote, X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { sizedArtwork } from '@/lib/artwork';
import type { Track } from '@/data/music/types';
import { useLyrics } from '@/lyrics/useLyrics';
import { getPlayhead, usePlayer } from '@/state/player';
import { PUBLIC_WEB_ORIGIN } from '@/state/social';
import { useUi } from '@/state/ui';
import { drawCard, prepareCard, type CardFormat, type CardPicture, type CardStyle } from './shareCard';

async function loadCorsSafeImage(rawUrl: string | null): Promise<HTMLImageElement | null> {
  if (!rawUrl) return null;
  const hiRes = sizedArtwork(rawUrl, 800);
  const tryLoad = (src: string) =>
    new Promise<HTMLImageElement>((resolve, reject) => {
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.referrerPolicy = 'no-referrer';
      img.onload = () => resolve(img);
      img.onerror = () => reject(new Error('Image load failed'));
      img.src = src;
    });
  try {
    return await tryLoad(hiRes);
  } catch {
    try {
      return await tryLoad(`/__wavly_proxy?url=${encodeURIComponent(hiRes)}`);
    } catch {
      return null;
    }
  }
}

function extractPlainLinesFromTtml(ttml: string | null | undefined): string[] {
  if (!ttml) return [];
  try {
    const doc = new DOMParser().parseFromString(ttml, 'application/xml');
    const nodes = Array.from(doc.getElementsByTagName('p'));
    const lines: string[] = [];
    for (const p of nodes) {
      const txt = (p.textContent ?? '').replace(/\s+/g, ' ').trim();
      if (txt && txt.length > 1) lines.push(txt);
    }
    return lines;
  } catch {
    return [];
  }
}

const STYLE_OPTIONS: { id: CardStyle; label: string }[] = [
  { id: 'aura', label: 'Aura' },
  { id: 'glass', label: 'Glass' },
  { id: 'vinyl', label: 'Vinyl' },
  { id: 'poster', label: 'Poster' },
];

const FORMAT_OPTIONS: { id: CardFormat; label: string }[] = [
  { id: 'card', label: 'Card' },
  { id: 'story', label: 'Story' },
  { id: 'square', label: 'Square' },
];

/**
 * Native-feeling, 100% Responsive Share Music Sheet:
 * - Mobile (<md): clean bottom sheet with self-fitting preview + sticky bottom actions
 * - Desktop (>=md): clean balanced 2-column preview + compact control rail
 * - Real Wavly wave-and-note brand mark rendered directly onto PNG canvas
 */
export function ShareMusicModal() {
  const track = useUi((s) => s.shareMusicTrack);
  const close = useUi((s) => s.closeShareMusicModal);
  const nowPlayingId = usePlayer((s) => s.nowPlaying?.videoId);
  const currentLyrics = useLyrics();

  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [style, setStyle] = useState<CardStyle>('aura');
  const [format, setFormat] = useState<CardFormat>('card');
  const [picture, setPicture] = useState<CardPicture | null>(null);
  const [position, setPosition] = useState(0);
  const [loadingArt, setLoadingArt] = useState(false);
  const [lyricsOpen, setLyricsOpen] = useState(false);
  const [selectedLines, setSelectedLines] = useState<string[]>([]);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const availableLyrics = useMemo(() => {
    if (!track || nowPlayingId !== track.videoId) return [];
    return extractPlainLinesFromTtml(currentLyrics.data?.ttml);
  }, [track, nowPlayingId, currentLyrics.data?.ttml]);

  useEffect(() => {
    if (!track) return;
    setSelectedLines([]);
    setLyricsOpen(false);
    setStatusMsg(null);
    let active = true;
    setLoadingArt(true);
    setPicture(null);
    setPosition(usePlayer.getState().nowPlaying?.videoId === track.videoId ? (getPlayhead()?.sec ?? 0) : 0);
    // A canvas does not wait for its fonts.
    const fonts = Promise.allSettled(['800 40px "Plus Jakarta Sans"', '500 40px "DM Sans"', '600 40px "DM Sans"'].map((f) => document.fonts.load(f)));
    void Promise.all([loadCorsSafeImage(track.thumbnail), fonts]).then(([loaded]) => {
      if (!active) return;
      setPicture(prepareCard(loaded));
      setLoadingArt(false);
    });
    return () => {
      active = false;
    };
  }, [track]);

  useEffect(() => {
    if (!track) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [track, close]);

  useEffect(() => {
    if (!track || !picture || !canvasRef.current) return;
    drawCard(canvasRef.current, { track, lines: selectedLines, position }, picture, style, format);
  }, [track, picture, position, style, format, selectedLines]);

  const flashStatus = useCallback((msg: string) => {
    setStatusMsg(msg);
    window.setTimeout(() => setStatusMsg((cur) => (cur === msg ? null : cur)), 2200);
  }, []);

  if (!track) return null;

  const trackUrl = `${PUBLIC_WEB_ORIGIN}/track/${encodeURIComponent(track.videoId)}`;
  const toggleLyricLine = (line: string) => {
    setSelectedLines((prev) => {
      if (prev.includes(line)) return prev.filter((l) => l !== line);
      if (prev.length >= 4) return [...prev.slice(1), line];
      return [...prev, line];
    });
  };

  const handleDownloadPng = () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const safeTitle =
      track.title
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-|-$/g, '')
        .slice(0, 40) || 'track';
    const link = document.createElement('a');
    link.download = `wavly-${safeTitle}-${style}-${format}.png`;
    link.href = canvas.toDataURL('image/png');
    link.click();
    flashStatus('PNG disimpan');
  };

  const handleCopyImage = async () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
      if (!blob) throw new Error('PNG error');
      if (navigator.clipboard && 'ClipboardItem' in window) {
        await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
        flashStatus('Gambar disalin');
        return;
      }
      handleDownloadPng();
    } catch {
      handleDownloadPng();
    }
  };

  const handleCopyLink = async () => {
    await navigator.clipboard?.writeText(trackUrl).catch(() => {});
    flashStatus('Link lagu disalin');
  };

  return (
    <div
      className="fixed inset-0 z-(--z-modal) flex items-end justify-center bg-black/72 p-0 backdrop-blur-md md:items-center md:p-5"
      onClick={close}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Share Song"
        className="flex max-h-[92dvh] w-full flex-col overflow-hidden rounded-t-[24px] border border-white/[0.1] bg-[#131318] shadow-[0_28px_84px_rgba(0,0,0,0.75)] md:max-h-[86vh] md:max-w-[760px] md:rounded-[20px]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Mobile grab handle */}
        <div className="flex justify-center pt-2.5 pb-1 md:hidden" aria-hidden="true">
          <span className="h-1 w-9 rounded-full bg-white/20" />
        </div>

        {/* Clean compact top bar */}
        <div className="flex items-center justify-between gap-3 border-b border-white/[0.07] px-4 py-3 md:px-5">
          <div className="min-w-0">
            <h2 className="truncate type-title-3-emphasized text-primary">Share Song</h2>
            <p className="truncate type-caption-2 text-tertiary">
              {track.title} · {track.artists.map((a) => a.name).join(', ') || 'Wavly'}
            </p>
          </div>
          <button
            type="button"
            onClick={close}
            className="grid size-8 flex-none cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-white/[0.08] hover:text-primary"
            aria-label="Close"
          >
            <X size={16} />
          </button>
        </div>

        {/* Responsive body: stacked cleanly on mobile, balanced 2-column on desktop */}
        <div className="flex min-h-0 flex-1 flex-col overflow-y-auto md:grid md:grid-cols-[minmax(0,1fr)_272px] md:overflow-hidden">
          {/* Self-fitting responsive preview stage (NEVER overflows horizontally!) */}
          <div className="relative flex h-[min(38dvh,320px)] w-full flex-none items-center justify-center bg-black/40 p-4 md:h-auto md:min-h-[420px] md:p-6">
            {loadingArt && (
              <div className="absolute inset-0 z-10 grid place-items-center bg-black/30">
                <Loader2 size={20} className="animate-spin text-white/80" />
              </div>
            )}
            <canvas
              ref={canvasRef}
              className="block max-h-full max-w-full rounded-[12px] object-contain shadow-[0_16px_48px_rgba(0,0,0,0.58)]"
              style={{ width: 'auto', height: 'auto', maxHeight: '100%', maxWidth: '100%' }}
            />
          </div>

          {/* Minimal controls rail */}
          <div className="flex min-h-0 flex-1 flex-col justify-between gap-4 border-t border-white/[0.07] p-4 md:overflow-y-auto md:border-t-0 md:border-l md:p-5">
            <div className="flex flex-col gap-4">
              {/* Format segmented control */}
              <div className="grid grid-cols-3 gap-1 rounded-[11px] bg-white/[0.06] p-1">
                {FORMAT_OPTIONS.map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setFormat(opt.id)}
                    className={`h-8 cursor-pointer rounded-[8px] type-caption-1 font-medium transition-colors ${
                      format === opt.id ? 'bg-white/[0.16] text-primary' : 'text-secondary hover:text-primary'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>

              <div className="grid grid-cols-4 gap-1 rounded-[11px] bg-white/[0.06] p-1" role="group" aria-label="Style">
                {STYLE_OPTIONS.map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setStyle(opt.id)}
                    aria-pressed={style === opt.id}
                    className={`h-8 cursor-pointer rounded-[8px] type-caption-1 font-medium transition-colors ${
                      style === opt.id ? 'bg-white/[0.16] text-primary' : 'text-secondary hover:text-primary'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>

              {/* Optional Lyric Quote toggle & inline picker */}
              {availableLyrics.length > 0 && (
                <div className="flex flex-col gap-2">
                  <div className="flex items-center justify-between">
                    <button
                      type="button"
                      onClick={() => setLyricsOpen((v) => !v)}
                      className={`inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-pill px-3 type-caption-1 font-medium transition-colors ${
                        selectedLines.length > 0 || lyricsOpen
                          ? 'bg-white/[0.14] text-primary'
                          : 'bg-white/[0.06] text-secondary hover:bg-white/[0.1] hover:text-primary'
                      }`}
                    >
                      <Quote size={13} />
                      <span>
                        {selectedLines.length > 0 ? `Lyrics (${selectedLines.length}/4)` : 'Add Lyrics'}
                      </span>
                    </button>
                    {selectedLines.length > 0 && (
                      <button
                        type="button"
                        onClick={() => setSelectedLines([])}
                        className="cursor-pointer type-caption-2 text-tertiary hover:text-primary"
                      >
                        Clear
                      </button>
                    )}
                  </div>

                  {lyricsOpen && (
                    <div className="max-h-[156px] overflow-y-auto rounded-[12px] border border-white/[0.08] bg-white/[0.03] p-1.5">
                      <div className="flex flex-col gap-0.5">
                        {availableLyrics.slice(0, 40).map((line, i) => {
                          const active = selectedLines.includes(line);
                          return (
                            <button
                              key={`${i}-${line}`}
                              type="button"
                              onClick={() => toggleLyricLine(line)}
                              className={`cursor-pointer rounded-[7px] px-2.5 py-1.5 text-left type-caption-1 transition-colors ${
                                active
                                  ? 'bg-white font-semibold text-black'
                                  : 'text-secondary hover:bg-white/[0.07] hover:text-primary'
                              }`}
                            >
                              {line}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  )}
                </div>
              )}
            </div>

            {/* Sticky bottom actions — always visible without scrolling */}
            <div className="flex flex-col gap-2 pt-2">
              {statusMsg && (
                <div className="flex items-center justify-center gap-1.5 type-caption-1 text-green">
                  <Check size={13} />
                  <span>{statusMsg}</span>
                </div>
              )}
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={handleDownloadPng}
                  className="inline-flex h-10 flex-1 cursor-pointer items-center justify-center gap-2 whitespace-nowrap rounded-pill bg-white px-4 type-callout-emphasized text-black transition-opacity hover:opacity-90"
                >
                  <Download size={15} />
                  <span>Save PNG</span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleCopyImage()}
                  className="grid size-10 flex-none cursor-pointer place-items-center rounded-full bg-white/[0.09] text-primary transition-colors hover:bg-white/[0.16]"
                  title="Copy Image"
                  aria-label="Copy Image"
                >
                  <Copy size={16} />
                </button>
                <button
                  type="button"
                  onClick={() => void handleCopyLink()}
                  className="grid size-10 flex-none cursor-pointer place-items-center rounded-full bg-white/[0.09] text-primary transition-colors hover:bg-white/[0.16]"
                  title="Copy Link"
                  aria-label="Copy Link"
                >
                  <Link2 size={16} />
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
