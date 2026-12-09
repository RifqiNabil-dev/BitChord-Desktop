import { useEffect, useMemo, useRef, useState } from 'react';
import { Mic2, Sparkles } from 'lucide-react';
import { useTrackLyricsQuery } from '@/hooks/useMusicQueries';
import type { LyricLine } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface LyricsViewProps {
  /** Compact mode for the 300px right side panel; full mode for Full-Screen Now Playing. */
  variant?: 'panel' | 'fullscreen';
}

const DISTANCE_OPACITY = [1.0, 0.8, 0.7, 0.58, 0.46];
const DISTANCE_BLUR = [0, 1, 1, 1.7, 2.4];

function findActiveLineIndex(lines: LyricLine[], positionMs: number): number {
  let active = -1;
  for (let i = 0; i < lines.length; i++) {
    const start = lines[i].startMs;
    if (start != null && positionMs >= start) {
      active = i;
    } else if (start != null && start > positionMs) {
      break;
    }
  }
  return active;
}

export function LyricsView({ variant = 'panel' }: LyricsViewProps) {
  const track = usePlayerStore((s) => s.playback.currentTrack);
  const status = usePlayerStore((s) => s.playback.status);
  const positionMs = usePlayerStore((s) => s.displayPositionMs);
  const seek = usePlayerStore((s) => s.seek);

  const { data: doc, isLoading } = useTrackLyricsQuery(track);

  const containerRef = useRef<HTMLDivElement>(null);
  const lineRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const resumeTimerRef = useRef<number | null>(null);
  const isAutoScrollingRef = useRef(false);

  const [manualScrollActive, setManualScrollActive] = useState(false);

  const lines = doc?.lines ?? [];
  const isSynced = doc?.syncType === 'wordSynced' || doc?.syncType === 'lineSynced';
  // Slight +80ms visual lead while playing compensates for WASAPI output buffer latency.
  const lyricClockMs = status === 'playing' ? positionMs + 80 : positionMs;

  const activeIndex = useMemo(() => {
    if (!isSynced || lines.length === 0 || status === 'stopped') return -1;
    return findActiveLineIndex(lines, lyricClockMs);
  }, [isSynced, lines, lyricClockMs, status]);

  // Interlude indicator when gap before next line is > 4 seconds and current line ended.
  const showInterlude = useMemo(() => {
    if (!isSynced || activeIndex < 0) return false;
    const cur = lines[activeIndex];
    const next = lines[activeIndex + 1];
    if (!cur?.endMs || !next?.startMs) return false;
    return lyricClockMs > cur.endMs + 400 && next.startMs - lyricClockMs > 1200;
  }, [isSynced, activeIndex, lines, lyricClockMs]);

  // Auto-scroll active line into center unless user manually scrolled.
  useEffect(() => {
    if (manualScrollActive || activeIndex < 0) return;
    const target = lineRefs.current[activeIndex];
    if (!target) return;
    isAutoScrollingRef.current = true;
    target.scrollIntoView({ behavior: 'smooth', block: 'center' });
    const clear = window.setTimeout(() => {
      isAutoScrollingRef.current = false;
    }, 350);
    return () => window.clearTimeout(clear);
  }, [activeIndex, manualScrollActive]);

  // Manual scroll handler with 600ms (active line visible) / 5000ms (scrolled away) resume.
  const handleManualScroll = () => {
    if (isAutoScrollingRef.current) return;
    setManualScrollActive(true);
    if (resumeTimerRef.current !== null) {
      window.clearTimeout(resumeTimerRef.current);
      resumeTimerRef.current = null;
    }
    if (status !== 'playing') {
      // Keep manual scroll position while paused.
      return;
    }

    const container = containerRef.current;
    const activeEl = activeIndex >= 0 ? lineRefs.current[activeIndex] : null;
    let activeInViewport = false;
    if (container && activeEl) {
      const cRect = container.getBoundingClientRect();
      const aRect = activeEl.getBoundingClientRect();
      activeInViewport = aRect.top >= cRect.top && aRect.bottom <= cRect.bottom;
    }

    const delayMs = activeInViewport ? 600 : 5000;
    resumeTimerRef.current = window.setTimeout(() => {
      setManualScrollActive(false);
    }, delayMs);
  };

  useEffect(() => {
    return () => {
      if (resumeTimerRef.current !== null) {
        window.clearTimeout(resumeTimerRef.current);
      }
    };
  }, []);

  if (!track) {
    return (
      <div className="flex h-full flex-col items-center justify-center px-6 text-center text-[var(--systemTertiary)]">
        <Mic2 className="mb-3 h-8 w-8 opacity-50" />
        <div className="text-[14px] font-semibold text-[var(--systemSecondary)]">No Track Playing</div>
        <div className="mt-1 text-[12px]">Play a song to view karaoke word-synced lyrics.</div>
      </div>
    );
  }

  if (isLoading) {
    return (
      <div className="space-y-4 px-5 py-10">
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <div
            key={i}
            className="h-6 animate-pulse rounded bg-white/10"
            style={{ width: `${55 + ((i * 17) % 38)}%` }}
          />
        ))}
      </div>
    );
  }

  if (!doc || lines.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center px-6 text-center text-[var(--systemTertiary)]">
        <Mic2 className="mb-3 h-8 w-8 opacity-50" />
        <div className="text-[15px] font-semibold text-[var(--systemSecondary)]">
          Lyrics not available
        </div>
        <div className="mt-1 text-[12px]">
          No matching lyrics found across free lyric platforms for this track.
        </div>
      </div>
    );
  }

  const isFullscreen = variant === 'fullscreen';

  return (
    <div className="relative flex h-full flex-col overflow-hidden">
      <div
        ref={containerRef}
        onScroll={handleManualScroll}
        className={`lyrics-fade-mask no-scrollbar flex-1 overflow-y-auto ${
          isFullscreen ? 'px-6 py-[22vh]' : 'px-4 py-14'
        }`}
        style={{ fontFamily: 'var(--font-lyrics)' }}
      >
        <div className={isFullscreen ? 'space-y-6' : 'space-y-4'}>
          {lines.map((line, idx) => {
            const isActive = idx === activeIndex;
            const distance = activeIndex >= 0 ? Math.min(4, Math.abs(idx - activeIndex)) : 0;
            const opacity = !isSynced
              ? 0.9
              : manualScrollActive
                ? 0.85
                : isActive
                  ? 1
                  : DISTANCE_OPACITY[distance];
            const blurPx =
              !isSynced || manualScrollActive || isActive ? 0 : DISTANCE_BLUR[distance];

            const isRightDuet = line.agent === 'v2' || line.agent === 'v2000';
            const fontSizeClass = isFullscreen
              ? line.isBacking
                ? 'text-[15px] md:text-[18px] xl:text-[21px]'
                : 'text-[26px] md:text-[30px] xl:text-[36px] 2xl:text-[42px]'
              : line.isBacking
                ? 'text-[12px]'
                : 'text-[19px]';

            return (
              <div key={`${idx}-${line.startMs ?? 'p'}`}>
                <button
                  ref={(el) => {
                    lineRefs.current[idx] = el;
                  }}
                  type="button"
                  onClick={() => {
                    if (line.startMs != null) {
                      setManualScrollActive(false);
                      seek(line.startMs);
                    }
                  }}
                  className={`block w-full leading-[1.22] font-bold tracking-[-0.015em] transition-all duration-300 ${
                    isRightDuet ? 'text-right' : 'text-left'
                  } ${fontSizeClass} ${line.startMs != null ? 'cursor-pointer hover:opacity-100' : 'cursor-default'}`}
                  style={{
                    opacity,
                    filter: blurPx > 0 ? `blur(${blurPx}px)` : 'none',
                    transform: isActive && isSynced ? 'scale(1.03)' : 'scale(1)',
                    transformOrigin: isRightDuet ? 'right center' : 'left center',
                    color: isFullscreen ? '#ffffff' : 'var(--systemPrimary)',
                  }}
                >
                  {line.syllables.length > 0 && isSynced ? (
                    <span>
                      {line.syllables.map((syl, sIdx) => {
                        const span = Math.max(1, syl.endMs - syl.startMs);
                        const progress =
                          lyricClockMs <= syl.startMs
                            ? 0
                            : lyricClockMs >= syl.endMs
                              ? 1
                              : (lyricClockMs - syl.startMs) / span;
                        const isSinging = progress > 0 && progress < 1;
                        return (
                          <span
                            key={sIdx}
                            className="inline-block whitespace-pre-wrap transition-transform duration-150"
                            style={{
                              opacity: progress >= 1 ? 1 : progress > 0 ? 0.55 + progress * 0.45 : 0.45,
                              transform: isSinging ? 'translateY(-2px)' : 'translateY(0)',
                              textShadow:
                                isSinging && span > 450
                                  ? '0 0 18px rgba(255,255,255,0.45)'
                                  : 'none',
                            }}
                          >
                            {syl.text}
                          </span>
                        );
                      })}
                    </span>
                  ) : (
                    line.text
                  )}
                </button>

                {isActive && showInterlude && (
                  <div className="mt-4 flex items-center gap-2 pl-1">
                    <span className="interlude-dot h-2 w-2 rounded-full bg-white/80" />
                    <span className="interlude-dot h-2 w-2 rounded-full bg-white/80" />
                    <span className="interlude-dot h-2 w-2 rounded-full bg-white/80" />
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>

      {/* Floating Provider Pill */}
      <div className="pointer-events-none absolute right-3 bottom-3 flex items-center gap-1.5">
        <span className="liquid-glass-thin pointer-events-auto inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[10px] font-semibold text-white/80">
          <Sparkles className="h-3 w-3 text-[var(--keyColor)]" />
          <span>{doc.provider}</span>
          <span className="opacity-60">·</span>
          <span className="uppercase">{doc.syncType === 'wordSynced' ? 'Word Sync' : doc.syncType}</span>
        </span>
      </div>
    </div>
  );
}
