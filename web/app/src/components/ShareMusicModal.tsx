import { Check, Download, Image as ImageIcon, Link2, Loader2, X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { sizedArtwork } from '@/lib/artwork';
import type { Track } from '@/data/music/types';
import { useLyrics } from '@/lyrics/useLyrics';
import { usePlayer } from '@/state/player';
import { PUBLIC_WEB_ORIGIN } from '@/state/social';
import { useUi } from '@/state/ui';

type CardStyle = 'glass' | 'poster' | 'paper' | 'obsidian';
type CardFormat = 'story' | 'square';

interface CoverTone {
  dark: [number, number, number];
  mid: [number, number, number];
  bottom: [number, number, number];
}

const DEFAULT_TONE: CoverTone = {
  dark: [18, 18, 22],
  mid: [42, 42, 50],
  bottom: [14, 14, 18],
};

function rgb(c: [number, number, number], a = 1): string {
  return `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${a})`;
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

let cachedGrainCanvas: HTMLCanvasElement | null = null;
function getGrainCanvas(): HTMLCanvasElement {
  if (cachedGrainCanvas) return cachedGrainCanvas;
  const c = document.createElement('canvas');
  c.width = 160;
  c.height = 160;
  const ctx = c.getContext('2d');
  if (ctx) {
    const imgData = ctx.createImageData(160, 160);
    const d = imgData.data;
    let seed = 1337;
    for (let i = 0; i < d.length; i += 4) {
      seed = (seed * 16807) % 2147483647;
      const v = (seed & 255);
      d[i] = v;
      d[i + 1] = v;
      d[i + 2] = v;
      d[i + 3] = 16;
    }
    ctx.putImageData(imgData, 0, 0);
  }
  cachedGrainCanvas = c;
  return c;
}

function applyFilmGrain(ctx: CanvasRenderingContext2D, w: number, h: number, alpha = 0.08) {
  ctx.save();
  ctx.globalAlpha = alpha;
  const pattern = ctx.createPattern(getGrainCanvas(), 'repeat');
  if (pattern) {
    ctx.fillStyle = pattern;
    ctx.fillRect(0, 0, w, h);
  }
  ctx.restore();
}

function sampleCoverTone(img: HTMLImageElement): CoverTone {
  try {
    const s = document.createElement('canvas');
    s.width = 24;
    s.height = 24;
    const ctx = s.getContext('2d');
    if (!ctx) return DEFAULT_TONE;
    ctx.drawImage(img, 0, 0, 24, 24);
    const { data } = ctx.getImageData(0, 0, 24, 24);
    let rAll = 0;
    let gAll = 0;
    let bAll = 0;
    let nAll = 0;
    let rBot = 0;
    let gBot = 0;
    let bBot = 0;
    let nBot = 0;

    for (let y = 0; y < 24; y++) {
      for (let x = 0; x < 24; x++) {
        const idx = (y * 24 + x) * 4;
        const r = data[idx]!;
        const g = data[idx + 1]!;
        const b = data[idx + 2]!;
        rAll += r;
        gAll += g;
        bAll += b;
        nAll++;
        if (y >= 18) {
          rBot += r;
          gBot += g;
          bBot += b;
          nBot++;
        }
      }
    }
    const ar = rAll / Math.max(1, nAll);
    const ag = gAll / Math.max(1, nAll);
    const ab = bAll / Math.max(1, nAll);
    const br = rBot / Math.max(1, nBot);
    const bg = gBot / Math.max(1, nBot);
    const bb = bBot / Math.max(1, nBot);
    return {
      dark: [clampByte(ar * 0.24), clampByte(ag * 0.24), clampByte(ab * 0.26)],
      mid: [clampByte(ar * 0.62), clampByte(ag * 0.62), clampByte(ab * 0.66)],
      bottom: [clampByte(br * 0.2), clampByte(bg * 0.2), clampByte(bb * 0.22)],
    };
  } catch {
    return DEFAULT_TONE;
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

function drawBlurredBackdrop(ctx: CanvasRenderingContext2D, img: HTMLImageElement | null, tone: CoverTone, w: number, h: number) {
  ctx.fillStyle = rgb(tone.dark, 1);
  ctx.fillRect(0, 0, w, h);
  if (img) {
    ctx.save();
    ctx.filter = 'blur(88px) saturate(1.45) brightness(0.76)';
    drawCoverCropped(ctx, img, -140, -140, w + 280, h + 280);
    ctx.restore();
    // Soft dark tonal wash for consistent contrast
    const veil = ctx.createLinearGradient(0, 0, 0, h);
    veil.addColorStop(0, 'rgba(0,0,0,0.16)');
    veil.addColorStop(0.5, 'rgba(0,0,0,0.28)');
    veil.addColorStop(1, 'rgba(0,0,0,0.52)');
    ctx.fillStyle = veil;
    ctx.fillRect(0, 0, w, h);
  }
}

function drawMinimalWordmark(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  light: boolean,
  rightText?: string,
) {
  ctx.save();
  ctx.textBaseline = 'middle';
  ctx.font = '700 22px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif';
  ctx.fillStyle = light ? 'rgba(255,255,255,0.72)' : 'rgba(20,20,24,0.68)';
  ctx.fillText('WAVLY', x, y);

  if (rightText) {
    ctx.font = '500 20px "DM Sans", system-ui, sans-serif';
    ctx.fillStyle = light ? 'rgba(255,255,255,0.44)' : 'rgba(20,20,24,0.42)';
    ctx.textAlign = 'right';
    const trimmed = rightText.length > 34 ? `${rightText.slice(0, 33)}…` : rightText;
    ctx.fillText(trimmed, x + width, y);
    ctx.textAlign = 'left';
  }
  ctx.restore();
}

function renderEditorialCard(
  canvas: HTMLCanvasElement,
  track: Track,
  img: HTMLImageElement | null,
  tone: CoverTone,
  style: CardStyle,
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
  const albumStr = track.album?.name ?? '';
  const hasLyrics = selectedLyrics.length > 0;
  const isLight = style === 'paper';

  // ---- LYRIC QUOTE MODE (Apple Music / Editorial Typography) ----
  if (hasLyrics) {
    if (style === 'paper') {
      ctx.fillStyle = '#F2EFE9';
      ctx.fillRect(0, 0, W, H);
    } else if (style === 'obsidian') {
      ctx.fillStyle = '#0D0D10';
      ctx.fillRect(0, 0, W, H);
    } else {
      drawBlurredBackdrop(ctx, img, tone, W, H);
    }

    const padX = format === 'story' ? 92 : 84;
    const padY = format === 'story' ? 180 : 88;
    const contentW = W - padX * 2;
    const artSize = format === 'story' ? 124 : 108;

    // Header: crisp mini cover + title & artist
    ctx.save();
    roundRect(ctx, padX, padY, artSize, artSize, 18);
    ctx.clip();
    if (img) drawCoverCropped(ctx, img, padX, padY, artSize, artSize);
    else {
      ctx.fillStyle = rgb(tone.mid, 1);
      ctx.fillRect(padX, padY, artSize, artSize);
    }
    ctx.restore();

    const hx = padX + artSize + 28;
    const hw = contentW - artSize - 28;
    ctx.textBaseline = 'top';
    ctx.fillStyle = isLight ? '#141418' : '#FFFFFF';
    ctx.font = `700 ${format === 'story' ? 36 : 32}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    const tLines = wrapText(ctx, track.title, hw, 1);
    ctx.fillText(tLines[0] ?? track.title, hx, padY + (format === 'story' ? 20 : 14));

    ctx.fillStyle = isLight ? 'rgba(20,20,24,0.6)' : 'rgba(255,255,255,0.68)';
    ctx.font = `500 ${format === 'story' ? 28 : 25}px "DM Sans", system-ui, sans-serif`;
    const aLines = wrapText(ctx, artistStr, hw, 1);
    ctx.fillText(aLines[0] ?? artistStr, hx, padY + (format === 'story' ? 68 : 56));

    // Lyric lines body — generous editorial scale
    const fontSize = format === 'story' ? (selectedLyrics.length <= 2 ? 64 : 52) : selectedLyrics.length <= 2 ? 46 : 38;
    const lineH = Math.round(fontSize * 1.24);
    ctx.font = `700 ${fontSize}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    ctx.fillStyle = isLight ? '#141418' : '#FFFFFF';

    const rows: string[] = [];
    for (const l of selectedLyrics.slice(0, 4)) {
      rows.push(...wrapText(ctx, l, contentW, 2));
    }
    const blockH = rows.length * lineH;
    const bodyTop = padY + artSize + (format === 'story' ? 96 : 52);
    const bodyBottom = H - (format === 'story' ? 160 : 96);
    const startY = Math.max(bodyTop, bodyTop + (bodyBottom - bodyTop - blockH) / 2);

    rows.forEach((row, i) => {
      const y = startY + i * lineH;
      if (y + lineH <= bodyBottom) ctx.fillText(row, padX, y);
    });

    drawMinimalWordmark(ctx, padX, H - (format === 'story' ? 112 : 64), contentW, !isLight, albumStr);
    applyFilmGrain(ctx, W, H, isLight ? 0.045 : 0.07);
    return;
  }

  // ---- STYLE 1: FULL-BLEED EDITORIAL POSTER ----
  if (style === 'poster') {
    ctx.fillStyle = rgb(tone.bottom, 1);
    ctx.fillRect(0, 0, W, H);
    const heroH = format === 'story' ? Math.round(H * 0.74) : Math.round(H * 0.78);
    if (img) {
      drawCoverCropped(ctx, img, 0, 0, W, heroH);
    } else {
      ctx.fillStyle = rgb(tone.mid, 1);
      ctx.fillRect(0, 0, W, heroH);
    }

    // Smooth optical exponential scrim melting artwork seamlessly into deep ink
    const scrim = ctx.createLinearGradient(0, heroH * 0.34, 0, heroH + 60);
    scrim.addColorStop(0, rgb(tone.bottom, 0));
    scrim.addColorStop(0.45, rgb(tone.bottom, 0.32));
    scrim.addColorStop(0.78, rgb(tone.bottom, 0.88));
    scrim.addColorStop(1, rgb(tone.bottom, 1));
    ctx.fillStyle = scrim;
    ctx.fillRect(0, 0, W, H);

    const padX = 82;
    const contentW = W - padX * 2;
    const footerY = H - (format === 'story' ? 96 : 58);

    ctx.textBaseline = 'top';
    ctx.font = `800 ${format === 'story' ? 68 : 54}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    const titleLines = wrapText(ctx, track.title, contentW, 2);
    const titleLH = format === 'story' ? 76 : 60;

    ctx.font = `500 ${format === 'story' ? 36 : 30}px "DM Sans", system-ui, sans-serif`;
    const artistLines = wrapText(ctx, artistStr, contentW, 1);

    const artistY = footerY - (format === 'story' ? 124 : 92);
    const titleY = artistY - titleLines.length * titleLH - 14;

    ctx.fillStyle = '#FFFFFF';
    ctx.font = `800 ${format === 'story' ? 68 : 54}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    titleLines.forEach((l, i) => ctx.fillText(l, padX, titleY + i * titleLH));

    ctx.fillStyle = 'rgba(255,255,255,0.72)';
    ctx.font = `500 ${format === 'story' ? 36 : 30}px "DM Sans", system-ui, sans-serif`;
    ctx.fillText(artistLines[0] ?? artistStr, padX, artistY);

    // Delicate hairline above colophon
    ctx.fillStyle = 'rgba(255,255,255,0.14)';
    ctx.fillRect(padX, footerY - 34, contentW, 1.5);
    drawMinimalWordmark(ctx, padX, footerY, contentW, true, albumStr);
    applyFilmGrain(ctx, W, H, 0.065);
    return;
  }

  // ---- STYLE 2: APPLE GLASS (Real Blurred Artwork + Single Clean Floating Frosted Card) ----
  if (style === 'glass') {
    drawBlurredBackdrop(ctx, img, tone, W, H);

    const cardW = format === 'story' ? 840 : 880;
    const innerPad = 48;
    const artSize = format === 'story' ? cardW - innerPad * 2 : 520;
    const cardH = format === 'story' ? artSize + 300 : 880;
    const cardX = (W - cardW) / 2;
    const cardY = (H - cardH) / 2;

    // Single refined frosted glass surface
    ctx.save();
    ctx.shadowColor = 'rgba(0,0,0,0.45)';
    ctx.shadowBlur = 70;
    ctx.shadowOffsetY = 28;
    roundRect(ctx, cardX, cardY, cardW, cardH, 40);
    ctx.fillStyle = 'rgba(18, 18, 22, 0.44)';
    ctx.fill();
    ctx.shadowColor = 'transparent';
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = 'rgba(255,255,255,0.18)';
    ctx.stroke();
    ctx.restore();

    const artX = format === 'story' ? cardX + innerPad : (W - artSize) / 2;
    const artY = cardY + innerPad;

    ctx.save();
    ctx.shadowColor = 'rgba(0,0,0,0.35)';
    ctx.shadowBlur = 32;
    ctx.shadowOffsetY = 12;
    roundRect(ctx, artX, artY, artSize, artSize, 24);
    ctx.fillStyle = '#18181d';
    ctx.fill();
    ctx.restore();

    ctx.save();
    roundRect(ctx, artX, artY, artSize, artSize, 24);
    ctx.clip();
    if (img) drawCoverCropped(ctx, img, artX, artY, artSize, artSize);
    else {
      ctx.fillStyle = rgb(tone.mid, 1);
      ctx.fillRect(artX, artY, artSize, artSize);
    }
    ctx.restore();

    const tx = cardX + innerPad;
    const tw = cardW - innerPad * 2;
    const ty = artY + artSize + (format === 'story' ? 38 : 34);

    ctx.textBaseline = 'top';
    ctx.fillStyle = '#FFFFFF';
    ctx.font = `700 ${format === 'story' ? 44 : 40}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
    const titleLines = wrapText(ctx, track.title, tw, 2);
    const tlh = format === 'story' ? 52 : 46;
    titleLines.forEach((l, i) => ctx.fillText(l, tx, ty + i * tlh));

    ctx.fillStyle = 'rgba(255,255,255,0.68)';
    ctx.font = `500 ${format === 'story' ? 30 : 27}px "DM Sans", system-ui, sans-serif`;
    const artistLines = wrapText(ctx, artistStr, tw, 1);
    ctx.fillText(artistLines[0] ?? artistStr, tx, ty + titleLines.length * tlh + 8);

    drawMinimalWordmark(ctx, tx, cardY + cardH - innerPad + 6, tw, true, albumStr);
    applyFilmGrain(ctx, W, H, 0.06);
    return;
  }

  // ---- STYLE 3 & 4: SWISS PRINT (Archival Paper / Matte Obsidian) ----
  ctx.fillStyle = isLight ? '#F2EFE9' : '#0D0D10';
  ctx.fillRect(0, 0, W, H);

  const margin = format === 'story' ? 96 : 86;
  const contentW = W - margin * 2;
  const artSize = format === 'story' ? contentW : 580;
  const artX = format === 'story' ? margin : (W - artSize) / 2;
  const artY = format === 'story' ? 220 : 88;

  // Delicate architectural shadow behind square print cover
  ctx.save();
  ctx.shadowColor = isLight ? 'rgba(20, 20, 24, 0.18)' : 'rgba(0, 0, 0, 0.58)';
  ctx.shadowBlur = 46;
  ctx.shadowOffsetY = 20;
  roundRect(ctx, artX, artY, artSize, artSize, 16);
  ctx.fillStyle = isLight ? '#E6E2DA' : '#18181D';
  ctx.fill();
  ctx.restore();

  ctx.save();
  roundRect(ctx, artX, artY, artSize, artSize, 16);
  ctx.clip();
  if (img) drawCoverCropped(ctx, img, artX, artY, artSize, artSize);
  else {
    ctx.fillStyle = rgb(tone.mid, 1);
    ctx.fillRect(artX, artY, artSize, artSize);
  }
  ctx.restore();

  ctx.save();
  roundRect(ctx, artX, artY, artSize, artSize, 16);
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = isLight ? 'rgba(20,20,24,0.08)' : 'rgba(255,255,255,0.09)';
  ctx.stroke();
  ctx.restore();

  const metaY = artY + artSize + (format === 'story' ? 68 : 44);
  ctx.textBaseline = 'top';
  ctx.fillStyle = isLight ? '#141418' : '#F6F6F9';
  ctx.font = `800 ${format === 'story' ? 56 : 44}px "Wavly SF Pro Display", "DM Sans", system-ui, sans-serif`;
  const titleLines = wrapText(ctx, track.title, contentW, 2);
  const tlh = format === 'story' ? 64 : 50;
  titleLines.forEach((l, i) => ctx.fillText(l, margin, metaY + i * tlh));

  ctx.fillStyle = isLight ? 'rgba(20,20,24,0.62)' : 'rgba(255,255,255,0.62)';
  ctx.font = `500 ${format === 'story' ? 34 : 28}px "DM Sans", system-ui, sans-serif`;
  const artistLines = wrapText(ctx, artistStr, contentW, 1);
  ctx.fillText(artistLines[0] ?? artistStr, margin, metaY + titleLines.length * tlh + 12);

  const footerY = H - (format === 'story' ? 116 : 64);
  ctx.fillStyle = isLight ? 'rgba(20,20,24,0.12)' : 'rgba(255,255,255,0.12)';
  ctx.fillRect(margin, footerY - 34, contentW, 1.5);
  drawMinimalWordmark(ctx, margin, footerY, contentW, !isLight, albumStr);
  applyFilmGrain(ctx, W, H, isLight ? 0.04 : 0.055);
}

const STYLE_OPTIONS: { id: CardStyle; label: string; swatch: string }[] = [
  { id: 'glass', label: 'Glass', swatch: 'linear-gradient(135deg, #2d2d36 0%, #15151b 100%)' },
  { id: 'poster', label: 'Poster', swatch: 'linear-gradient(180deg, #52525b 0%, #09090b 100%)' },
  { id: 'paper', label: 'Paper', swatch: '#F2EFE9' },
  { id: 'obsidian', label: 'Obsidian', swatch: '#0D0D10' },
];

/**
 * Clean Editorial Share Card Studio:
 * Zero AI-slop gimmicks — real blurred artwork + subtle film grain + 4 museum-grade layouts.
 */
export function ShareMusicModal() {
  const track = useUi((s) => s.shareMusicTrack);
  const close = useUi((s) => s.closeShareMusicModal);
  const nowPlayingId = usePlayer((s) => s.nowPlaying?.videoId);
  const currentLyrics = useLyrics();

  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [style, setStyle] = useState<CardStyle>('glass');
  const [format, setFormat] = useState<CardFormat>('story');
  const [img, setImg] = useState<HTMLImageElement | null>(null);
  const [tone, setTone] = useState<CoverTone>(DEFAULT_TONE);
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
      setTone(loaded ? sampleCoverTone(loaded) : DEFAULT_TONE);
      setLoadingArt(false);
    });
    return () => {
      active = false;
    };
  }, [track]);

  useEffect(() => {
    if (!track || !canvasRef.current) return;
    renderEditorialCard(canvasRef.current, track, img, tone, style, format, selectedLines);
  }, [track, img, tone, style, format, selectedLines]);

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
    const safeTitle = track.title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'track';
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
        flashStatus('Gambar disalin ke clipboard');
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
      className="fixed inset-0 z-(--z-modal) grid place-items-center bg-black/72 p-4 backdrop-blur-md"
      onClick={close}
    >
      <div
        className="flex max-h-[88vh] w-full max-w-[820px] flex-col overflow-hidden rounded-[22px] border border-white/[0.1] bg-[#141418]/95 shadow-[0_32px_96px_rgba(0,0,0,0.72)] backdrop-blur-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-white/[0.08] px-5 py-3.5">
          <div className="min-w-0">
            <h2 className="truncate type-body-reduced-emphasized text-primary">{track.title}</h2>
            <p className="truncate type-caption-1 text-tertiary">
              {track.artists.map((a) => a.name).join(', ') || 'Share'}
            </p>
          </div>
          <button
            type="button"
            onClick={close}
            className="grid size-7 flex-none place-items-center rounded-full text-secondary hover:bg-white/[0.08] hover:text-primary"
            aria-label="Close"
          >
            <X size={16} />
          </button>
        </div>

        <div className="grid min-h-0 flex-1 grid-cols-1 gap-5 overflow-y-auto p-5 md:grid-cols-[minmax(0,1fr)_300px]">
          {/* Preview Stage */}
          <div className="relative flex min-h-[340px] items-center justify-center rounded-[16px] bg-black/50 p-4">
            {loadingArt && (
              <div className="absolute inset-0 z-10 grid place-items-center rounded-[16px] bg-black/35">
                <Loader2 size={20} className="animate-spin text-white/80" />
              </div>
            )}
            <canvas
              ref={canvasRef}
              className={`max-h-[500px] w-auto rounded-[12px] shadow-[0_18px_52px_rgba(0,0,0,0.6)] ${
                format === 'story' ? 'aspect-[9/16]' : 'aspect-square'
              }`}
            />
          </div>

          {/* Minimal Controls */}
          <div className="flex flex-col gap-5">
            <div>
              <div className="type-caption-2 font-semibold uppercase tracking-[0.06em] text-tertiary">Format</div>
              <div className="mt-2 grid grid-cols-2 gap-1.5 rounded-[11px] bg-white/[0.05] p-1">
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
                    className={`h-8 rounded-[8px] type-caption-1 font-medium transition-colors ${
                      format === opt.id ? 'bg-white/[0.14] text-primary' : 'text-secondary hover:text-primary'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            <div>
              <div className="type-caption-2 font-semibold uppercase tracking-[0.06em] text-tertiary">Style</div>
              <div className="mt-2 grid grid-cols-2 gap-2">
                {STYLE_OPTIONS.map((opt) => {
                  const active = style === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => setStyle(opt.id)}
                      className={`flex items-center gap-2.5 rounded-[11px] border px-3 py-2 text-left transition-colors ${
                        active
                          ? 'border-white/30 bg-white/[0.1] text-primary'
                          : 'border-white/[0.07] bg-white/[0.03] text-secondary hover:bg-white/[0.07] hover:text-primary'
                      }`}
                    >
                      <span
                        className="size-4 flex-none rounded-full border border-white/20"
                        style={{ background: opt.swatch }}
                      />
                      <span className="type-caption-1 font-medium">{opt.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            {availableLyrics.length > 0 && (
              <div className="flex min-h-0 flex-1 flex-col">
                <div className="flex items-center justify-between">
                  <span className="type-caption-2 font-semibold uppercase tracking-[0.06em] text-tertiary">
                    Lyric Quote {selectedLines.length > 0 ? `(${selectedLines.length}/4)` : ''}
                  </span>
                  {selectedLines.length > 0 && (
                    <button
                      type="button"
                      onClick={() => setSelectedLines([])}
                      className="type-caption-2 text-secondary hover:text-primary"
                    >
                      Clear
                    </button>
                  )}
                </div>
                <div className="mt-2 max-h-[168px] overflow-y-auto rounded-[11px] border border-white/[0.08] bg-white/[0.03] p-1.5">
                  <div className="flex flex-col gap-0.5">
                    {availableLyrics.slice(0, 40).map((line, i) => {
                      const active = selectedLines.includes(line);
                      return (
                        <button
                          key={`${i}-${line}`}
                          type="button"
                          onClick={() => toggleLyricLine(line)}
                          className={`rounded-[7px] px-2.5 py-1.5 text-left type-caption-1 transition-colors ${
                            active
                              ? 'bg-white text-black font-semibold'
                              : 'text-secondary hover:bg-white/[0.07] hover:text-primary'
                          }`}
                        >
                          {line}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>
            )}

            <div className="mt-auto flex flex-col gap-2">
              {statusMsg && (
                <div className="flex items-center gap-1.5 px-1 type-caption-1 text-green">
                  <Check size={13} />
                  <span>{statusMsg}</span>
                </div>
              )}

              <button
                type="button"
                onClick={handleDownloadPng}
                className="inline-flex h-10 w-full items-center justify-center gap-2 rounded-pill bg-white type-callout-emphasized text-black transition-opacity hover:opacity-90"
              >
                <Download size={15} />
                <span>Download PNG</span>
              </button>
              <div className="grid grid-cols-2 gap-2">
                <button
                  type="button"
                  onClick={() => void handleCopyImage()}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-pill bg-white/[0.08] type-caption-1 font-medium text-primary hover:bg-white/[0.14]"
                >
                  <ImageIcon size={14} />
                  <span>Copy Image</span>
                </button>
                <button
                  type="button"
                  onClick={() => void handleCopyLink()}
                  className="inline-flex h-9 items-center justify-center gap-1.5 rounded-pill bg-white/[0.08] type-caption-1 font-medium text-primary hover:bg-white/[0.14]"
                >
                  <Link2 size={14} />
                  <span>Copy Link</span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
