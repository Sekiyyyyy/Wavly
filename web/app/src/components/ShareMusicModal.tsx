import { Check, Copy, Download, Link2, Loader2, Quote, X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { sizedArtwork } from '@/lib/artwork';
import type { Track } from '@/data/music/types';
import { useLyrics } from '@/lyrics/useLyrics';
import { usePlayer } from '@/state/player';
import { PUBLIC_WEB_ORIGIN } from '@/state/social';
import { useUi } from '@/state/ui';

type CardStyle = 'color' | 'cover' | 'light' | 'dark';
type CardFormat = 'card' | 'story' | 'square';

interface AlbumPalette {
  top: [number, number, number];
  bottom: [number, number, number];
  accent: [number, number, number];
}

const DEFAULT_PALETTE: AlbumPalette = {
  top: [44, 44, 54],
  bottom: [16, 16, 22],
  accent: [64, 64, 78],
};

// Official Wavly wave-and-note SVG paths (viewBox 264x172, identical to LogoMark.tsx)
const WAVLY_R3 = 'M 128.40 108.00 L 154.90 74.00 L 174.40 98.00 L 143.40 130.00 Z';
const WAVLY_R2 =
  'M 77.90 117.00 L 110.60 71.60 C 117.20 62.20 125.80 60.00 133.20 60.00 C 142.90 60.00 151.20 65.20 158.20 76.00 L 160.90 80.20 C 154.60 79.50 150.00 83.50 146.20 89.60 L 113.20 141.50 L 78.40 147.00 Z';
const WAVLY_R1 =
  'M 14.70 91.00 A 23.10 23.10 0 1 1 53.80 67.20 L 97.60 133.60 C 102.20 139.80 107.80 141.50 113.20 140.20 C 108.40 148.00 100.60 156.30 90.80 159.80 C 85.80 161.30 80.20 161.50 74.70 160.50 C 64.90 158.60 56.70 153.20 50.30 144.00 Z';
const WAVLY_NOTE =
  'M 182.80 97.20 L 182.80 24.00 C 182.80 15.20 188.80 10.60 196.80 10.60 C 200.80 10.60 205.00 12.20 211.00 15.40 L 235.60 28.60 C 247.60 35.20 253.20 44.00 253.20 57.50 L 253.20 73.00 C 253.20 81.60 251.40 88.60 248.20 94.20 C 248.20 82.40 245.60 72.40 235.90 66.00 C 229.90 62.20 218.60 57.60 200.50 50.50 L 199.90 111.50 C 199.90 134.20 187.40 150.50 168.90 150.50 C 152.20 150.50 139.90 138.00 139.90 121.80 C 139.90 105.60 152.40 93.00 168.90 93.00 C 174.40 93.00 178.90 94.50 182.80 97.20 Z';

function rgb(c: [number, number, number], a = 1): string {
  return `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${a})`;
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;
  return [h / 6, s, l];
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
  const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v * 255)));
  if (s === 0) {
    const v = clamp(l);
    return [v, v, v];
  }
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const hue2rgb = (t: number) => {
    let tt = t;
    if (tt < 0) tt += 1;
    if (tt > 1) tt -= 1;
    if (tt < 1 / 6) return p + (q - p) * 6 * tt;
    if (tt < 1 / 2) return q;
    if (tt < 2 / 3) return p + (q - p) * (2 / 3 - tt) * 6;
    return p;
  };
  return [clamp(hue2rgb(h + 1 / 3)), clamp(hue2rgb(h)), clamp(hue2rgb(h - 1 / 3))];
}

/**
 * Extracts a genuinely vibrant, Spotify/Apple-Music-grade dominant color palette
 * from album artwork (avoids muddy gray-brown averaging).
 */
function extractAlbumPalette(img: HTMLImageElement): AlbumPalette {
  try {
    const s = document.createElement('canvas');
    s.width = 28;
    s.height = 28;
    const ctx = s.getContext('2d');
    if (!ctx) return DEFAULT_PALETTE;
    ctx.drawImage(img, 0, 0, 28, 28);
    const { data } = ctx.getImageData(0, 0, 28, 28);

    // 18 hue buckets (20 deg each) weighted by saturation & mid-lightness
    const buckets = Array.from({ length: 18 }, () => ({ w: 0, r: 0, g: 0, b: 0 }));
    let avgR = 0;
    let avgG = 0;
    let avgB = 0;
    let count = 0;

    for (let i = 0; i < data.length; i += 4) {
      const r = data[i]!;
      const g = data[i + 1]!;
      const b = data[i + 2]!;
      avgR += r;
      avgG += g;
      avgB += b;
      count++;
      const [h, sat, lum] = rgbToHsl(r, g, b);
      if (lum < 0.08 || lum > 0.92) continue;
      const weight = (0.15 + sat * sat * 2.4) * (1 - Math.abs(lum - 0.48) * 0.9);
      const bi = Math.min(17, Math.floor(h * 18));
      buckets[bi]!.w += weight;
      buckets[bi]!.r += r * weight;
      buckets[bi]!.g += g * weight;
      buckets[bi]!.b += b * weight;
    }

    let best = buckets[0]!;
    for (const bk of buckets) {
      if (bk.w > best.w) best = bk;
    }

    const baseR = best.w > 0.5 ? best.r / best.w : avgR / Math.max(1, count);
    const baseG = best.w > 0.5 ? best.g / best.w : avgG / Math.max(1, count);
    const baseB = best.w > 0.5 ? best.b / best.w : avgB / Math.max(1, count);

    const [h, sat, lum] = rgbToHsl(baseR, baseG, baseB);
    // Keep colors rich & legible under white typography (never neon-garish, never dull mud)
    const richSat = sat < 0.08 ? sat * 0.6 : Math.min(0.68, Math.max(0.28, sat * 0.95));
    const topL = Math.min(0.42, Math.max(0.22, lum * 0.78));
    const botL = Math.max(0.09, topL * 0.42);
    const accL = Math.min(0.56, topL + 0.12);

    return {
      top: hslToRgb(h, richSat, topL),
      bottom: hslToRgb(h, Math.min(0.58, richSat * 0.88), botL),
      accent: hslToRgb(h, Math.min(0.75, richSat * 1.1), accL),
    };
  } catch {
    return DEFAULT_PALETTE;
  }
}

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

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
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

function drawCoverCropped(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  dx: number,
  dy: number,
  dw: number,
  dh: number,
) {
  const srcRatio = img.naturalWidth / Math.max(1, img.naturalHeight);
  const dstRatio = dw / Math.max(1, dh);
  let sx = 0;
  let sy = 0;
  let sw = img.naturalWidth;
  let sh = img.naturalHeight;
  if (srcRatio > dstRatio) {
    sw = img.naturalHeight * dstRatio;
    sx = (img.naturalWidth - sw) / 2;
  } else {
    sh = img.naturalWidth / dstRatio;
    sy = (img.naturalHeight - sh) / 2;
  }
  ctx.drawImage(img, sx, sy, sw, sh, dx, dy, dw, dh);
}

/** Draws the authentic official Wavly wave-and-note mark + wordmark cleanly on Canvas. */
function drawWavlyBrandFooter(
  ctx: CanvasRenderingContext2D,
  x: number,
  centerY: number,
  width: number,
  lightInk: boolean,
  albumName?: string,
) {
  const markW = 42;
  const scale = markW / 264;
  const markH = 172 * scale;
  const ink = lightInk ? 'rgba(255,255,255,0.88)' : 'rgba(18,18,22,0.86)';
  const inkMid = lightInk ? 'rgba(255,255,255,0.68)' : 'rgba(18,18,22,0.65)';
  const inkSoft = lightInk ? 'rgba(255,255,255,0.48)' : 'rgba(18,18,22,0.48)';

  ctx.save();
  ctx.translate(x, centerY - markH / 2);
  ctx.scale(scale, scale);
  if (typeof Path2D !== 'undefined') {
    ctx.fillStyle = inkSoft;
    ctx.fill(new Path2D(WAVLY_R3));
    ctx.fillStyle = inkMid;
    ctx.fill(new Path2D(WAVLY_R2));
    ctx.fillStyle = ink;
    ctx.fill(new Path2D(WAVLY_R1));
    ctx.fill(new Path2D(WAVLY_NOTE));
  }
  ctx.restore();

  ctx.save();
  ctx.textBaseline = 'middle';
  ctx.fillStyle = ink;
  ctx.font = '700 26px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif';
  ctx.fillText('Wavly', x + markW + 12, centerY + 1);

  if (albumName) {
    ctx.font = '500 21px "DM Sans", system-ui, sans-serif';
    ctx.fillStyle = lightInk ? 'rgba(255,255,255,0.52)' : 'rgba(18,18,22,0.48)';
    ctx.textAlign = 'right';
    const trimmed = albumName.length > 30 ? `${albumName.slice(0, 29)}…` : albumName;
    ctx.fillText(trimmed, x + width, centerY + 1);
    ctx.textAlign = 'left';
  }
  ctx.restore();
}

function getFormatDimensions(format: CardFormat): { W: number; H: number } {
  if (format === 'story') return { W: 1080, H: 1920 };
  if (format === 'square') return { W: 1080, H: 1080 };
  return { W: 1080, H: 1350 };
}

function drawSurfaceBackground(
  ctx: CanvasRenderingContext2D,
  style: CardStyle,
  palette: AlbumPalette,
  W: number,
  H: number,
) {
  if (style === 'light') {
    ctx.fillStyle = '#F6F5F1';
    ctx.fillRect(0, 0, W, H);
    return;
  }
  if (style === 'dark') {
    ctx.fillStyle = '#0A0A0D';
    ctx.fillRect(0, 0, W, H);
    return;
  }
  // Smooth rich dominant-color Spotify/Apple Music tonal backdrop
  const grad = ctx.createLinearGradient(0, 0, 0, H);
  grad.addColorStop(0, rgb(palette.top, 1));
  grad.addColorStop(1, rgb(palette.bottom, 1));
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, W, H);
}

function renderMusicShareCard(
  canvas: HTMLCanvasElement,
  track: Track,
  img: HTMLImageElement | null,
  palette: AlbumPalette,
  style: CardStyle,
  format: CardFormat,
  selectedLyrics: string[],
) {
  const { W, H } = getFormatDimensions(format);
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const artistStr = track.artists.map((a) => a.name).join(', ') || 'Unknown Artist';
  const albumStr = track.album?.name ?? '';
  const isLight = style === 'light';
  const hasLyrics = selectedLyrics.length > 0;

  // ---- LYRIC QUOTE MODE (Apple Music / Spotify Authentic Lyric Share) ----
  if (hasLyrics) {
    drawSurfaceBackground(ctx, style === 'cover' ? 'color' : style, palette, W, H);

    const padX = format === 'square' ? 84 : 88;
    const padY = format === 'story' ? 190 : format === 'card' ? 104 : 82;
    const contentW = W - padX * 2;
    const artSize = format === 'square' ? 104 : 118;

    // Header: mini cover + track title & artist
    ctx.save();
    roundRect(ctx, padX, padY, artSize, artSize, 16);
    ctx.clip();
    if (img) drawCoverCropped(ctx, img, padX, padY, artSize, artSize);
    else {
      ctx.fillStyle = rgb(palette.accent, 1);
      ctx.fillRect(padX, padY, artSize, artSize);
    }
    ctx.restore();

    const hx = padX + artSize + 26;
    const hw = contentW - artSize - 26;
    ctx.textBaseline = 'top';
    ctx.fillStyle = isLight ? '#121216' : '#FFFFFF';
    ctx.font = `700 ${format === 'square' ? 32 : 36}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    ctx.fillText(wrapText(ctx, track.title, hw, 1)[0] ?? track.title, hx, padY + 14);

    ctx.fillStyle = isLight ? 'rgba(18,18,22,0.62)' : 'rgba(255,255,255,0.72)';
    ctx.font = `500 ${format === 'square' ? 25 : 28}px "DM Sans", system-ui, sans-serif`;
    ctx.fillText(wrapText(ctx, artistStr, hw, 1)[0] ?? artistStr, hx, padY + (format === 'square' ? 56 : 62));

    // Oversized left-aligned crisp lyric lines
    const lineCount = selectedLyrics.length;
    const fontSize =
      format === 'story'
        ? lineCount <= 2
          ? 66
          : 54
        : format === 'card'
          ? lineCount <= 2
            ? 56
            : 46
          : lineCount <= 2
            ? 46
            : 38;
    const lineH = Math.round(fontSize * 1.22);
    ctx.font = `700 ${fontSize}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    ctx.fillStyle = isLight ? '#121216' : '#FFFFFF';

    const rows: string[] = [];
    for (const line of selectedLyrics.slice(0, 4)) {
      rows.push(...wrapText(ctx, line, contentW, 2));
    }
    const blockH = rows.length * lineH;
    const bodyTop = padY + artSize + (format === 'story' ? 92 : 52);
    const bodyBottom = H - (format === 'story' ? 168 : 112);
    const startY = Math.max(bodyTop, bodyTop + (bodyBottom - bodyTop - blockH) / 2);

    rows.forEach((row, i) => {
      const y = startY + i * lineH;
      if (y + lineH <= bodyBottom) ctx.fillText(row, padX, y);
    });

    const footerY = H - (format === 'story' ? 104 : 62);
    drawWavlyBrandFooter(ctx, padX, footerY, contentW, !isLight, albumStr);
    return;
  }

  // ---- FULL-BLEED COVER STYLE ----
  if (style === 'cover') {
    ctx.fillStyle = rgb(palette.bottom, 1);
    ctx.fillRect(0, 0, W, H);
    if (img) {
      drawCoverCropped(ctx, img, 0, 0, W, H);
    } else {
      drawSurfaceBackground(ctx, 'color', palette, W, H);
    }

    // Refined optical bottom vignette (keeps top 55% pure untouched artwork!)
    const scrim = ctx.createLinearGradient(0, H * 0.42, 0, H);
    scrim.addColorStop(0, 'rgba(0,0,0,0)');
    scrim.addColorStop(0.42, 'rgba(0,0,0,0.38)');
    scrim.addColorStop(0.78, 'rgba(0,0,0,0.82)');
    scrim.addColorStop(1, 'rgba(0,0,0,0.94)');
    ctx.fillStyle = scrim;
    ctx.fillRect(0, 0, W, H);

    const padX = 76;
    const contentW = W - padX * 2;
    const footerY = H - (format === 'story' ? 96 : 62);

    const titleSize = format === 'story' ? 68 : format === 'card' ? 60 : 52;
    const titleLH = Math.round(titleSize * 1.12);
    const artistSize = format === 'story' ? 35 : format === 'card' ? 32 : 29;

    ctx.textBaseline = 'top';
    ctx.font = `800 ${titleSize}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    const titleLines = wrapText(ctx, track.title, contentW, 2);

    const artistY = footerY - (format === 'story' ? 108 : 88);
    const titleY = artistY - titleLines.length * titleLH - 12;

    ctx.fillStyle = '#FFFFFF';
    titleLines.forEach((l, i) => ctx.fillText(l, padX, titleY + i * titleLH));

    ctx.fillStyle = 'rgba(255,255,255,0.78)';
    ctx.font = `500 ${artistSize}px "DM Sans", system-ui, sans-serif`;
    ctx.fillText(wrapText(ctx, artistStr, contentW, 1)[0] ?? artistStr, padX, artistY);

    drawWavlyBrandFooter(ctx, padX, footerY, contentW, true, albumStr);
    return;
  }

  // ---- SPOTIFY / APPLE MUSIC TINTED CARD, LIGHT STUDIO, OR DARK OBSIDIAN ----
  drawSurfaceBackground(ctx, style, palette, W, H);

  const padX = format === 'square' ? 88 : 84;
  const contentW = W - padX * 2;
  const artSize =
    format === 'story'
      ? contentW
      : format === 'card'
        ? contentW
        : 660;
  const artX = (W - artSize) / 2;
  const artY =
    format === 'story'
      ? 310
      : format === 'card'
        ? 84
        : 68;
  const artRadius = format === 'square' ? 18 : 22;

  // Natural ambient shadow under the cover
  ctx.save();
  ctx.shadowColor = isLight ? 'rgba(18, 18, 22, 0.20)' : 'rgba(0, 0, 0, 0.48)';
  ctx.shadowBlur = isLight ? 44 : 60;
  ctx.shadowOffsetY = isLight ? 18 : 26;
  roundRect(ctx, artX, artY, artSize, artSize, artRadius);
  ctx.fillStyle = isLight ? '#E8E6DF' : '#141418';
  ctx.fill();
  ctx.restore();

  // Crisp album artwork
  ctx.save();
  roundRect(ctx, artX, artY, artSize, artSize, artRadius);
  ctx.clip();
  if (img) drawCoverCropped(ctx, img, artX, artY, artSize, artSize);
  else {
    ctx.fillStyle = rgb(palette.accent, 1);
    ctx.fillRect(artX, artY, artSize, artSize);
  }
  ctx.restore();

  // Subtle 1px optical inner edge
  ctx.save();
  roundRect(ctx, artX, artY, artSize, artSize, artRadius);
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = isLight ? 'rgba(18,18,22,0.08)' : 'rgba(255,255,255,0.12)';
  ctx.stroke();
  ctx.restore();

  // Tight, high-craft track typography aligned cleanly to artwork left edge across all formats
  const textX = artX;
  const textW = artSize;
  const metaY = artY + artSize + (format === 'story' ? 54 : format === 'card' ? 42 : 34);
  const titleSize = format === 'story' ? 56 : format === 'card' ? 50 : 40;
  const titleLH = Math.round(titleSize * 1.14);
  const artistSize = format === 'story' ? 34 : format === 'card' ? 31 : 26;

  ctx.textBaseline = 'top';
  ctx.fillStyle = isLight ? '#121216' : '#FFFFFF';
  ctx.font = `800 ${titleSize}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
  const titleLines = wrapText(ctx, track.title, textW, 2);
  titleLines.forEach((l, i) => ctx.fillText(l, textX, metaY + i * titleLH));

  ctx.fillStyle = isLight ? 'rgba(18,18,22,0.62)' : 'rgba(255,255,255,0.72)';
  ctx.font = `500 ${artistSize}px "DM Sans", system-ui, sans-serif`;
  ctx.fillText(wrapText(ctx, artistStr, textW, 1)[0] ?? artistStr, textX, metaY + titleLines.length * titleLH + 10);

  const footerY = H - (format === 'story' ? 104 : format === 'card' ? 62 : 56);
  drawWavlyBrandFooter(ctx, textX, footerY, textW, !isLight, albumStr);
}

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
  const [style, setStyle] = useState<CardStyle>('color');
  const [format, setFormat] = useState<CardFormat>('card');
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  const [palette, setPalette] = useState<AlbumPalette>(DEFAULT_PALETTE);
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
    void loadCorsSafeImage(track.thumbnail).then((loaded) => {
      if (!active) return;
      setImg(loaded);
      setPalette(loaded ? extractAlbumPalette(loaded) : DEFAULT_PALETTE);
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
    if (!track || !canvasRef.current) return;
    renderMusicShareCard(canvasRef.current, track, img, palette, style, format, selectedLines);
  }, [track, img, palette, style, format, selectedLines]);

  const flashStatus = useCallback((msg: string) => {
    setStatusMsg(msg);
    window.setTimeout(() => setStatusMsg((cur) => (cur === msg ? null : cur)), 2200);
  }, []);

  if (!track) return null;

  const trackUrl = `${PUBLIC_WEB_ORIGIN}/track/${encodeURIComponent(track.videoId)}`;
  const styleOptions: { id: CardStyle; label: string; bg: string }[] = [
    { id: 'color', label: 'Color', bg: `linear-gradient(180deg, ${rgb(palette.top)} 0%, ${rgb(palette.bottom)} 100%)` },
    { id: 'cover', label: 'Cover', bg: `linear-gradient(180deg, ${rgb(palette.accent)} 0%, #0a0a0d 100%)` },
    { id: 'light', label: 'Light', bg: '#F6F5F1' },
    { id: 'dark', label: 'Dark', bg: '#0A0A0D' },
  ];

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
            <h2 className="truncate type-body-reduced-emphasized text-primary">Share Song</h2>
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

              {/* Clean 4-swatch horizontal row (like Spotify / IG story picker) */}
              <div className="grid grid-cols-4 gap-2">
                {styleOptions.map((opt) => {
                  const active = style === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => setStyle(opt.id)}
                      className="group flex cursor-pointer flex-col items-center gap-1.5 py-1"
                    >
                      <span
                        className={`size-9 rounded-full transition-transform group-hover:scale-105 ${
                          active
                            ? 'ring-2 ring-white ring-offset-2 ring-offset-[#131318]'
                            : 'ring-1 ring-white/20'
                        }`}
                        style={{ background: opt.bg }}
                      />
                      <span
                        className={`type-caption-2 transition-colors ${
                          active ? 'font-semibold text-primary' : 'text-tertiary group-hover:text-secondary'
                        }`}
                      >
                        {opt.label}
                      </span>
                    </button>
                  );
                })}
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
