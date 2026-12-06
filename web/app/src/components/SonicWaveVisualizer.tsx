import { useEffect, useRef } from 'react';

export interface SonicWaveVisualizerProps {
  /** Whether audio is actively playing (increases wave energy & flow velocity). */
  active?: boolean;
  /** Visual density preset: compact pill ribbon, studio hero banner, or full-screen cinema backdrop. */
  mode?: 'pill' | 'hero' | 'cinema';
  className?: string;
}

/**
 * Signature Wavly live acoustic wave canvas.
 * Renders multi-harmonic Pulse Rose -> Electric Violet ribbons that breathe gently
 * when idle and flow kinetically during playback, respecting prefers-reduced-motion.
 */
export function SonicWaveVisualizer({ active = false, mode = 'hero', className }: SonicWaveVisualizerProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    let raf = 0;
    let phase = 0;
    let energy = active ? 1 : 0.28;
    const targetEnergy = active ? 1 : 0.28;
    let cachedGrad: CanvasGradient | null = null;
    let cachedGradWidth = 0;
    let lastDraw = 0;

    const waves =
      mode === 'pill'
        ? [
            { freq: 0.015, amp: 8, speed: 0.042, offset: 0, alpha: 0.45, width: 1.6 },
            { freq: 0.023, amp: 5.5, speed: -0.032, offset: 1.8, alpha: 0.30, width: 1.2 },
          ]
        : mode === 'cinema'
          ? [
              { freq: 0.0055, amp: 46, speed: 0.024, offset: 0, alpha: 0.32, width: 2.2 },
              { freq: 0.0085, amp: 32, speed: -0.019, offset: 1.7, alpha: 0.24, width: 1.6 },
              { freq: 0.0125, amp: 20, speed: 0.031, offset: 3.1, alpha: 0.18, width: 1.2 },
            ]
          : [
              { freq: 0.0075, amp: 24, speed: 0.026, offset: 0, alpha: 0.50, width: 2.0 },
              { freq: 0.0115, amp: 16, speed: -0.020, offset: 1.9, alpha: 0.34, width: 1.5 },
              { freq: 0.016, amp: 10, speed: 0.035, offset: 3.6, alpha: 0.22, width: 1.1 },
            ];

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      const w = Math.max(1, Math.round(rect.width * dpr));
      const h = Math.max(1, Math.round(rect.height * dpr));
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
        cachedGrad = null;
      }
    };

    resize();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(resize) : null;
    ro?.observe(canvas);

    const draw = (now: number) => {
      raf = 0;
      if (document.hidden) return;

      const minInterval = active ? 33 : 50; // ~30 fps playing, ~20 fps idle breathing (same visual smoothness, low CPU/RAM)
      if (lastDraw && now - lastDraw < minInterval) {
        if (!reducedMotion) raf = requestAnimationFrame(draw);
        return;
      }
      lastDraw = now;

      const w = canvas.width;
      const h = canvas.height;
      if (w < 2 || h < 2) {
        if (!reducedMotion) raf = requestAnimationFrame(draw);
        return;
      }
      const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      const midY = mode === 'pill' ? h * 0.72 : h * 0.56;

      ctx.clearRect(0, 0, w, h);

      // Smoothly interpolate energy when toggling play/pause
      energy += (targetEnergy - energy) * 0.1;
      phase += (active ? 1.4 : 0.9) * (0.7 + energy * 0.9);

      if (!cachedGrad || cachedGradWidth !== w) {
        const grad = ctx.createLinearGradient(0, 0, w, 0);
        grad.addColorStop(0, 'rgba(255, 77, 125, 0)');
        grad.addColorStop(0.22, 'rgba(255, 77, 125, 0.95)');
        grad.addColorStop(0.52, 'rgba(250, 45, 85, 1)');
        grad.addColorStop(0.80, 'rgba(139, 92, 246, 0.95)');
        grad.addColorStop(1, 'rgba(139, 92, 246, 0)');
        cachedGrad = grad;
        cachedGradWidth = w;
      }

      for (const wave of waves) {
        ctx.beginPath();
        const step = Math.max(5, Math.round(w / 110));
        for (let x = 0; x <= w; x += step) {
          const norm = x / w;
          const envelope = Math.sin(norm * Math.PI);
          const pulse =
            Math.sin((x / dpr) * wave.freq + phase * wave.speed + wave.offset) +
            0.42 * Math.sin((x / dpr) * wave.freq * 1.9 - phase * wave.speed * 1.3 + wave.offset);
          const y = midY + pulse * wave.amp * dpr * energy * envelope;
          if (x === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = cachedGrad;
        ctx.globalAlpha = wave.alpha * (0.55 + energy * 0.45);
        ctx.lineWidth = wave.width * dpr;
        ctx.stroke();
      }
      ctx.globalAlpha = 1;

      if (!reducedMotion && active) {
        raf = requestAnimationFrame(draw);
      }
    };

    const onVisibility = () => {
      if (document.hidden) {
        cancelAnimationFrame(raf);
        raf = 0;
      } else if (!reducedMotion && active && !raf) {
        lastDraw = 0;
        raf = requestAnimationFrame(draw);
      }
    };
    document.addEventListener('visibilitychange', onVisibility);

    draw(performance.now());
    return () => {
      cancelAnimationFrame(raf);
      document.removeEventListener('visibilitychange', onVisibility);
      ro?.disconnect();
    };
  }, [active, mode]);

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      className={className ?? 'pointer-events-none absolute inset-0 size-full'}
    />
  );
}

/** Compact 4-bar live audio equalizer glyph for active playing badges. */
export function SonicEqualizerBars({ active = true, className = '' }: { active?: boolean; className?: string }) {
  return (
    <span className={`inline-flex h-3 items-end gap-[2px] ${className}`} aria-hidden="true">
      {[0, 1, 2, 3].map((i) => (
        <span
          key={i}
          className="w-[2.5px] rounded-full wavly-gradient-bg"
          style={{
            height: '100%',
            transformOrigin: 'bottom',
            transform: active ? undefined : 'scaleY(0.32)',
            animation: active ? `wavly-eq ${0.65 + i * 0.14}s ease-in-out ${i * 0.11}s infinite` : 'none',
          }}
        />
      ))}
    </span>
  );
}
