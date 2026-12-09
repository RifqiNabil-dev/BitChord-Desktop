import { useEffect, useRef, useState } from 'react';
import { usePlayerStore } from '@/stores/usePlayerStore';

const BAR_MINIMUMS = [0.38, 0.78, 0.52] as const;
const FRAME_GAP_MS = 33; // ~30 FPS cap for WebView2 efficiency

function barHeight(index: number, minimum: number, ms: number): number {
  const duration = 520 + index * 130;
  const peak = 260 + index * 50;
  let t = Math.floor(ms) % (2 * duration);
  if (t < 0) t += 2 * duration;
  if (t > duration) t = 2 * duration - t;
  return t <= peak
    ? minimum + ((1 - minimum) * t) / peak
    : 1 - ((1 - minimum) * (t - peak)) / (duration - peak);
}

/**
 * 3-bar now-playing waveform matching BitChord's Apple Music / Android indicator.
 * Automatically halts its rAF loop when paused, covered by Full-Screen Now Playing,
 * hidden, or when reduced-motion is preferred.
 */
export function PlayingIndicator({
  playing = true,
  plate = true,
  className = '',
}: {
  playing?: boolean;
  plate?: boolean;
  className?: string;
}) {
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const [visible, setVisible] = useState(() =>
    typeof document === 'undefined' ? true : !document.hidden,
  );
  const barRefs = useRef<(HTMLSpanElement | null)[]>([]);
  const elapsedRef = useRef(0);

  useEffect(() => {
    const onVis = () => setVisible(!document.hidden);
    document.addEventListener('visibilitychange', onVis);
    return () => document.removeEventListener('visibilitychange', onVis);
  }, []);

  const reducedMotion =
    typeof window !== 'undefined' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const running = playing && !nowPlayingOpen && visible && !reducedMotion;

  useEffect(() => {
    const apply = (ms: number) => {
      BAR_MINIMUMS.forEach((min, i) => {
        const el = barRefs.current[i];
        if (!el) return;
        const h = running || elapsedRef.current > 0 ? barHeight(i, min, ms) : min;
        el.style.transform = `scaleY(${h.toFixed(3)})`;
      });
    };

    apply(elapsedRef.current);
    if (!running) return;

    let rafId = 0;
    let lastTs: number | null = null;
    let lastPaint = 0;

    const tick = (now: number) => {
      if (lastTs !== null) {
        elapsedRef.current += Math.max(0, now - lastTs);
      }
      lastTs = now;
      if (now - lastPaint >= FRAME_GAP_MS) {
        lastPaint = now;
        apply(elapsedRef.current);
      }
      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [running]);

  const bars = (
    <span className="inline-flex h-[14px] w-[13px] items-end gap-[2px]" aria-hidden="true">
      {BAR_MINIMUMS.map((min, i) => (
        <span
          key={i}
          ref={(el) => {
            barRefs.current[i] = el;
          }}
          className="h-full w-[3px] origin-bottom rounded-[1.5px] bg-current will-change-transform"
          style={{ transform: `scaleY(${min})` }}
        />
      ))}
    </span>
  );

  if (!plate) {
    return (
      <span
        className={`inline-grid size-6 place-items-center ${className}`}
        role="img"
        aria-label="Now playing"
      >
        {bars}
      </span>
    );
  }

  return (
    <span
      className={`inline-grid size-6 place-items-center rounded-[6px] bg-black/55 text-white ${className}`}
      role="img"
      aria-label="Now playing"
    >
      {bars}
    </span>
  );
}
