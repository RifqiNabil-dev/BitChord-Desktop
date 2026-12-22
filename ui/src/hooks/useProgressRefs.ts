import { useEffect, useRef } from 'react';
import { formatTimeMs } from '@/lib/tauri';
import {
  getLiveDurationMs,
  getLivePositionMs,
  isClockScrubbing,
  subscribePlaybackClock,
} from '@/stores/usePlayerStore';

const DEFAULT_THROTTLE_MS = 160; // ~6 FPS ceiling during idle playback
const FALLBACK_MIN_RATIO_DELTA = 0.002;
const MIN_PIXEL_STEP = 0.5;

/**
 * Drives a progress bar (`scaleX`) and elapsed/remaining time labels directly via
 * DOM refs without calling React `setState` per frame.
 * - During idle playback, bar transforms are throttled (~6 FPS) and skipped until
 *   progress visibly moves by >= 0.5px, avoiding 60 FPS compositor/blur invalidation.
 * - During active scrubbing/dragging or discrete clock jumps (seek, track change,
 *   pause/resume), paints apply immediately with zero throttling.
 * - Time strings update only when `Math.floor(ms / 1000)` changes.
 */
export function useProgressRefs({
  playing,
  enabled = true,
  fallbackDurationMs = 0,
  scrubbing = false,
  throttleMs = DEFAULT_THROTTLE_MS,
}: {
  playing: boolean;
  enabled?: boolean;
  fallbackDurationMs?: number;
  scrubbing?: boolean;
  throttleMs?: number;
}) {
  const barRef = useRef<HTMLDivElement>(null);
  const elapsedRef = useRef<HTMLSpanElement>(null);
  const remainingRef = useRef<HTMLSpanElement>(null);
  const lastElapsedSecRef = useRef<number>(-1);
  const lastRemainingSecRef = useRef<number>(-1);
  const lastPaintedRatioRef = useRef<number>(-1);
  const lastBarPaintAtRef = useRef<number>(0);
  const barWidthRef = useRef<number>(0);
  const scrubbingRef = useRef<boolean>(scrubbing);
  scrubbingRef.current = scrubbing;

  useEffect(() => {
    lastElapsedSecRef.current = -1;
    lastRemainingSecRef.current = -1;
    lastPaintedRatioRef.current = -1;
    lastBarPaintAtRef.current = 0;

    const refreshBarWidth = () => {
      const el = barRef.current;
      if (el) {
        const w = el.offsetWidth;
        if (w > 0) barWidthRef.current = w;
      }
    };

    const paint = (nowMs = performance.now(), force = false) => {
      const posMs = getLivePositionMs(nowMs);
      const durMs = getLiveDurationMs() || fallbackDurationMs;
      const ratio = durMs > 0 ? Math.min(1, Math.max(0, posMs / durMs)) : 0;

      const immediate = force || scrubbingRef.current || isClockScrubbing();
      if (barRef.current) {
        if (immediate) {
          if (ratio !== lastPaintedRatioRef.current) {
            lastPaintedRatioRef.current = ratio;
            lastBarPaintAtRef.current = nowMs;
            barRef.current.style.transform = `scaleX(${ratio})`;
          }
        } else if (nowMs - lastBarPaintAtRef.current >= throttleMs) {
          if (barWidthRef.current <= 0) {
            refreshBarWidth();
          }
          const minDelta =
            barWidthRef.current > 0
              ? MIN_PIXEL_STEP / barWidthRef.current
              : FALLBACK_MIN_RATIO_DELTA;
          const atEdge = (ratio === 0 || ratio === 1) && ratio !== lastPaintedRatioRef.current;
          if (atEdge || Math.abs(ratio - lastPaintedRatioRef.current) >= minDelta) {
            lastPaintedRatioRef.current = ratio;
            lastBarPaintAtRef.current = nowMs;
            barRef.current.style.transform = `scaleX(${ratio})`;
          }
        }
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

    refreshBarWidth();
    paint(performance.now(), true);

    if (!enabled) return;

    let resizeObserver: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined' && barRef.current) {
      resizeObserver = new ResizeObserver((entries) => {
        const w = entries[0]?.contentRect.width ?? 0;
        if (w > 0) barWidthRef.current = w;
      });
      resizeObserver.observe(barRef.current);
    }

    const unsubscribe = subscribePlaybackClock((discrete) => {
      paint(performance.now(), discrete);
    });

    let timerId: number | null = null;
    const stopTimer = () => {
      if (timerId !== null) {
        window.clearInterval(timerId);
        timerId = null;
      }
    };

    const startTimer = () => {
      if (timerId !== null || !playing || !enabled || document.hidden) return;
      timerId = window.setInterval(() => {
        if (document.hidden) {
          stopTimer();
          return;
        }
        paint(performance.now(), false);
      }, throttleMs);
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        stopTimer();
      } else {
        refreshBarWidth();
        paint(performance.now(), true);
        startTimer();
      }
    };

    document.addEventListener('visibilitychange', onVisibilityChange);
    startTimer();

    return () => {
      stopTimer();
      unsubscribe();
      resizeObserver?.disconnect();
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [playing, enabled, fallbackDurationMs, throttleMs]);

  return { barRef, elapsedRef, remainingRef };
}
