import { Check, Copy, Download, Image as ImageIcon, Link2, Loader2, Music2, Sparkles, X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { sizedArtwork } from '@/lib/artwork';
import type { Track } from '@/data/music/types';
import { useLyrics } from '@/lyrics/useLyrics';
import { usePlayer } from '@/state/player';
import { PUBLIC_WEB_ORIGIN } from '@/state/social';
import { useUi } from '@/state/ui';

type CardTheme = 'obsidian-glass' | 'liquid-aura' | 'vinyl-minimal';
type CardFormat = 'story' | 'square';

interface Palette {
  primary: [number, number, number];
  secondary: [number, number, number];
  deep: [number, number, number];
}

const DEFAULT_PALETTE: Palette = {
  primary: [250, 45, 72],
  secondary: [99, 102, 241],
  deep: [12, 12, 20],
};

function rgb(c: [number, number, number], a = 1): string {
  return `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${a})`;
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

function boostSaturation(r: number, g: number, b: number, boost = 1.35): [number, number, number] {
  const avg = (r + g + b) / 3;
  return [
    clampByte(avg + (r - avg) * boost),
    clampByte(avg + (g - avg) * boost),
    clampByte(avg + (b - avg) * boost),
  ];
}

function extractPalette(img: HTMLImageElement): Palette {
  try {
    const sample = document.createElement('canvas');
    sample.width = 24;
    sample.height = 24;
    const ctx = sample.getContext('2d');
    if (!ctx) return DEFAULT_PALETTE;
    ctx.drawImage(img, 0, 0, 24, 24);
    const { data } = ctx.getImageData(0, 0, 24, 24);

    let bestSat = -1;
    let primary: [number, number, number] = [250, 45, 72];
    let secondSat = -1;
    let secondary: [number, number, number] = [110, 90, 230];
    let sumR = 0;
    let sumG = 0;
    let sumB = 0;
    let count = 0;

    for (let i = 0; i < data.length; i += 4) {
      const r = data[i]!;
      const g = data[i + 1]!;
      const b = data[i + 2]!;
      const max = Math.max(r, g, b);
      const min = Math.min(r, g, b);
      const lum = (max + min) / 2;
      sumR += r;
      sumG += g;
      sumB += b;
      count++;
      if (lum < 32 || lum > 230) continue;
      const sat = max === min ? 0 : (max - min) / (255 - Math.abs(2 * lum - 255));
      if (sat > bestSat) {
        bestSat = sat;
        primary = [r, g, b];
      } else if (
        sat > secondSat &&
        Math.abs(r - primary[0]) + Math.abs(g - primary[1]) + Math.abs(b - primary[2]) > 90
      ) {
        secondSat = sat;
        secondary = [r, g, b];
      }
    }

    const avgR = count ? sumR / count : 20;
    const avgG = count ? sumG / count : 20;
    const avgB = count ? sumB / count : 30;
    return {
      primary: boostSaturation(primary[0], primary[1], primary[2], 1.3),
      secondary: boostSaturation(secondary[0], secondary[1], secondary[2], 1.25),
      deep: [clampByte(avgR * 0.16), clampByte(avgG * 0.16), clampByte(avgB * 0.2)],
    };
  } catch {
    return DEFAULT_PALETTE;
  }
}

async function loadCorsSafeImage(rawUrl: string | null): Promise<HTMLImageElement | null> {
  if (!rawUrl) return null;
  const hiRes = sizedArtwork(rawUrl, 640);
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

function roundRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const rr = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}

function wrapText(ctx: CanvasRenderingContext2D, text: string, maxWidth: number, maxLines: number): string[] {
  const words = text.trim().split(/\s+/);
  const lines: string[] = [];
  let cur = '';
  for (const word of words) {
    const test = cur ? `${cur} ${word}` : word;
    if (ctx.measureText(test).width <= maxWidth) {
      cur = test;
    } else {
      if (cur) lines.push(cur);
      cur = word;
      if (lines.length === maxLines - 1) break;
    }
  }
  if (cur && lines.length < maxLines) lines.push(cur);
  // Ellipsize last line if overflowed
  const last = lines[lines.length - 1];
  if (last && ctx.measureText(last).width > maxWidth) {
    let trimmed = last;
    while (trimmed.length > 3 && ctx.measureText(`${trimmed}…`).width > maxWidth) {
      trimmed = trimmed.slice(0, -1);
    }
    lines[lines.length - 1] = `${trimmed}…`;
  }
  return lines;
}

function drawWavlyBrandFooter(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  accent: [number, number, number],
  lightText = true,
) {
  // Sonic waveform emblem
  const bars = [10, 20, 14, 26, 16, 11];
  const barW = 5;
  const barGap = 5;
  const baseY = y + 14;
  ctx.save();
  bars.forEach((h, i) => {
    ctx.fillStyle = i % 2 === 0 ? rgb(accent, 0.95) : lightText ? 'rgba(255,255,255,0.82)' : 'rgba(20,20,28,0.82)';
    roundRectPath(ctx, x + i * (barW + barGap), baseY - h / 2, barW, h, 3);
    ctx.fill();
  });

  ctx.font = '800 28px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif';
  ctx.fillStyle = lightText ? 'rgba(255,255,255,0.94)' : 'rgba(18,18,24,0.92)';
  ctx.textBaseline = 'middle';
  ctx.fillText('Wavly', x + bars.length * (barW + barGap) + 12, baseY + 1);

  ctx.font = '500 21px "DM Sans", system-ui, sans-serif';
  ctx.fillStyle = lightText ? 'rgba(255,255,255,0.52)' : 'rgba(18,18,24,0.52)';
  ctx.textAlign = 'right';
  ctx.fillText('wavly-web.vercel.app', x + width, baseY + 1);
  ctx.textAlign = 'left';
  ctx.restore();
}

function renderAestheticCard(
  canvas: HTMLCanvasElement,
  track: Track,
  img: HTMLImageElement | null,
  palette: Palette,
  theme: CardTheme,
  format: CardFormat,
  selectedLyrics: string[],
) {
  const W = 1080;
  const H = format === 'story' ? 1920 : 1080;
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const artistStr = track.artists.map((a) => a.name).join(', ') || 'Unknown Artist';
  const hasLyrics = selectedLyrics.length > 0;

  // 1. Background
  ctx.fillStyle = theme === 'vinyl-minimal' ? '#0c0c10' : '#08080c';
  ctx.fillRect(0, 0, W, H);

  if (theme === 'obsidian-glass') {
    const bgGrad = ctx.createLinearGradient(0, 0, W, H);
    bgGrad.addColorStop(0, rgb(palette.deep, 1));
    bgGrad.addColorStop(0.5, '#0b0b12');
    bgGrad.addColorStop(1, '#07070b');
    ctx.fillStyle = bgGrad;
    ctx.fillRect(0, 0, W, H);

    // Dual atmospheric sonic aura glows
    const g1 = ctx.createRadialGradient(W * 0.22, H * 0.2, 40, W * 0.22, H * 0.2, W * 0.85);
    g1.addColorStop(0, rgb(palette.primary, 0.56));
    g1.addColorStop(0.55, rgb(palette.primary, 0.16));
    g1.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = g1;
    ctx.fillRect(0, 0, W, H);

    const g2 = ctx.createRadialGradient(W * 0.85, H * 0.78, 30, W * 0.85, H * 0.78, W * 0.8);
    g2.addColorStop(0, rgb(palette.secondary, 0.48));
    g2.addColorStop(0.6, rgb(palette.secondary, 0.12));
    g2.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = g2;
    ctx.fillRect(0, 0, W, H);
  } else if (theme === 'liquid-aura') {
    const bgGrad = ctx.createLinearGradient(0, 0, W, H);
    bgGrad.addColorStop(0, rgb(palette.primary, 0.85));
    bgGrad.addColorStop(0.52, rgb(palette.secondary, 0.72));
    bgGrad.addColorStop(1, rgb(palette.deep, 1));
    ctx.fillStyle = bgGrad;
    ctx.fillRect(0, 0, W, H);

    // Subtle dark vignette for crisp text legibility
    const vig = ctx.createRadialGradient(W / 2, H * 0.42, W * 0.15, W / 2, H * 0.5, H * 0.8);
    vig.addColorStop(0, 'rgba(8,8,14,0.12)');
    vig.addColorStop(1, 'rgba(5,5,10,0.68)');
    ctx.fillStyle = vig;
    ctx.fillRect(0, 0, W, H);
  } else {
    // Vinyl Minimal — editorial matte charcoal with warm accent spotlight
    const g1 = ctx.createRadialGradient(W * 0.5, H * 0.26, 20, W * 0.5, H * 0.26, W * 0.85);
    g1.addColorStop(0, rgb(palette.primary, 0.26));
    g1.addColorStop(0.6, 'rgba(18,18,24,0.05)');
    g1.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = g1;
    ctx.fillRect(0, 0, W, H);
  }

  // 2. Main Glass Card / Poster Frame
  const padX = format === 'story' ? 84 : 74;
  const cardW = W - padX * 2;
  const cardY = format === 'story' ? (hasLyrics ? 200 : 280) : 74;
  const cardH = format === 'story' ? (hasLyrics ? 1500 : 1340) : H - 148;

  ctx.save();
  if (theme === 'obsidian-glass') {
    ctx.shadowColor = 'rgba(0, 0, 0, 0.55)';
    ctx.shadowBlur = 72;
    ctx.shadowOffsetY = 26;
    roundRectPath(ctx, padX, cardY, cardW, cardH, 48);
    const cardGrad = ctx.createLinearGradient(padX, cardY, padX + cardW, cardY + cardH);
    cardGrad.addColorStop(0, 'rgba(26, 26, 36, 0.78)');
    cardGrad.addColorStop(1, 'rgba(14, 14, 21, 0.88)');
    ctx.fillStyle = cardGrad;
    ctx.fill();
    ctx.shadowColor = 'transparent';
    ctx.lineWidth = 2;
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.16)';
    ctx.stroke();
  } else if (theme === 'liquid-aura') {
    roundRectPath(ctx, padX, cardY, cardW, cardH, 48);
    ctx.fillStyle = 'rgba(10, 10, 16, 0.34)';
    ctx.fill();
    ctx.lineWidth = 2;
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.22)';
    ctx.stroke();
  } else {
    roundRectPath(ctx, padX, cardY, cardW, cardH, 36);
    ctx.fillStyle = 'rgba(255, 255, 255, 0.035)';
    ctx.fill();
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.1)';
    ctx.stroke();
  }
  ctx.restore();

  const innerPad = 64;
  const contentX = padX + innerPad;
  const contentW = cardW - innerPad * 2;

  if (hasLyrics) {
    // LYRIC SHARE CARD LAYOUT (Apple Music / Spotify Lyric Story style!)
    const artSize = format === 'story' ? 148 : 122;
    const headerY = cardY + innerPad;

    // Cover thumbnail
    ctx.save();
    roundRectPath(ctx, contentX, headerY, artSize, artSize, 22);
    ctx.clip();
    if (img) {
      ctx.drawImage(img, contentX, headerY, artSize, artSize);
    } else {
      ctx.fillStyle = rgb(palette.primary, 0.4);
      ctx.fillRect(contentX, headerY, artSize, artSize);
    }
    ctx.restore();

    // Title & Artist beside cover
    const textX = contentX + artSize + 30;
    const textMaxW = contentW - artSize - 30;
    ctx.fillStyle = '#ffffff';
    ctx.font = `700 ${format === 'story' ? 40 : 34}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    ctx.textBaseline = 'top';
    const titleLines = wrapText(ctx, track.title, textMaxW, 2);
    titleLines.forEach((line, i) => {
      ctx.fillText(line, textX, headerY + 12 + i * (format === 'story' ? 48 : 42));
    });
    ctx.fillStyle = 'rgba(255,255,255,0.7)';
    ctx.font = `500 ${format === 'story' ? 30 : 26}px "DM Sans", system-ui, sans-serif`;
    const artistLines = wrapText(ctx, artistStr, textMaxW, 1);
    ctx.fillText(artistLines[0] ?? artistStr, textX, headerY + 18 + titleLines.length * (format === 'story' ? 48 : 42));

    // Lyric lines body
    const lyricFontSize = format === 'story' ? (selectedLyrics.length <= 2 ? 56 : 46) : selectedLyrics.length <= 2 ? 42 : 34;
    const lyricLineH = Math.round(lyricFontSize * 1.32);
    ctx.font = `800 ${lyricFontSize}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    ctx.fillStyle = '#ffffff';

    const wrappedLyricRows: string[] = [];
    for (const l of selectedLyrics.slice(0, 4)) {
      wrappedLyricRows.push(...wrapText(ctx, l, contentW, 2));
    }

    const totalLyricsH = wrappedLyricRows.length * lyricLineH;
    const lyricsAreaTop = headerY + artSize + (format === 'story' ? 84 : 44);
    const lyricsAreaBottom = cardY + cardH - innerPad - 58;
    const startY = Math.max(lyricsAreaTop, lyricsAreaTop + (lyricsAreaBottom - lyricsAreaTop - totalLyricsH) / 2);

    ctx.save();
    ctx.shadowColor = 'rgba(0,0,0,0.35)';
    ctx.shadowBlur = 18;
    wrappedLyricRows.forEach((row, idx) => {
      const y = startY + idx * lyricLineH;
      if (y + lyricLineH <= lyricsAreaBottom + 12) {
        ctx.fillText(row, contentX, y);
      }
    });
    ctx.restore();
  } else {
    // PURE ALBUM ART AESTHETIC CARD LAYOUT
    const artSize = format === 'story' ? contentW : 540;
    const artX = format === 'story' ? contentX : padX + (cardW - artSize) / 2 - (theme === 'vinyl-minimal' ? 46 : 0);
    const artY = cardY + (format === 'story' ? innerPad + 16 : 62);

    if (theme === 'vinyl-minimal') {
      // Peeking vinyl disc behind sleeve
      const cx = artX + artSize * 0.88;
      const cy = artY + artSize / 2;
      const radius = artSize * 0.45;
      ctx.save();
      ctx.beginPath();
      ctx.arc(cx, cy, radius, 0, Math.PI * 2);
      const discGrad = ctx.createRadialGradient(cx, cy, radius * 0.15, cx, cy, radius);
      discGrad.addColorStop(0, '#1e1e26');
      discGrad.addColorStop(0.6, '#111116');
      discGrad.addColorStop(1, '#1b1b22');
      ctx.fillStyle = discGrad;
      ctx.fill();
      // Grooves
      ctx.strokeStyle = 'rgba(255,255,255,0.06)';
      ctx.lineWidth = 2;
      for (let r = radius * 0.45; r < radius * 0.94; r += 16) {
        ctx.beginPath();
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
        ctx.stroke();
      }
      // Center label
      ctx.beginPath();
      ctx.arc(cx, cy, radius * 0.28, 0, Math.PI * 2);
      ctx.fillStyle = rgb(palette.primary, 0.9);
      ctx.fill();
      ctx.beginPath();
      ctx.arc(cx, cy, radius * 0.06, 0, Math.PI * 2);
      ctx.fillStyle = '#0c0c10';
      ctx.fill();
      ctx.restore();
    }

    // Album cover with ambient glow
    ctx.save();
    ctx.shadowColor = rgb(palette.primary, 0.35);
    ctx.shadowBlur = 54;
    ctx.shadowOffsetY = 22;
    roundRectPath(ctx, artX, artY, artSize, artSize, 32);
    ctx.fillStyle = '#181822';
    ctx.fill();
    ctx.restore();

    ctx.save();
    roundRectPath(ctx, artX, artY, artSize, artSize, 32);
    ctx.clip();
    if (img) {
      ctx.drawImage(img, artX, artY, artSize, artSize);
    } else {
      const ph = ctx.createLinearGradient(artX, artY, artX + artSize, artY + artSize);
      ph.addColorStop(0, rgb(palette.primary, 0.7));
      ph.addColorStop(1, rgb(palette.secondary, 0.7));
      ctx.fillStyle = ph;
      ctx.fillRect(artX, artY, artSize, artSize);
    }
    ctx.restore();

    ctx.save();
    roundRectPath(ctx, artX, artY, artSize, artSize, 32);
    ctx.lineWidth = 2;
    ctx.strokeStyle = 'rgba(255,255,255,0.16)';
    ctx.stroke();
    ctx.restore();

    // Track Title & Artist
    const metaY = artY + artSize + (format === 'story' ? 68 : 48);
    ctx.fillStyle = '#ffffff';
    ctx.font = `800 ${format === 'story' ? 54 : 44}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    ctx.textBaseline = 'top';
    const titleLines = wrapText(ctx, track.title, contentW, 2);
    titleLines.forEach((line, i) => {
      ctx.fillText(line, contentX, metaY + i * (format === 'story' ? 64 : 52));
    });

    const artistY = metaY + titleLines.length * (format === 'story' ? 64 : 52) + 12;
    ctx.fillStyle = 'rgba(255,255,255,0.72)';
    ctx.font = `500 ${format === 'story' ? 36 : 30}px "DM Sans", system-ui, sans-serif`;
    const artistLines = wrapText(ctx, artistStr, contentW, 1);
    ctx.fillText(artistLines[0] ?? artistStr, contentX, artistY);

    // Decorative Apple-style scrubber capsule
    if (format === 'story') {
      const barY = artistY + 84;
      roundRectPath(ctx, contentX, barY, contentW, 8, 4);
      ctx.fillStyle = 'rgba(255,255,255,0.16)';
      ctx.fill();
      roundRectPath(ctx, contentX, barY, contentW * 0.42, 8, 4);
      ctx.fillStyle = 'rgba(255,255,255,0.88)';
      ctx.fill();
    }
  }

  // 3. Wavly Footer Brand Mark
  drawWavlyBrandFooter(ctx, contentX, cardY + cardH - innerPad - 22, contentW, palette.primary, true);
}

/**
 * Aesthetic Music Share Card Studio:
 * High-res Story (9:16) & Square (1:1) canvas generator with adaptive cover colors,
 * 3 Sonic Glass presets, optional selectable lyric lines, PNG Download, Copy Image & Track Link.
 */
export function ShareMusicModal() {
  const track = useUi((s) => s.shareMusicTrack);
  const close = useUi((s) => s.closeShareMusicModal);
  const nowPlayingId = usePlayer((s) => s.nowPlaying?.videoId);
  const currentLyrics = useLyrics();

  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [theme, setTheme] = useState<CardTheme>('obsidian-glass');
  const [format, setFormat] = useState<CardFormat>('story');
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  const [palette, setPalette] = useState<Palette>(DEFAULT_PALETTE);
  const [loadingArt, setLoadingArt] = useState(false);
  const [selectedLines, setSelectedLines] = useState<string[]>([]);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const availableLyrics = useMemo(() => {
    if (!track || nowPlayingId !== track.videoId) return [];
    return extractPlainLinesFromTtml(currentLyrics.data?.ttml);
  }, [track, nowPlayingId, currentLyrics.data?.ttml]);

  useEffect(() => {
    if (!track) return;
    setSelectedLines([]);
    setStatusMsg(null);
    let active = true;
    setLoadingArt(true);
    void loadCorsSafeImage(track.thumbnail).then((loaded) => {
      if (!active) return;
      setImg(loaded);
      setPalette(loaded ? extractPalette(loaded) : DEFAULT_PALETTE);
      setLoadingArt(false);
    });
    return () => {
      active = false;
    };
  }, [track]);

  useEffect(() => {
    if (!track || !canvasRef.current) return;
    renderAestheticCard(canvasRef.current, track, img, palette, theme, format, selectedLines);
  }, [track, img, palette, theme, format, selectedLines]);

  const flashStatus = useCallback((msg: string) => {
    setStatusMsg(msg);
    window.setTimeout(() => setStatusMsg((cur) => (cur === msg ? null : cur)), 2400);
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
    const safeTitle = track.title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'track';
    const link = document.createElement('a');
    link.download = `wavly-${safeTitle}-${format}.png`;
    link.href = canvas.toDataURL('image/png');
    link.click();
    flashStatus('Kartu PNG berhasil diunduh!');
  };

  const handleCopyImage = async () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
      if (!blob) throw new Error('Gagal membuat PNG');
      if (navigator.clipboard && 'ClipboardItem' in window) {
        await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
        flashStatus('Gambar disalin! Siap paste ke IG / WA / Discord');
        return;
      }
      handleDownloadPng();
    } catch {
      handleDownloadPng();
    }
  };

  const handleCopyLink = async () => {
    await navigator.clipboard?.writeText(trackUrl).catch(() => {});
    flashStatus('Link lagu disalin!');
  };

  return (
    <div
      className="fixed inset-0 z-(--z-modal) grid place-items-center bg-black/75 p-4 backdrop-blur-lg"
      onClick={close}
    >
      <div
        className="flex max-h-[90vh] w-full max-w-[920px] flex-col overflow-hidden rounded-[26px] border border-white/12 bg-[#111117]/95 shadow-[0_30px_90px_rgba(0,0,0,0.7)] backdrop-blur-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-divider px-6 py-4">
          <div className="flex items-center gap-2.5">
            <span className="grid size-8 place-items-center rounded-full wavly-gradient-bg text-white">
              <Sparkles size={15} />
            </span>
            <div>
              <h2 className="type-title-3-emphasized text-primary">Share Music Card</h2>
              <p className="type-caption-1 text-tertiary">Desain kartu aesthetic siap share ke Story &amp; Status</p>
            </div>
          </div>
          <button
            type="button"
            onClick={close}
            className="grid size-8 place-items-center rounded-full text-secondary hover:bg-quinary hover:text-primary"
            aria-label="Close"
          >
            <X size={17} />
          </button>
        </div>

        <div className="grid min-h-0 flex-1 grid-cols-1 gap-6 overflow-y-auto p-6 md:grid-cols-[minmax(0,1fr)_340px]">
          {/* Live High-Res Preview Stage */}
          <div className="relative flex min-h-[360px] items-center justify-center rounded-[20px] border border-white/8 bg-black/45 p-5">
            {loadingArt && (
              <div className="absolute inset-0 z-10 grid place-items-center rounded-[20px] bg-black/40 backdrop-blur-xs">
                <Loader2 size={22} className="animate-spin text-white" />
              </div>
            )}
            <canvas
              ref={canvasRef}
              className={`max-h-[540px] w-auto rounded-[18px] shadow-[0_20px_60px_rgba(0,0,0,0.65)] ${
                format === 'story' ? 'aspect-[9/16]' : 'aspect-square'
              }`}
            />
          </div>

          {/* Studio Controls */}
          <div className="flex flex-col gap-5">
            {/* Aspect Ratio */}
            <div>
              <div className="type-caption-1 font-semibold uppercase tracking-[0.06em] text-tertiary">Ukuran</div>
              <div className="mt-2 grid grid-cols-2 gap-2">
                {(
                  [
                    { id: 'story', label: 'Story 9:16' },
                    { id: 'square', label: 'Square 1:1' },
                  ] as const
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setFormat(opt.id)}
                    className={`h-9 rounded-[11px] border type-callout-medium transition-colors ${
                      format === opt.id
                        ? 'border-key/50 bg-nav-selected text-primary'
                        : 'border-divider bg-quinary text-secondary hover:text-primary'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            {/* Visual Theme */}
            <div>
              <div className="type-caption-1 font-semibold uppercase tracking-[0.06em] text-tertiary">Gaya Visual</div>
              <div className="mt-2 grid grid-cols-3 gap-2">
                {(
                  [
                    { id: 'obsidian-glass', label: 'Obsidian' },
                    { id: 'liquid-aura', label: 'Liquid Aura' },
                    { id: 'vinyl-minimal', label: 'Vinyl' },
                  ] as const
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setTheme(opt.id)}
                    className={`h-9 rounded-[11px] border type-caption-1 font-semibold transition-colors ${
                      theme === opt.id
                        ? 'border-key/50 bg-nav-selected text-primary'
                        : 'border-divider bg-quinary text-secondary hover:text-primary'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            {/* Optional Lyric Picker */}
            <div className="flex min-h-0 flex-1 flex-col">
              <div className="flex items-center justify-between">
                <span className="type-caption-1 font-semibold uppercase tracking-[0.06em] text-tertiary">
                  Lirik di Kartu (Opsional · Maks 4)
                </span>
                {selectedLines.length > 0 && (
                  <button
                    type="button"
                    onClick={() => setSelectedLines([])}
                    className="type-caption-2 text-key hover:underline"
                  >
                    Reset
                  </button>
                )}
              </div>
              {availableLyrics.length > 0 ? (
                <div className="mt-2 max-h-[190px] overflow-y-auto rounded-[13px] border border-divider bg-quinary/70 p-2">
                  <div className="flex flex-col gap-1">
                    {availableLyrics.slice(0, 40).map((line, i) => {
                      const active = selectedLines.includes(line);
                      return (
                        <button
                          key={`${i}-${line}`}
                          type="button"
                          onClick={() => toggleLyricLine(line)}
                          className={`rounded-[9px] px-2.5 py-1.5 text-left type-caption-1 transition-colors ${
                            active
                              ? 'bg-key text-white font-semibold'
                              : 'text-secondary hover:bg-quaternary hover:text-primary'
                          }`}
                        >
                          {line}
                        </button>
                      );
                    })}
                  </div>
                </div>
              ) : (
                <div className="mt-2 flex items-center gap-2 rounded-[12px] border border-divider bg-quinary/50 px-3 py-2.5 type-caption-1 text-tertiary">
                  <Music2 size={14} className="flex-none" />
                  <span>Putar lagu ini untuk memilih kutipan lirik di kartu share.</span>
                </div>
              )}
            </div>

            {statusMsg && (
              <div className="flex items-center gap-1.5 rounded-[11px] border border-emerald-500/30 bg-emerald-500/12 px-3 py-2 type-caption-1 text-emerald-300">
                <Check size={14} />
                <span>{statusMsg}</span>
              </div>
            )}

            {/* Primary Actions */}
            <div className="flex flex-col gap-2">
              <button
                type="button"
                onClick={handleDownloadPng}
                className="inline-flex h-10 w-full items-center justify-center gap-2 rounded-pill wavly-gradient-bg type-callout-emphasized text-white shadow-md transition-transform hover:brightness-110 active:scale-[0.98]"
              >
                <Download size={15} />
                <span>Download PNG (HD)</span>
              </button>
              <div className="grid grid-cols-2 gap-2">
                <button
                  type="button"
                  onClick={() => void handleCopyImage()}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-pill border border-divider bg-quinary type-caption-1 font-semibold text-primary hover:bg-quaternary"
                >
                  <ImageIcon size={14} />
                  <span>Copy Image</span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleCopyLink()}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-pill border border-divider bg-quinary type-caption-1 font-semibold text-primary hover:bg-quaternary"
                >
                  <Link2 size={14} />
                  <span>Copy Link</span>
                </button>
              </div>
              <div className="flex items-center justify-between rounded-[10px] border border-divider/60 bg-black/25 px-3 py-1.5 type-caption-2 text-tertiary">
                <span className="truncate">{trackUrl}</span>
                <button
                  type="button"
                  onClick={() => void handleCopyLink()}
                  className="ml-2 text-secondary hover:text-primary"
                  aria-label="Copy link"
                >
                  <Copy size={12} />
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
