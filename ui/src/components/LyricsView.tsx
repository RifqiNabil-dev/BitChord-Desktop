import { memo, useEffect, useRef, useState } from 'react';
import { Mic2, Sparkles } from 'lucide-react';
import { useTrackLyricsQuery, useUiContentPreferencesQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import type { LyricLine } from '@/lib/tauri';
import {
  getLivePositionMs,
  subscribePlaybackClock,
  usePlayerStore,
} from '@/stores/usePlayerStore';

interface LyricsViewProps {
  /** Compact mode for the 300px right side panel; full mode for Full-Screen Now Playing. */
  variant?: 'panel' | 'fullscreen';
}

const DISTANCE_OPACITY = [1.0, 0.72, 0.56, 0.44, 0.34];
const DISTANCE_BLUR_PX = [0, 1.1, 2.0, 2.8, 3.4];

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

function findActiveWordIndex(line: LyricLine | undefined, positionMs: number): number {
  if (!line || line.syllables.length === 0) return -1;
  let active = -1;
  for (let i = 0; i < line.syllables.length; i++) {
    const syl = line.syllables[i];
    if (positionMs >= syl.startMs) {
      active = i;
    } else {
      break;
    }
  }
  return active;
}

function isInterludeActive(lines: LyricLine[], activeLineIndex: number, positionMs: number): boolean {
  if (activeLineIndex < 0) return false;
  const cur = lines[activeLineIndex];
  const next = lines[activeLineIndex + 1];
  if (!cur?.endMs || !next?.startMs) return false;
  return positionMs > cur.endMs + 400 && next.startMs - positionMs > 1200;
}

interface LyricSyncState {
  activeLineIndex: number;
  activeWordIndex: number;
  showInterlude: boolean;
}

const INITIAL_SYNC: LyricSyncState = {
  activeLineIndex: -1,
  activeWordIndex: -1,
  showInterlude: false,
};

export const LyricsView = memo(function LyricsView({ variant = 'panel' }: LyricsViewProps) {
  const track = usePlayerStore((s) => s.playback.currentTrack);
  const status = usePlayerStore((s) => s.playback.status);
  const seek = usePlayerStore((s) => s.seek);

  const { data: doc, isLoading } = useTrackLyricsQuery(track);
  const { data: prefs } = useUiContentPreferencesQuery();
  const { t } = useI18n();
  const blurUnfocusedLyrics = prefs?.blurUnfocusedLyrics ?? true;

  const containerRef = useRef<HTMLDivElement>(null);
  const lineRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const resumeTimerRef = useRef<number | null>(null);
  const isAutoScrollingRef = useRef(false);

  const [manualScrollActive, setManualScrollActive] = useState(false);
  const [syncState, setSyncState] = useState<LyricSyncState>(INITIAL_SYNC);

  const lines = doc?.lines ?? [];
  const isWordSynced = doc?.syncType === 'wordSynced';
  const isSynced = isWordSynced || doc?.syncType === 'lineSynced';

  // Only update React state when activeLineIndex, activeWordIndex, or interlude changes.
  useEffect(() => {
    if (!isSynced || lines.length === 0 || status === 'stopped') {
      setSyncState((prev) =>
        prev.activeLineIndex === -1 && prev.activeWordIndex === -1 && !prev.showInterlude
          ? prev
          : INITIAL_SYNC,
      );
      return;
    }

    const evaluate = () => {
      const posMs = getLivePositionMs();
      const lyricClockMs = status === 'playing' ? posMs + 80 : posMs;
      const nextLine = findActiveLineIndex(lines, lyricClockMs);
      const nextWord =
        isWordSynced && nextLine >= 0 ? findActiveWordIndex(lines[nextLine], lyricClockMs) : -1;
      const nextInterlude = isInterludeActive(lines, nextLine, lyricClockMs);

      setSyncState((prev) => {
        if (
          prev.activeLineIndex === nextLine &&
          prev.activeWordIndex === nextWord &&
          prev.showInterlude === nextInterlude
        ) {
          return prev;
        }
        return {
          activeLineIndex: nextLine,
          activeWordIndex: nextWord,
          showInterlude: nextInterlude,
        };
      });
    };

    evaluate();
    const unsubscribe = subscribePlaybackClock(evaluate);

    // Low-frequency polling (50ms for word-sync, 120ms for line-sync), paused when hidden/paused.
    let timerId: number | null = null;
    const intervalMs = isWordSynced ? 50 : 120;

    const stopTimer = () => {
      if (timerId !== null) {
        window.clearInterval(timerId);
        timerId = null;
      }
    };

    const startTimer = () => {
      if (timerId !== null || status !== 'playing' || document.hidden) return;
      timerId = window.setInterval(evaluate, intervalMs);
    };

    const onVisibility = () => {
      if (document.hidden) {
        stopTimer();
      } else {
        evaluate();
        startTimer();
      }
    };

    document.addEventListener('visibilitychange', onVisibility);
    startTimer();

    return () => {
      stopTimer();
      unsubscribe();
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [isSynced, isWordSynced, lines, status]);

  const { activeLineIndex, activeWordIndex, showInterlude } = syncState;

  // Auto-scroll active line into center unless user manually scrolled.
  useEffect(() => {
    if (manualScrollActive || activeLineIndex < 0) return;
    const target = lineRefs.current[activeLineIndex];
    if (!target) return;
    isAutoScrollingRef.current = true;
    target.scrollIntoView({ behavior: 'smooth', block: 'center' });
    const clear = window.setTimeout(() => {
      isAutoScrollingRef.current = false;
    }, 350);
    return () => window.clearTimeout(clear);
  }, [activeLineIndex, manualScrollActive]);

  const handleManualScroll = () => {
    if (isAutoScrollingRef.current) return;
    setManualScrollActive(true);
    if (resumeTimerRef.current !== null) {
      window.clearTimeout(resumeTimerRef.current);
      resumeTimerRef.current = null;
    }
    if (status !== 'playing') return;

    const container = containerRef.current;
    const activeEl = activeLineIndex >= 0 ? lineRefs.current[activeLineIndex] : null;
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
        <div className="text-[14px] font-semibold text-[var(--systemSecondary)]">
          {t('lyricsNoTrackTitle')}
        </div>
        <div className="mt-1 text-[12px]">{t('lyricsNoTrackDesc')}</div>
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
          {t('lyricsUnavailableTitle')}
        </div>
        <div className="mt-1 text-[12px]">{t('lyricsUnavailableDesc')}</div>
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
            const isActive = idx === activeLineIndex;
            const distance = activeLineIndex >= 0 ? Math.min(4, Math.abs(idx - activeLineIndex)) : 0;
            const opacity = !isSynced
              ? 0.9
              : manualScrollActive
                ? 0.85
                : isActive
                  ? 1
                  : DISTANCE_OPACITY[distance];

            const isRightDuet = line.agent === 'v2' || line.agent === 'v2000';
            const fontSizeClass = isFullscreen
              ? line.isBacking
                ? 'text-[15px] md:text-[18px] xl:text-[21px]'
                : 'text-[26px] md:text-[30px] xl:text-[36px] 2xl:text-[42px]'
              : line.isBacking
                ? 'text-[12px]'
                : 'text-[19px]';

            const blurPx =
              blurUnfocusedLyrics && isSynced && !manualScrollActive && activeLineIndex >= 0 && !isActive
                ? DISTANCE_BLUR_PX[distance]
                : 0;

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
                  className={`block w-full leading-[1.22] font-bold tracking-[-0.015em] transition-[opacity,transform,filter] duration-250 ${
                    isRightDuet ? 'text-right' : 'text-left'
                  } ${fontSizeClass} ${line.startMs != null ? 'cursor-pointer hover:opacity-100 hover:[filter:none]' : 'cursor-default'}`}
                  style={{
                    opacity,
                    filter: blurPx > 0 ? `blur(${blurPx}px)` : undefined,
                    transform: isActive && isSynced ? 'scale(1.03)' : 'scale(1)',
                    transformOrigin: isRightDuet ? 'right center' : 'left center',
                    color: isFullscreen ? '#ffffff' : 'var(--systemPrimary)',
                  }}
                >
                  {line.syllables.length > 0 && isSynced ? (
                    <span>
                      {line.syllables.map((syl, sIdx) => {
                        const isPast = isActive
                          ? sIdx < activeWordIndex
                          : activeLineIndex >= 0 && idx < activeLineIndex;
                        const isSinging = isActive && sIdx === activeWordIndex;
                        return (
                          <span
                            key={sIdx}
                            className="inline-block whitespace-pre-wrap transition-[opacity,transform] duration-150"
                            style={{
                              opacity: isPast || isSinging ? 1 : 0.45,
                              transform: isSinging ? 'translateY(-1.5px)' : 'translateY(0)',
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

      {/* Provider Pill: semi-transparent without backdrop-filter */}
      <div className="pointer-events-none absolute right-3 bottom-3 flex items-center gap-1.5">
        <span className="pointer-events-auto inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-black/50 px-2.5 py-1 text-[10px] font-semibold text-white/85">
          <Sparkles className="h-3 w-3 text-[var(--keyColor)]" />
          <span>{doc.provider}</span>
          <span className="opacity-60">·</span>
          <span className="uppercase">{doc.syncType === 'wordSynced' ? 'Word Sync' : doc.syncType}</span>
        </span>
      </div>
    </div>
  );
});
