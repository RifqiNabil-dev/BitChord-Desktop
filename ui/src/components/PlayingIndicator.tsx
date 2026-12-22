import { useEffect, useRef, useState } from 'react';
import { usePlayerStore } from '@/stores/usePlayerStore';

const BAR_MINIMUMS = [0.38, 0.78, 0.52] as const;
const TICK_INTERVAL_MS = 80; // ~12.5 FPS lightweight scheduler (zero 60 FPS rAF wakeups)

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

type IndicatorTick = (deltaMs: number) => void;
const activeIndicators = new Set<IndicatorTick>();
let sharedTimerId: number | null = null;
let sharedLastTickAt = 0;

function subscribeIndicatorTick(fn: IndicatorTick): () => void {
  activeIndicators.add(fn);
  if (sharedTimerId === null && typeof window !== 'undefined') {
    sharedLastTickAt = performance.now();
    sharedTimerId = window.setInterval(() => {
      if (document.hidden || activeIndicators.size === 0) return;
      const now = performance.now();
      const deltaMs = Math.min(250, Math.max(0, now - sharedLastTickAt));
      sharedLastTickAt = now;
      activeIndicators.forEach((cb) => cb(deltaMs));
    }, TICK_INTERVAL_MS);
  }
  return () => {
    activeIndicators.delete(fn);
    if (activeIndicators.size === 0 && sharedTimerId !== null && typeof window !== 'undefined') {
      window.clearInterval(sharedTimerId);
      sharedTimerId = null;
    }
  };
}

/**
 * 3-bar now-playing waveform matching BitChord's Apple Music / Android indicator.
 * Driven by a single shared ~12.5 FPS timer across all mounted instances and
 * automatically halts completely when paused, covered by Full-Screen Now Playing,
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

    return subscribeIndicatorTick((deltaMs) => {
      elapsedRef.current += deltaMs;
      apply(elapsedRef.current);
    });
  }, [running]);

  const bars = (
    <span
      className="inline-flex h-[14px] w-[13px] items-end gap-[2px] [contain:layout_style_paint]"
      aria-hidden="true"
    >
      {BAR_MINIMUMS.map((min, i) => (
        <span
          key={i}
          ref={(el) => {
            barRefs.current[i] = el;
          }}
          className="h-full w-[3px] origin-bottom rounded-[1.5px] bg-current"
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
