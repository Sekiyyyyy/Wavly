import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { meshPalette, type Rgb } from '@/lib/meshPalette';

/*
 * The 2D fallback's banding is broken up by a subtle film of grain (bg-grain).
 * The WebGL fluid wave shader applies per-frame triangular dithering directly.
 */
const backdrop =
  'absolute inset-0 -z-1 overflow-hidden bg-[#0c0a14] data-fallback:after:absolute data-fallback:after:inset-0 data-fallback:after:bg-grain data-fallback:after:opacity-6';

const FRAME_MS = 1000 / 30;
const FADE_MS = 1200;

/** 5-colour liquid wave palette: [deepShadow, mid1, mid2, accent1, accent2]. */
type WavePalette = [Rgb, Rgb, Rgb, Rgb, Rgb];

/** Fallback Obsidian & Sonic palette before artwork colors load. */
const FALLBACK_PALETTE: WavePalette = [
  [12, 11, 20],
  [36, 20, 56],
  [22, 34, 62],
  [148, 38, 86],
  [84, 52, 168],
];

const reducedMotion = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
function useReducedMotion(): boolean {
  return useSyncExternalStore(
    (onChange) => {
      reducedMotion?.addEventListener('change', onChange);
      return () => reducedMotion?.removeEventListener('change', onChange);
    },
    () => reducedMotion?.matches ?? false,
  );
}

function luma([r, g, b]: Rgb): number {
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function chroma([r, g, b]: Rgb): number {
  return Math.max(r, g, b) - Math.min(r, g, b);
}

function colorDist(a: Rgb, b: Rgb): number {
  const dr = a[0] - b[0];
  const dg = a[1] - b[1];
  const db = a[2] - b[2];
  return Math.sqrt(dr * dr * 0.3 + dg * dg * 0.59 + db * db * 0.11);
}

function clampByte(n: number): number {
  return Math.round(Math.min(255, Math.max(0, n)));
}

/** Boosts saturation & bounds luminance so silk wave crests glow clearly without washing out white lyrics. */
function tuneColor([r, g, b]: Rgb, satBoost: number, minLuma: number, maxLuma: number): Rgb {
  const gVal = luma([r, g, b]);
  let sr = gVal + (r - gVal) * satBoost;
  let sg = gVal + (g - gVal) * satBoost;
  let sb = gVal + (b - gVal) * satBoost;
  const curLuma = Math.max(1, luma([sr, sg, sb]));
  let scale = 1;
  if (curLuma < minLuma) scale = minLuma / curLuma;
  else if (curLuma > maxLuma) scale = maxLuma / curLuma;
  return [clampByte(sr * scale), clampByte(sg * scale), clampByte(sb * scale)];
}

/**
 * Distills the 16 artwork cells into 5 distinct, well-separated liquid wave colours
 * so waves visibly roll and contrast against each other instead of averaging into flat mud.
 */
function extractWavePalette(cells: Rgb[]): WavePalette {
  if (!cells.length) return FALLBACK_PALETTE;

  // 1. Deep shadow anchor (darkest cell, pushed deeper for rich velvet contrast)
  const sortedByLuma = [...cells].sort((a, b) => luma(a) - luma(b));
  const darkest = sortedByLuma[0]!;
  const deep: Rgb = [
    clampByte(darkest[0] * 0.42),
    clampByte(darkest[1] * 0.42),
    clampByte(darkest[2] * 0.48),
  ];

  // 2. Primary vibrant accent (highest chroma cell)
  const byChroma = [...cells].sort((a, b) => chroma(b) * 1.4 + luma(b) * 0.35 - (chroma(a) * 1.4 + luma(a) * 0.35));
  const rawAccent1 = byChroma[0]!;
  const accent1 = tuneColor(rawAccent1, 1.38, 52, 138);

  // 3. Contrasting secondary accent (far in hue/colour distance from accent1 + chromatic)
  const rawAccent2 = [...cells].sort(
    (a, b) =>
      colorDist(b, rawAccent1) * 1.45 + chroma(b) * 0.9 - (colorDist(a, rawAccent1) * 1.45 + chroma(a) * 0.9),
  )[0]!;
  // If cover is almost monochrome, gently rotate secondary accent slightly cooler/warmer so waves still breathe.
  const accent2Base: Rgb =
    colorDist(rawAccent2, rawAccent1) < 24
      ? [clampByte(rawAccent1[2] * 0.92 + 12), clampByte(rawAccent1[0] * 0.85 + 10), clampByte(rawAccent1[1] * 1.05 + 22)]
      : rawAccent2;
  const accent2 = tuneColor(accent2Base, 1.32, 48, 128);

  // 4. Two rich mid-tone swells anchoring the body of the wave field
  const midSource1 = sortedByLuma[Math.floor(sortedByLuma.length * 0.4)]!;
  const midSource2 = sortedByLuma[Math.floor(sortedByLuma.length * 0.72)]!;
  const mid1 = tuneColor(midSource1, 1.18, 28, 86);
  const mid2 = tuneColor(midSource2, 1.24, 38, 102);

  return [deep, mid1, mid2, accent1, accent2];
}

function mixPalette(from: WavePalette, to: WavePalette, k: number): WavePalette {
  return to.map((c, i) => [
    from[i]![0] + (c[0] - from[i]![0]) * k,
    from[i]![1] + (c[1] - from[i]![1]) * k,
    from[i]![2] + (c[2] - from[i]![2]) * k,
  ]) as WavePalette;
}

interface Renderer {
  draw: (palette: WavePalette, seconds: number) => void;
  dispose: () => void;
}

const VERTEX = `attribute vec2 p; void main() { gl_Position = vec4(p, 0.0, 1.0); }`;

/*
 * Living domain-warped liquid wave shader:
 * Two-pass coordinate warping produces organically rolling, folding colour swells
 * driven by the album cover's 5-colour palette, with linear-light blending and
 * per-frame triangular dithering for band-free dark velvet gradients.
 */
const FRAGMENT = `
precision highp float;
uniform vec2 uRes;
uniform float uTime;
uniform float uFrame;
uniform vec3 uC0;
uniform vec3 uC1;
uniform vec3 uC2;
uniform vec3 uC3;
uniform vec3 uC4;

float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * 0.1031 + uFrame * 0.0137);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}

vec3 toLinear(vec3 c) {
  return pow(max(c, 0.0), vec3(2.2));
}

vec2 fluidWarp(vec2 p, float t) {
  vec2 w = p;
  // Primary diagonal travelling wave swells
  w.x += 0.44 * sin(w.y * 1.55 + t * 0.56) + 0.24 * cos(w.y * 2.85 - t * 0.41);
  w.y += 0.44 * cos(w.x * 1.48 - t * 0.49) + 0.24 * sin(w.x * 2.65 + t * 0.36);
  // Secondary silk fold
  vec2 w2 = w;
  w.x += 0.30 * sin(w2.y * 2.35 - w2.x * 1.15 + t * 0.68);
  w.y += 0.30 * cos(w2.x * 2.20 + w2.y * 1.25 - t * 0.61);
  return w;
}

void main() {
  vec2 uv = gl_FragCoord.xy / uRes;
  vec2 p = (gl_FragCoord.xy - 0.5 * uRes) / min(uRes.x, uRes.y);
  p *= 1.32;

  float t = uTime;
  vec2 q = fluidWarp(p, t);
  vec2 drift = vec2(0.38 * sin(t * 0.24), 0.38 * cos(t * 0.20));
  vec2 r = fluidWarp(q * 0.78 + drift, t * 0.84 + 4.1);

  // Rolling organic wave fields with clear spatial separation
  float waveA = 0.5 + 0.5 * sin(q.x * 1.50 + q.y * 1.08 + t * 0.48);
  float waveB = 0.5 + 0.5 * cos(r.x * 1.82 - r.y * 1.42 - t * 0.42);
  float waveC = 0.5 + 0.5 * sin((q.x - r.y) * 2.10 + t * 0.58);

  // Flowing colour crests & luminous ribbon highlight
  float crest1 = smoothstep(0.24, 0.88, waveA * 0.62 + waveC * 0.38);
  float crest2 = smoothstep(0.28, 0.90, waveB * 0.66 + (1.0 - waveA) * 0.34);
  float ribbon = pow(smoothstep(0.42, 0.95, 0.5 + 0.5 * sin(q.x * 2.35 + r.y * 1.95 + t * 0.64)), 1.55);

  vec3 c0 = toLinear(uC0);
  vec3 c1 = toLinear(uC1);
  vec3 c2 = toLinear(uC2);
  vec3 c3 = toLinear(uC3);
  vec3 c4 = toLinear(uC4);

  vec3 col = c0;
  col = mix(col, c1, smoothstep(0.14, 0.86, waveA));
  col = mix(col, c2, smoothstep(0.18, 0.88, waveB) * 0.86);
  col = mix(col, c3, crest1 * 0.82);
  col = mix(col, c4, crest2 * 0.74);

  // Subtle luminous silk sheen along moving wave crests
  vec3 sheen = mix(c3, c4, waveC) * 1.38;
  col = mix(col, sheen, ribbon * 0.30);

  // Gentle vignette keeping lyrics & controls crisp
  vec2 v = uv - 0.5;
  float vig = 1.0 - dot(v, v) * 0.54;
  col *= clamp(vig, 0.60, 1.04);

  vec3 outCol = pow(max(col, 0.0), vec3(1.0 / 2.2));
  outCol += (hash(gl_FragCoord.xy) + hash(gl_FragCoord.yx + 17.0) - 1.0) / 255.0;
  gl_FragColor = vec4(clamp(outCol, 0.0, 1.0), 1.0);
}`;

function webglRenderer(canvas: HTMLCanvasElement): Renderer | null {
  const gl = canvas.getContext('webgl', { alpha: false, antialias: false, depth: false, powerPreference: 'low-power' });
  if (!gl) return null;
  const shader = (type: number, source: string) => {
    const s = gl.createShader(type)!;
    gl.shaderSource(s, source);
    gl.compileShader(s);
    return gl.getShaderParameter(s, gl.COMPILE_STATUS) ? s : null;
  };
  const vertex = shader(gl.VERTEX_SHADER, VERTEX);
  const fragment = shader(gl.FRAGMENT_SHADER, FRAGMENT);
  if (!vertex || !fragment) return null;
  const program = gl.createProgram()!;
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);

  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const position = gl.getAttribLocation(program, 'p');
  gl.enableVertexAttribArray(position);
  gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);

  const at = (name: string) => gl.getUniformLocation(program, name);
  const uRes = at('uRes');
  const uTime = at('uTime');
  const uFrame = at('uFrame');
  const uCols = [at('uC0'), at('uC1'), at('uC2'), at('uC3'), at('uC4')];
  let frame = 0;

  return {
    draw(palette, seconds) {
      // 0.42x CSS pixels: identical smooth silk wave quality with ~30% less GPU/VRAM usage.
      const width = Math.max(1, Math.round(canvas.clientWidth * 0.42));
      const height = Math.max(1, Math.round(canvas.clientHeight * 0.42));
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      gl.viewport(0, 0, width, height);
      gl.uniform2f(uRes, width, height);
      gl.uniform1f(uTime, seconds);
      gl.uniform1f(uFrame, (frame = (frame + 1) % 1024));
      for (let i = 0; i < 5; i++) {
        const [r, g, b] = palette[i]!;
        gl.uniform3f(uCols[i]!, r / 255, g / 255, b / 255);
      }
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    dispose() {
      gl.deleteBuffer(buffer);
      gl.deleteProgram(program);
      gl.deleteShader(vertex);
      gl.deleteShader(fragment);
      // Immediately release WebGL VRAM/context when exiting Full-Screen Player.
      gl.getExtension('WEBGL_lose_context')?.loseContext();
    },
  };
}

/** 2D canvas fallback if WebGL is unavailable. */
const SMALL_WIDTH = 96;
const SMALL_HEIGHT = 60;
const css = ([r, g, b]: Rgb, a: number) => `rgb(${r | 0} ${g | 0} ${b | 0} / ${a})`;

function canvasRenderer(canvas: HTMLCanvasElement): Renderer | null {
  const context = canvas.getContext('2d', { alpha: false });
  if (!context) return null;
  canvas.width = SMALL_WIDTH;
  canvas.height = SMALL_HEIGHT;
  return {
    draw(palette, seconds) {
      context.fillStyle = css(palette[0], 1);
      context.fillRect(0, 0, SMALL_WIDTH, SMALL_HEIGHT);
      const side = Math.max(SMALL_WIDTH, SMALL_HEIGHT);
      const orbs: [number, number, number, Rgb][] = [
        [0.5 + 0.34 * Math.sin(seconds * 0.55), 0.45 + 0.28 * Math.cos(seconds * 0.42), 0.72, palette[1]],
        [0.48 + 0.36 * Math.cos(seconds * 0.47 + 1.8), 0.52 + 0.30 * Math.sin(seconds * 0.51), 0.68, palette[2]],
        [0.5 + 0.38 * Math.sin(seconds * 0.62 + 3.2), 0.5 + 0.32 * Math.cos(seconds * 0.58 + 1.1), 0.62, palette[3]],
        [0.5 + 0.35 * Math.cos(seconds * 0.53 + 4.7), 0.48 + 0.34 * Math.sin(seconds * 0.46 + 2.5), 0.58, palette[4]],
      ];
      for (const [ox, oy, rad, color] of orbs) {
        const g = context.createRadialGradient(ox * SMALL_WIDTH, oy * SMALL_HEIGHT, 0, ox * SMALL_WIDTH, oy * SMALL_HEIGHT, rad * side);
        g.addColorStop(0, css(color, 0.85));
        g.addColorStop(0.55, css(color, 0.32));
        g.addColorStop(1, css(color, 0));
        context.fillStyle = g;
        context.fillRect(0, 0, SMALL_WIDTH, SMALL_HEIGHT);
      }
    },
    dispose() {},
  };
}

/**
 * Full-screen cinema backdrop: a living, domain-warped liquid wave field driven
 * by the current track's artwork palette. Flows vibrantly while playing and gently
 * breathes when paused (unless prefers-reduced-motion is enabled).
 */
export function MeshBackdrop({ artworkUrl, playing }: { artworkUrl: string | null; playing: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const still = useReducedMotion();
  const [generation, setGeneration] = useState(0);
  const [fallback, setFallback] = useState(false);

  const state = useRef({
    from: FALLBACK_PALETTE,
    to: FALLBACK_PALETTE,
    fadeStart: -Infinity,
    seconds: 2.5,
    speed: playing ? 1.0 : 0.36,
    targetSpeed: playing ? 1.0 : 0.36,
    wake: () => {},
  });

  useEffect(() => {
    state.current.targetSpeed = playing ? 1.0 : 0.36;
    state.current.wake();
  }, [playing]);

  useEffect(() => {
    if (!artworkUrl) return;
    let live = true;
    meshPalette(artworkUrl)
      .then((cells) => {
        if (!live) return;
        const nextPalette = extractWavePalette(cells);
        const s = state.current;
        const now = performance.now();
        s.from =
          s.fadeStart === -Infinity
            ? nextPalette
            : mixPalette(s.from, s.to, Math.min(1, (now - s.fadeStart) / FADE_MS));
        s.to = nextPalette;
        s.fadeStart = now;
        s.wake();
      })
      .catch(() => {
        // Keep current colours if artwork cannot be read.
      });
    return () => {
      live = false;
    };
  }, [artworkUrl]);

  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const renderer = fallback ? canvasRenderer(el) : webglRenderer(el);
    if (!renderer) {
      if (!fallback) setFallback(true);
      return;
    }

    const s = state.current;
    let frame = 0;
    let last = performance.now();
    let drawn = -Infinity;

    const tick = (now: number) => {
      frame = 0;
      if (document.hidden) return;
      const dt = Math.min(now - last, 100) / 1000;
      last = now;

      if (!still) {
        // Smooth physical acceleration / deceleration when toggling Play & Pause.
        s.speed += (s.targetSpeed - s.speed) * Math.min(1, dt * 3.2);
        s.seconds += dt * s.speed;
      }

      const fade = Math.min(1, (now - s.fadeStart) / FADE_MS);
      if (now - drawn >= FRAME_MS - 1) {
        drawn = now;
        const eased = 1 - (1 - fade) ** 3;
        renderer.draw(fade < 1 ? mixPalette(s.from, s.to, eased) : s.to, s.seconds);
      }

      if (!still || fade < 1) {
        frame = requestAnimationFrame(tick);
      }
    };

    s.wake = () => {
      if (!frame && !document.hidden) {
        last = performance.now();
        frame = requestAnimationFrame(tick);
      }
    };

    const onVisibility = () => {
      if (document.hidden) {
        cancelAnimationFrame(frame);
        frame = 0;
      } else {
        s.wake();
      }
    };
    document.addEventListener('visibilitychange', onVisibility);

    const resized = new ResizeObserver(() => s.wake());
    resized.observe(el);
    const lost = (e: Event) => {
      e.preventDefault();
      setGeneration((g) => g + 1);
    };
    el.addEventListener('webglcontextlost', lost);
    s.wake();

    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener('visibilitychange', onVisibility);
      resized.disconnect();
      el.removeEventListener('webglcontextlost', lost);
      renderer.dispose();
      s.wake = () => {};
    };
  }, [still, generation, fallback]);

  return (
    <div className={backdrop} aria-hidden="true" data-fallback={fallback || undefined}>
      <canvas key={`${generation}-${fallback}`} ref={canvas} className="absolute inset-0 size-full" />
    </div>
  );
}
