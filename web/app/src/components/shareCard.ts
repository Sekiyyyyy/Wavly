import type { Track } from '@/data/music/types';
import { LOGO_PATHS } from './icons/logoPaths';

/*
 * A song as a picture to share: four styles in three sizes, the same as in the Windows app
 * (`share.rs` on the `native` branch). Everything is measured in the pixels of the picture.
 */

export type CardStyle = 'aura' | 'glass' | 'vinyl' | 'poster';
export type CardFormat = 'card' | 'story' | 'square';

const SIZES: Record<CardFormat, [number, number]> = { card: [1080, 1350], story: [1080, 1920], square: [1080, 1080] };
const PAPER = '#f4f1ea';
const INK = '22, 21, 26';

type Rgb = [number, number, number];
type Ctx = CanvasRenderingContext2D;

/** Everything a card is made of that comes from the cover. */
export interface CardPicture {
  cover: HTMLCanvasElement;
  /** The cover's colours run into each other, and the cover behind frosted glass. */
  mesh: HTMLCanvasElement;
  frost: HTMLCanvasElement;
  /** Paper and ink in the hue of the cover, as `r, g, b`. */
  paper: Rgb;
  ink: Rgb;
  accent: Rgb;
  /** The strongest colours, from light to dark. */
  five: Rgb[];
}

export interface CardContent {
  track: Track;
  lines: string[];
  /** Seconds: where the song is, for the player on the Glass card. */
  position: number;
}

function sheet(width: number, height = width): [HTMLCanvasElement, Ctx] {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  return [canvas, canvas.getContext('2d', { willReadFrequently: true })!];
}

const luma = ([r, g, b]: Rgb) => r * 0.299 + g * 0.587 + b * 0.114;
const css = ([r, g, b]: Rgb, a = 1) => `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${a})`;
const white = (a = 1) => `rgba(255, 255, 255, ${a})`;
const black = (a: number) => `rgba(0, 0, 0, ${a})`;
const ink = (a = 1) => `rgba(${INK}, ${a})`;

function toHsl([r, g, b]: Rgb): Rgb {
  const max = Math.max(r, g, b) / 255;
  const min = Math.min(r, g, b) / 255;
  const l = (max + min) / 2;
  const d = max - min;
  if (d < 1e-6) return [0, 0, l];
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const [x, y, z] = [r / 255, g / 255, b / 255];
  const h = max === x ? (y - z) / d + (y < z ? 6 : 0) : max === y ? (z - x) / d + 2 : (x - y) / d + 4;
  return [h / 6, s, l];
}

function fromHsl(h: number, s: number, l: number): Rgb {
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const part = (at: number) => {
    const t = ((at % 1) + 1) % 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 0.5) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  return [part(h + 1 / 3) * 255, part(h) * 255, part(h - 1 / 3) * 255];
}

/** The strongest colours of a cover, by k-means. An average would be mud. */
export function cardColors(dots: Rgb[]): Pick<CardPicture, 'paper' | 'ink' | 'accent' | 'five'> {
  const far = (a: Rgb, b: Rgb) => (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2;
  const nearest = (d: Rgb, mids: Rgb[]) => mids.reduce((best, m, n) => (far(m, d) < far(mids[best]!, d) ? n : best), 0);
  // Five centres that move to the middle of what is closest to them. They start far apart.
  const mid: Rgb[] = [dots[dots.length >> 1]!];
  while (mid.length < 5) {
    const gap = (d: Rgb) => Math.min(...mid.map((m) => far(m, d)));
    mid.push(dots.reduce((a, b) => (gap(b) > gap(a) ? b : a)));
  }
  const size = [0, 0, 0, 0, 0];
  for (let round = 0; round < 8; round++) {
    const sum = mid.map(() => [0, 0, 0, 0]);
    for (const d of dots) {
      const s = sum[nearest(d, mid)]!;
      for (let i = 0; i < 3; i++) s[i]! += d[i]!;
      s[3]! += 1;
    }
    sum.forEach(([r, g, b, n], i) => {
      if (n) mid[i] = [r! / n, g! / n, b! / n];
      size[i] = n! / dots.length;
    });
  }
  // The hue that strikes: vivid, and not only a speck.
  const strikes = mid.map((m, n) => {
    const [, s, l] = toHsl(m);
    return s * Math.max(0.05, 1 - Math.abs(l - 0.5) * 1.4) * (0.25 + size[n]!);
  });
  const [h, s] = toHsl(mid[strikes.indexOf(Math.max(...strikes))]!);
  const tone = (saturation: number, l: number) => fromHsl(h, s < 0.12 ? 0.03 : saturation, l);
  return {
    paper: tone(0.42, 0.86),
    ink: tone(0.5, 0.13),
    accent: tone(0.62, 0.42),
    five: [...mid].sort((a, b) => luma(b) - luma(a)),
  };
}

/** Blurs a small canvas in place. Safari has no canvas filter, so by hand. */
function blur(ctx: Ctx, size: number, sigma: number): ImageData {
  const image = ctx.getImageData(0, 0, size, size);
  const reach = Math.ceil(sigma * 2.5);
  const weights = Array.from({ length: reach * 2 + 1 }, (_, i) => Math.exp(-((i - reach) ** 2) / (2 * sigma * sigma)));
  const total = weights.reduce((a, b) => a + b);
  const pass = (from: ArrayLike<number>, along: number, across: number) => {
    const out = new Float32Array(from.length);
    for (let line = 0; line < size; line++) {
      for (let at = 0; at < size; at++) {
        for (let c = 0; c < 4; c++) {
          let v = 0;
          for (let k = -reach; k <= reach; k++) {
            v += from[(Math.min(size - 1, Math.max(0, at + k)) * along + line * across) * 4 + c]! * weights[k + reach]!;
          }
          out[(at * along + line * across) * 4 + c] = v / total;
        }
      }
    }
    return out;
  };
  image.data.set(pass(pass(image.data, 1, size), size, 1));
  return image;
}

/** Prepares a cover once, for all cards made of it. Without one the card wears the colours of Wavly. */
export function prepareCard(img: HTMLImageElement | null): CardPicture {
  const [cover, c] = sheet(img ? Math.min(1200, Math.min(img.naturalWidth, img.naturalHeight)) : 640);
  const z = cover.width;
  if (img) {
    // A video has a wide picture. The cards want the middle of it.
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    c.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, z, z);
  } else {
    const brand = c.createLinearGradient(0, 0, z, z);
    brand.addColorStop(0, '#fa2d55');
    brand.addColorStop(1, '#8b5cf6');
    c.fillStyle = brand;
    c.fillRect(0, 0, z, z);
    logo(c, z * 0.35, z / 2, z * 0.3, white());
  }
  const shrink = (size: number): [HTMLCanvasElement, Ctx] => {
    const [small, s] = sheet(size);
    s.imageSmoothingQuality = 'high';
    s.drawImage(cover, 0, 0, size, size);
    return [small, s];
  };

  const [, dotsCtx] = shrink(40);
  const { data } = dotsCtx.getImageData(0, 0, 40, 40);
  const dots = Array.from({ length: 1600 }, (_, i): Rgb => [data[i * 4]!, data[i * 4 + 1]!, data[i * 4 + 2]!]);

  const [frost, frostCtx] = shrink(160);
  frostCtx.putImageData(blur(frostCtx, 160, 5.5), 0, 0);

  // As if the colours were wet: vivid, and dark enough for white words on any cover.
  const [mesh, meshCtx] = shrink(48);
  const soft = blur(meshCtx, 48, 7.5);
  let mean = 0;
  for (let i = 0; i < soft.data.length; i += 4) mean += luma([soft.data[i]!, soft.data[i + 1]!, soft.data[i + 2]!]) / 255 / 2304;
  const k = Math.min(2.2, Math.min(0.34, Math.max(0.2, mean)) / Math.max(mean, 0.02));
  for (let i = 0; i < soft.data.length; i += 4) {
    const l = luma([soft.data[i]!, soft.data[i + 1]!, soft.data[i + 2]!]);
    for (let n = 0; n < 3; n++) soft.data[i + n] = Math.min(158, Math.max(0, (l + (soft.data[i + n]! - l) * 1.7) * k));
  }
  meshCtx.putImageData(soft, 0, 0);
  return { cover, mesh, frost, ...cardColors(dots) };
}

let recordSheet: HTMLCanvasElement | null = null;
/** A record from above, in the light of a window. Its label is drawn over the middle. */
function record(): HTMLCanvasElement {
  if (recordSheet) return recordSheet;
  const n = 900;
  const [canvas, ctx] = sheet(n);
  const image = ctx.createImageData(n, n);
  for (let y = 0; y < n; y++) {
    for (let x = 0; x < n; x++) {
      const dx = ((x + 0.5) / n) * 2 - 1;
      const dy = ((y + 0.5) / n) * 2 - 1;
      const r = Math.hypot(dx, dy);
      if (r > 1.003) continue;
      const wave = Math.sin(r * 640);
      const groove = r >= 0.38 && r < 0.965 ? wave * 0.012 - ([0.52, 0.66, 0.81].some((g) => Math.abs(r - g) < 0.0035) ? 0.035 : 0) : 0;
      // Grooves mirror a lamp as two fans of light.
      const turn = Math.atan2(dy, dx) + 0.72;
      const fans = Math.abs(Math.cos(turn)) ** 26 * 0.26 + Math.abs(Math.cos(turn + 0.5)) ** 60 * 0.1;
      const c = (0.062 + groove + (r > 0.36 ? fans * (0.75 + wave * 0.25) : 0) + (r > 0.975 ? 0.07 : 0)) * 255;
      image.data.set([c, c, c * 1.04, Math.min(1, Math.max(0, (1 - r) * n * 0.5)) * 255], (y * n + x) * 4);
    }
  }
  ctx.putImageData(image, 0, 0);
  return (recordSheet = canvas);
}

let grainSheet: HTMLCanvasElement | null = null;
/** Film grain. Without it a soft gradient looks like plastic. */
function grain(ctx: Ctx, w: number, h: number, strength: number): void {
  if (!grainSheet) {
    const [canvas, g] = sheet(256);
    const image = g.createImageData(256, 256);
    for (let i = 0; i < image.data.length; i += 4) {
      const c = Math.random() < 0.5 ? 0 : 255;
      image.data.set([c, c, c, Math.random() * 255], i);
    }
    g.putImageData(image, 0, 0);
    grainSheet = canvas;
  }
  ctx.save();
  ctx.globalAlpha = strength;
  ctx.fillStyle = ctx.createPattern(grainSheet, 'repeat')!;
  ctx.fillRect(0, 0, w, h);
  ctx.restore();
}

// ----- drawing -----

function rounded(ctx: Ctx, x: number, y: number, w: number, h: number, r: number): void {
  const k = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + k, y);
  ctx.arcTo(x + w, y, x + w, y + h, k);
  ctx.arcTo(x + w, y + h, x, y + h, k);
  ctx.arcTo(x, y + h, x, y, k);
  ctx.arcTo(x, y, x + w, y, k);
  ctx.closePath();
}

/** Fills the rectangle with the middle of a square picture. */
function fit(ctx: Ctx, img: HTMLCanvasElement, x: number, y: number, w: number, h: number): void {
  const side = img.width / Math.max(w, h);
  ctx.drawImage(img, (img.width - w * side) / 2, (img.height - h * side) / 2, w * side, h * side, x, y, w, h);
}

function picture(ctx: Ctx, img: HTMLCanvasElement, x: number, y: number, z: number, r: number, shadow?: [number, number, number, string]): void {
  if (shadow) {
    ctx.save();
    [ctx.shadowOffsetX, ctx.shadowOffsetY, ctx.shadowBlur, ctx.shadowColor] = shadow;
    rounded(ctx, x, y, z, z, r);
    ctx.fillStyle = '#000';
    ctx.fill();
    ctx.restore();
  }
  ctx.save();
  rounded(ctx, x, y, z, z, r);
  ctx.clip();
  ctx.drawImage(img, x, y, z, z);
  ctx.restore();
}

function outline(ctx: Ctx, x: number, y: number, w: number, h: number, r: number, width: number, color: string): void {
  rounded(ctx, x + width / 2, y + width / 2, w - width, h - width, r - width / 2);
  ctx.lineWidth = width;
  ctx.strokeStyle = color;
  ctx.stroke();
}

function shade(ctx: Ctx, w: number, h: number, stops: string[], x1 = 0): void {
  const g = ctx.createLinearGradient(0, 0, x1, h);
  stops.forEach((c, i) => g.addColorStop(i / (stops.length - 1), c));
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, w, h);
}

function logo(ctx: Ctx, x: number, mid: number, width: number, color: string): void {
  const k = width / 264;
  ctx.save();
  ctx.translate(x, mid - 86 * k);
  ctx.scale(k, k);
  ctx.fillStyle = color;
  for (const path of LOGO_PATHS) ctx.fill(new Path2D(path));
  ctx.restore();
}

type Weight = 500 | 600 | 800;
interface Block {
  rows: string[];
  size: number;
  weight: Weight;
  width: number;
  height: number;
}
const LEADING = 1.26;

function font(ctx: Ctx, size: number, weight: Weight): void {
  ctx.font = `${weight} ${size}px ${weight === 800 ? '"Plus Jakarta Sans", ' : ''}"DM Sans", system-ui, sans-serif`;
  // Big titles are set tight.
  ctx.letterSpacing = weight === 800 ? `${-0.028 * size}px` : '0px';
}

/** Breaks words into at most `most` rows of `width`, and measures them. */
function set(ctx: Ctx, s: string, size: number, weight: Weight, width: number, most = 1): Block {
  font(ctx, size, weight);
  const wide = (row: string) => ctx.measureText(row).width;
  const rows: string[] = [];
  for (const word of s.trim().split(/\s+/)) {
    const last = rows[rows.length - 1];
    if (last !== undefined && (rows.length === most || wide(`${last} ${word}`) <= width)) rows[rows.length - 1] = `${last} ${word}`;
    else rows.push(word);
  }
  const cut = rows.map((row) => {
    if (wide(row) <= width) return row;
    let end = row.length;
    while (end > 1 && wide(`${row.slice(0, end).trimEnd()}…`) > width) end--;
    return `${row.slice(0, end).trimEnd()}…`;
  });
  return { rows: cut, size, weight, width: Math.max(...cut.map(wide)), height: cut.length * size * LEADING };
}

function put(ctx: Ctx, block: Block, x: number, y: number, color: string, align: CanvasTextAlign = 'left'): void {
  font(ctx, block.size, block.weight);
  ctx.fillStyle = color;
  ctx.textAlign = align;
  ctx.textBaseline = 'middle';
  block.rows.forEach((row, i) => ctx.fillText(row, x, y + (i + 0.5) * block.size * LEADING));
  ctx.textAlign = 'left';
}

/** The logo and the name, `right` being their right edge. Returns how wide they are. */
function mark(ctx: Ctx, right: number, mid: number, size: number, color: string): number {
  const name = set(ctx, 'Wavly', size * 0.62, 800, 300);
  const width = size * 1.12 + name.width;
  logo(ctx, right - width, mid, size * 0.98, color);
  put(ctx, name, right - name.width, mid - name.height / 2, color);
  return width;
}
function markWidth(ctx: Ctx, size: number): number {
  return size * 1.12 + set(ctx, 'Wavly', size * 0.62, 800, 300).width;
}

/** The chosen lines, as large as they fit. */
function verse(ctx: Ctx, lines: string[], largest: number, width: number, room: number) {
  for (let size = largest; ; size *= 0.93) {
    const blocks = lines.map((line) => set(ctx, line, size, 800, width, 3));
    const gap = size * 0.34;
    const height = blocks.reduce((sum, b) => sum + b.height + gap, -gap);
    if (height <= room || size < 34) return { blocks, gap, height };
  }
}
function putVerse(ctx: Ctx, { blocks, gap }: ReturnType<typeof verse>, x: number, y: number, color: string): void {
  let at = y;
  for (const b of blocks) {
    put(ctx, b, x, at, color);
    at += b.height + gap;
  }
}

/** A title for the middle of a card: two rows of about the same width look better than a long one and a word. */
function balanced(ctx: Ctx, s: string, size: number, width: number): Block {
  const words = s.trim().split(/\s+/);
  font(ctx, size, 800);
  if (ctx.measureText(s).width <= width || words.length < 2) return set(ctx, s, size, 800, width);
  let best = 1;
  let least = Infinity;
  for (let n = 1; n < words.length; n++) {
    const widest = Math.max(ctx.measureText(words.slice(0, n).join(' ')).width, ctx.measureText(words.slice(n).join(' ')).width);
    if (widest < least) [best, least] = [n, widest];
  }
  const parts = [words.slice(0, best), words.slice(best)].map((part) => set(ctx, part.join(' '), size, 800, width));
  return { ...parts[0]!, rows: parts.flatMap((p) => p.rows), height: 2 * size * LEADING };
}

export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

// ----- the four cards -----

interface Card extends CardContent {
  ctx: Ctx;
  w: number;
  h: number;
  p: CardPicture;
  format: CardFormat;
  title: string;
  artist: string;
  album: string;
  length: string;
  /** One of three: for the card, the story, the square. */
  by: (card: number, story: number, square: number) => number;
}

/** The cover in a room lit by its own colours. */
function aura({ ctx, w, h, p, lines, title, artist, by }: Card): void {
  fit(ctx, p.mesh, 0, 0, w, h);
  shade(ctx, w, h, [black(0), black(0.42)]);
  grain(ctx, w, h, 0.075);
  const bottom = by(70, 210, 62);
  if (lines.length === 0) {
    const z = by(780, 850, 590);
    const name = balanced(ctx, title, by(66, 74, 54), w - 150);
    const who = set(ctx, artist, by(34, 38, 30), 500, w - 200);
    const gap = by(58, 70, 44);
    const y = Math.max(56, (h - bottom - 40 - (z + gap + name.height + 14 + who.height)) / 2);
    const x = (w - z) / 2;
    picture(ctx, p.cover, x, y, z, 44, [0, 44, 90, black(0.5)]);
    outline(ctx, x, y, z, z, 44, 2, white(0.16));
    put(ctx, name, w / 2, y + z + gap, white(), 'center');
    put(ctx, who, w / 2, y + z + gap + name.height + 14, white(0.72), 'center');
    mark(ctx, (w + markWidth(ctx, 44)) / 2, h - bottom, 44, white(0.85));
    return;
  }
  const pad = 84;
  const z = 132;
  const foot = h - bottom - z - 64;
  const top = by(110, 260, 80);
  const words = verse(ctx, lines, by(88, 96, 72), w - pad * 2, foot - top - 60);
  putVerse(ctx, words, pad, top + (foot - top - 60 - words.height) / 2, white());
  picture(ctx, p.cover, pad, foot, z, 26);
  const name = set(ctx, title, 38, 800, w - pad * 2 - z - 30);
  put(ctx, name, pad + z + 30, foot + z / 2 - name.height - 1, white());
  put(ctx, set(ctx, artist, 30, 500, w - pad * 2 - z - 30), pad + z + 30, foot + z / 2 + 5, white(0.7));
  mark(ctx, w - pad, h - bottom, 44, white(0.85));
}

/** The cover as far as it goes, and a player of frosted glass over it. */
function glass({ ctx, w, h, p, lines, title, artist, length, position, track, by }: Card): void {
  const quote = lines.length > 0;
  fit(ctx, quote ? p.frost : p.cover, 0, 0, w, h);
  shade(ctx, w, h, [black(quote ? 0.2 : 0.1), black(0.36)]);
  grain(ctx, w, h, 0.05);
  const pane = (x: number, y: number, pw: number, ph: number, r: number) => {
    ctx.save();
    ctx.shadowOffsetY = 26;
    ctx.shadowBlur = 56;
    ctx.shadowColor = black(0.36);
    rounded(ctx, x, y, pw, ph, r);
    ctx.fillStyle = '#000';
    ctx.fill();
    ctx.restore();
    ctx.save();
    rounded(ctx, x, y, pw, ph, r);
    ctx.clip();
    // The part of the cover behind the pane, out of focus.
    fit(ctx, p.frost, 0, 0, w, h);
    const sheen = ctx.createLinearGradient(0, y, 0, y + ph);
    sheen.addColorStop(0, white(0.2));
    sheen.addColorStop(1, black(0.3));
    ctx.fillStyle = sheen;
    ctx.fillRect(x, y, pw, ph);
    ctx.fillStyle = black(0.2);
    ctx.fillRect(x, y, pw, ph);
    ctx.restore();
    outline(ctx, x, y, pw, ph, r, 2.5, white(0.3));
  };
  const side = by(56, 60, 48);
  const low = by(56, 240, 48);
  const pw = w - side * 2;
  const inner = 50;
  const x = side + inner;
  const wide = pw - inner * 2;
  if (quote) {
    const words = verse(ctx, lines, by(74, 80, 62), wide, h - low * 2 - 330);
    const ph = words.height + 270;
    const y = (h - ph) / 2;
    pane(side, y, pw, ph, 60);
    putVerse(ctx, words, x, y + 58, white());
    const z = 104;
    const foot = y + ph - inner - z;
    picture(ctx, p.cover, x, foot, z, 22);
    const names = wide - z - 26 - mark(ctx, x + wide, foot + z / 2, 40, white(0.9)) - 30;
    const name = set(ctx, title, 34, 800, names);
    put(ctx, name, x + z + 26, foot + z / 2 - name.height, white());
    put(ctx, set(ctx, artist, 27, 500, names), x + z + 26, foot + z / 2 + 5, white(0.72));
    return;
  }
  const name = set(ctx, title, by(56, 60, 50), 800, wide, 2);
  const who = set(ctx, artist, 33, 500, wide);
  const ph = 46 + name.height + 8 + who.height + 40 + 8 + 14 + 32 + 20 + 66 + 40;
  let at = h - low - ph;
  pane(side, at, pw, ph, 60);
  at += 46;
  put(ctx, name, x, at, white());
  at += name.height + 8;
  put(ctx, who, x, at, white(0.74));
  at += who.height + 40;
  const total = track.durationSec ?? 0;
  const part = total > 0 ? Math.min(1, position / total) : 0;
  rounded(ctx, x, at, wide, 8, 4);
  ctx.fillStyle = white(0.28);
  ctx.fill();
  rounded(ctx, x, at, Math.max(8, wide * part), 8, 4);
  ctx.fillStyle = white();
  ctx.fill();
  at += 22;
  put(ctx, set(ctx, clock(position), 25, 600, 200), x, at, white(0.72));
  if (length) put(ctx, set(ctx, length, 25, 600, 200), x + wide, at, white(0.72), 'right');
  at += 85;
  const arrow = (mid: number, size: number, way: 1 | -1) => {
    ctx.beginPath();
    ctx.moveTo(mid - way * size * 0.42, at - size / 2);
    ctx.lineTo(mid + way * size * 0.42, at);
    ctx.lineTo(mid - way * size * 0.42, at + size / 2);
    ctx.closePath();
    ctx.lineJoin = 'round';
    ctx.lineWidth = 5;
    ctx.strokeStyle = ctx.fillStyle = white();
    ctx.stroke();
    ctx.fill();
  };
  arrow(w / 2, 42, 1);
  for (const way of [-1, 1] as const) for (const step of [-11, 11]) arrow(w / 2 + way * 132 + step, 25, way);
  pane(side, low, markWidth(ctx, 40) + 56, 72, 36);
  mark(ctx, side + 28 + markWidth(ctx, 40), low + 36, 40, white());
}

/** A record on its way out of the sleeve, on paper in the hue of the cover. */
function vinyl({ ctx, w, h, p, lines, title, artist, album, length, format, by }: Card): void {
  const light = p.paper.map((c, i) => c + ([255, 253, 246][i]! - c) * 0.35) as Rgb;
  shade(ctx, w, h, [css(light), css(p.paper)], w * 0.35);
  grain(ctx, w, h, 0.085);
  const pad = 84;
  const quote = lines.length > 0;
  const z = quote ? by(400, 520, 330) : by(650, 660, 480);
  const name = set(ctx, title, by(82, 96, 62), 800, w - pad * 2, 2);
  const foot = h - by(78, 210, 66);
  const y = quote || format === 'square' ? by(84, 230, 66) : Math.max(70, (foot - 60 - (z + 64 + name.height + 62)) / 2);
  // The record lies under the sleeve, and both throw a shadow to the lower right.
  const r = z * 0.94;
  const cx = pad + z - r * 0.53 + r / 2;
  const cy = y + z / 2;
  ctx.save();
  [ctx.shadowOffsetX, ctx.shadowOffsetY, ctx.shadowBlur, ctx.shadowColor] = [14, 26, 34, css(p.ink, 0.4)];
  ctx.drawImage(record(), cx - r / 2, cy - r / 2, r, r);
  ctx.restore();
  const label = r * 0.35;
  picture(ctx, p.cover, cx - label / 2, cy - label / 2, label, label / 2);
  outline(ctx, cx - label / 2, cy - label / 2, label, label, label / 2, 3, black(0.35));
  ctx.beginPath();
  ctx.arc(cx, cy, r * 0.016, 0, Math.PI * 2);
  ctx.fillStyle = css(p.paper);
  ctx.fill();
  picture(ctx, p.cover, pad, y, z, 6, [10, 26, 46, css(p.ink, 0.5)]);
  // A sleeve is open on the side of the record: its edge is a thin shade.
  const edge = ctx.createLinearGradient(pad + z - 16, 0, pad + z, 0);
  edge.addColorStop(0, black(0));
  edge.addColorStop(1, black(0.28));
  ctx.fillStyle = edge;
  ctx.fillRect(pad + z - 16, y, 16, z);
  outline(ctx, pad, y, z, z, 6, 1.5, white(0.22));
  if (quote) {
    const from = y + z + by(56, 80, 44);
    putVerse(ctx, verse(ctx, lines, by(92, 100, 64), w - pad * 2, foot - 92 - from), pad, from, css(p.ink));
  } else {
    const at = y + z + by(64, 72, 40);
    put(ctx, name, pad - 3, at, css(p.ink));
    put(ctx, set(ctx, artist, by(38, 42, 32), 600, w - pad * 2), pad, at + name.height + 12, css(p.accent));
  }
  ctx.fillStyle = css(p.ink, 0.22);
  ctx.fillRect(pad, foot - 40, w - pad * 2, 2.5);
  const m = mark(ctx, w - pad, foot + 8, 42, css(p.ink));
  const about = quote ? `${title} — ${artist}` : [album, length].filter(Boolean).join('  ·  ');
  const info = set(ctx, about, 28, 600, w - pad * 2 - m - 40);
  put(ctx, info, pad, foot + 8 - info.height / 2, css(p.ink, 0.72));
}

/** A print for the wall, with the colours of the cover as a strip. */
function poster({ ctx, w, h, p, lines, title, artist, album, length, format, by }: Card): void {
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, w, h);
  grain(ctx, w, h, 0.07);
  const pad = 78;
  const wide = w - pad * 2;
  const top = by(78, 220, 72);
  const foot = h - by(74, 220, 66);
  const strip = (x: number, y: number, sw: number, sh: number, down: boolean) =>
    p.five.forEach((c, n) => {
      ctx.fillStyle = css(c);
      if (down) ctx.fillRect(x, y + (sh / 5) * n, sw, sh / 5 + 1);
      else ctx.fillRect(x + (sw / 5) * n, y, sw / 5 + 1, sh);
    });
  if (lines.length > 0) {
    const z = by(250, 300, 210);
    ctx.drawImage(p.cover, pad, top, z, z);
    strip(pad + z + 16, top, 46, z, true);
    put(ctx, set(ctx, title, 40, 800, wide - z - 100, 2), pad + z + 96, top - 4, ink());
    const who = set(ctx, artist, 29, 500, wide - z - 100);
    put(ctx, who, pad + z + 96, top + z - who.height, ink(0.6));
    const from = top + z + 70;
    const words = verse(ctx, lines, by(94, 108, 74), wide, foot - 96 - from);
    putVerse(ctx, words, pad - 3, from + (foot - 96 - from - words.height) / 2, ink());
  } else {
    const square = format === 'square';
    const z = square ? 610 : wide;
    ctx.drawImage(p.cover, pad, top, z, z);
    if (square) strip(pad + z + 18, top, wide - z - 18, z, true);
    else strip(pad, top + z + 16, wide, by(30, 46, 0), false);
    const y = top + z + by(72, 118, 34);
    const name = set(ctx, title, by(62, 104, 58), 800, wide, format === 'story' ? 3 : 1);
    put(ctx, name, pad - 3, y, ink());
    put(ctx, set(ctx, artist, by(37, 46, 34), 500, wide), pad, y + name.height + by(2, 16, 2), ink(0.66));
  }
  ctx.fillStyle = ink();
  ctx.fillRect(pad, foot - 42, wide, 3);
  const m = mark(ctx, w - pad, foot + 6, 42, ink());
  let x = pad;
  if (album) {
    const from = set(ctx, album, 26, 600, wide - m - 200);
    put(ctx, from, x, foot + 6 - from.height / 2, ink());
    x += from.width + 28;
  }
  if (length) {
    const time = set(ctx, length, 26, 600, 160);
    put(ctx, time, x, foot + 6 - time.height / 2, ink(0.5));
  }
}

const CARDS: Record<CardStyle, (card: Card) => void> = { aura, glass, vinyl, poster };

export function drawCard(canvas: HTMLCanvasElement, content: CardContent, p: CardPicture, style: CardStyle, format: CardFormat): void {
  const [w, h] = SIZES[format];
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.imageSmoothingQuality = 'high';
  const { track } = content;
  CARDS[style]({
    ...content,
    ctx,
    w,
    h,
    p,
    format,
    title: track.title,
    artist: track.artists.map((a) => a.name).join(', ') || 'Unknown Artist',
    album: track.album?.name ?? '',
    length: track.durationSec ? clock(track.durationSec) : '',
    by: (card, story, square) => (format === 'card' ? card : format === 'story' ? story : square),
  });
}
