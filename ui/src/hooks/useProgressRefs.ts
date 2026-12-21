import { useEffect, useRef } from 'react';
import { formatTimeMs } from '@/lib/tauri';
import {
  getLiveDurationMs,
  getLivePositionMs,
  subscribePlaybackClock,
} from '@/stores/usePlayerStore';

/**
 * Drives a progress bar (`scaleX`) and elapsed/remaining time labels directly via
 * DOM refs without calling React `setState` per frame.
 * - Bar transform updates smoothly via rAF only while `playing && enabled && !document.hidden`.
 * - Time strings update only when `Math.floor(ms / 1000)` changes.
 * - Immediately syncs on discrete clock events (seek, track change, pause, scrub).
 */
export function useProgressRefs({
  playing,
  enabled = true,
  fallbackDurationMs = 0,
}: {
  playing: boolean;
  enabled?: boolean;
  fallbackDurationMs?: number;
}) {
  const barRef = useRef<HTMLDivElement>(null);
  const elapsedRef = useRef<HTMLSpanElement>(null);
  const remainingRef = useRef<HTMLSpanElement>(null);
  const lastElapsedSecRef = useRef<number>(-1);
  const lastRemainingSecRef = useRef<number>(-1);

  useEffect(() => {
    lastElapsedSecRef.current = -1;
    lastRemainingSecRef.current = -1;

    const paint = (nowMs?: number) => {
      const posMs = getLivePositionMs(nowMs);
      const durMs = getLiveDurationMs() || fallbackDurationMs;
      const ratio = durMs > 0 ? Math.min(1, Math.max(0, posMs / durMs)) : 0;

      if (barRef.current) {
        barRef.current.style.transform = `scaleX(${ratio})`;
      }

      const elapsedSec = Math.floor(posMs / 1000);
      if (elapsedRef.current && elapsedSec !== lastElapsedSecRef.current) {
        lastElapsedSecRef.current = elapsedSec;
        elapsedRef.current.textContent = formatTimeMs(elapsedSec * 1000);
      }

      const remMs = Math.max(0, durMs - posMs);
      const remSec = Math.floor(remMs / 1000);
      if (remainingRef.current && remSec !== lastRemainingSecRef.current) {
        lastRemainingSecRef.current = remSec;
        remainingRef.current.textContent = `-${formatTimeMs(remSec * 1000)}`;
      }
    };

    paint();

    if (!enabled) return;

    const unsubscribe = subscribePlaybackClock(() => paint());

    let rafId = 0;
    const stopLoop = () => {
      if (rafId) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };

    const startLoop = () => {
      if (rafId || !playing || !enabled || document.hidden) return;
      const step = (now: number) => {
        if (document.hidden) {
          rafId = 0;
          return;
        }
        paint(now);
        rafId = window.requestAnimationFrame(step);
      };
      rafId = window.requestAnimationFrame(step);
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        stopLoop();
      } else {
        paint();
        startLoop();
      }
    };

    document.addEventListener('visibilitychange', onVisibilityChange);
    startLoop();

    return () => {
      stopLoop();
      unsubscribe();
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [playing, enabled, fallbackDurationMs]);

  return { barRef, elapsedRef, remainingRef };
}
