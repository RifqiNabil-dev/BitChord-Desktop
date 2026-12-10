import { memo, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Mic2, Sparkles } from 'lucide-react';
import { useTrackLyricsQuery, useUiContentPreferencesQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import { getPlaybackState, type LyricLine, type PlaybackState } from '@/lib/tauri';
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

function computeSyncState(
  lines: LyricLine[],
  isSynced: boolean,
  isWordSynced: boolean,
  status: PlaybackState['status'],
  positionMs: number,
): LyricSyncState {
  if (!isSynced || lines.length === 0 || status === 'stopped') {
    return INITIAL_SYNC;
  }
  const activeLineIndex = findActiveLineIndex(lines, positionMs);
  const activeWordIndex =
    isWordSynced && activeLineIndex >= 0 ? findActiveWordIndex(lines[activeLineIndex], positionMs) : -1;
  const showInterlude = isInterludeActive(lines, activeLineIndex, positionMs);
  return { activeLineIndex, activeWordIndex, showInterlude };
}

export const LyricsView = memo(function LyricsView({ variant = 'panel' }: LyricsViewProps) {
  const trackId = usePlayerStore((s) => s.playback.currentTrack?.videoId ?? null);
  const trackTitle = usePlayerStore((s) => s.playback.currentTrack?.title ?? '');
  const trackArtist = usePlayerStore((s) => s.playback.currentTrack?.artist ?? '');
  const trackAlbum = usePlayerStore((s) => s.playback.currentTrack?.albumName ?? null);
  const trackDurationMs = usePlayerStore((s) => s.playback.currentTrack?.durationMs ?? null);
  const status = usePlayerStore((s) => s.playback.status);
  const seek = usePlayerStore((s) => s.seek);
  const isLyricsOpen = usePlayerStore((s) =>
    variant === 'fullscreen' ? s.nowPlayingOpen : s.sidePanel === 'lyrics',
  );

  const { data: doc, isLoading } = useTrackLyricsQuery(
    trackId,
    trackTitle,
    trackArtist,
    trackAlbum,
    trackDurationMs,
  );
  const { data: prefs } = useUiContentPreferencesQuery();
  const { t } = useI18n();
  const blurUnfocusedLyrics = prefs?.blurUnfocusedLyrics ?? true;

  const containerRef = useRef<HTMLDivElement>(null);
  const lineRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const resumeTimerRef = useRef<number | null>(null);
  const isAutoScrollingRef = useRef(false);
  const hasInitialScrolledRef = useRef(false);

  const lines = doc?.lines ?? [];
  const isWordSynced = doc?.syncType === 'wordSynced';
  const isSynced = isWordSynced || doc?.syncType === 'lineSynced';

  // Always start with manual scroll pause disabled when LyricsView mounts/opens.
  const [isUserScrolling, setIsUserScrolling] = useState(false);
  // Synchronously compute active line index on initial render from current positionMs.
  const [syncState, setSyncState] = useState<LyricSyncState>(() =>
    computeSyncState(lines, isSynced, isWordSynced, status, getLivePositionMs()),
  );

  // On mount, open, or track change: reset manual scroll state, scroll back to top (`scrollTop = 0`),
  // and fetch authoritative positionMs from the Rust backend so mid-song opens snap accurately.
  useEffect(() => {
    if (!isLyricsOpen) return;

    setIsUserScrolling(false);
    setSyncState(INITIAL_SYNC);
    hasInitialScrolledRef.current = false;
    if (resumeTimerRef.current !== null) {
      window.clearTimeout(resumeTimerRef.current);
      resumeTimerRef.current = null;
    }

    let scrollResetTimer: number | null = null;
    if (containerRef.current) {
      isAutoScrollingRef.current = true;
      containerRef.current.scrollTop = 0;
      scrollResetTimer = window.setTimeout(() => {
        isAutoScrollingRef.current = false;
      }, 80);
    }

    if (!trackId) {
      return () => {
        if (scrollResetTimer !== null) {
          window.clearTimeout(scrollResetTimer);
        }
      };
    }

    let cancelled = false;
    const expectedVideoId = trackId;
    const initialPosMs = getLivePositionMs();
    getPlaybackState()
      .then((fresh) => {
        if (cancelled) return;
        if (
          expectedVideoId &&
          fresh.currentTrack?.videoId &&
          fresh.currentTrack.videoId !== expectedVideoId
        ) {
          return;
        }
        if (Math.abs(fresh.positionMs - initialPosMs) > 1500) {
          hasInitialScrolledRef.current = false;
        }
        usePlayerStore.getState().applyStateChanged(fresh);
      })
      .catch(() => {
        // Ignore in non-Tauri browser preview.
      });

    return () => {
      cancelled = true;
      if (scrollResetTimer !== null) {
        window.clearTimeout(scrollResetTimer);
      }
    };
  }, [trackId, isLyricsOpen]);

  // Reset initial-scroll flag and scroll container to top whenever a new lyric document loads.
  useLayoutEffect(() => {
    hasInitialScrolledRef.current = false;
    if (containerRef.current) {
      isAutoScrollingRef.current = true;
      containerRef.current.scrollTop = 0;
      const clear = window.setTimeout(() => {
        isAutoScrollingRef.current = false;
      }, 80);
      return () => window.clearTimeout(clear);
    }
  }, [doc]);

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
      const next = computeSyncState(lines, isSynced, isWordSynced, status, getLivePositionMs());
      setSyncState((prev) => {
        if (
          prev.activeLineIndex === next.activeLineIndex &&
          prev.activeWordIndex === next.activeWordIndex &&
          prev.showInterlude === next.showInterlude
        ) {
          return prev;
        }
        return next;
      });
    };

    evaluate();
    const unsubscribe = subscribePlaybackClock(evaluate);

    // Low-frequency polling (50ms for word-sync, 100ms for line-sync), strictly stopped when not playing.
    let timerId: number | null = null;
    const intervalMs = isWordSynced ? 50 : 100;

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

  // Synchronous active state on the very first render after lyrics load (before effect runs).
  const effectiveSync =
    isSynced && lines.length > 0 && syncState.activeLineIndex === -1 && !hasInitialScrolledRef.current
      ? computeSyncState(lines, isSynced, isWordSynced, status, getLivePositionMs())
      : syncState;
  const { activeLineIndex, activeWordIndex, showInterlude } = effectiveSync;

  // Auto-scroll active line into center: instant ('auto') on initial open/load,
  // then smooth ('smooth') for subsequent line transitions, unless user manually scrolled.
  useLayoutEffect(() => {
    if (isUserScrolling || activeLineIndex < 0) return;
    const target = lineRefs.current[activeLineIndex];
    if (!target) return;

    const isInitial = !hasInitialScrolledRef.current;
    hasInitialScrolledRef.current = true;
    isAutoScrollingRef.current = true;

    target.scrollIntoView({
      behavior: isInitial ? 'auto' : 'smooth',
      block: 'center',
    });

    const clearDelayMs = isInitial ? 80 : 600;
    const clear = window.setTimeout(() => {
      isAutoScrollingRef.current = false;
    }, clearDelayMs);
    return () => window.clearTimeout(clear);
  }, [activeLineIndex, isUserScrolling, doc]);

  const handleManualScroll = () => {
    if (isAutoScrollingRef.current) return;
    setIsUserScrolling(true);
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
      setIsUserScrolling(false);
    }, delayMs);
  };

  useEffect(() => {
    return () => {
      if (resumeTimerRef.current !== null) {
        window.clearTimeout(resumeTimerRef.current);
      }
    };
  }, []);

  if (!trackId) {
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
        className={`lyrics-fade-mask no-scrollbar flex-1 overflow-y-auto will-change-transform ${
          isFullscreen ? 'px-6 py-[22vh]' : 'px-4 py-14'
        }`}
        style={{
          fontFamily: 'var(--font-lyrics)',
          willChange: 'transform',
          transform: 'translateZ(0)',
        }}
      >
        <div className={isFullscreen ? 'space-y-6' : 'space-y-4'}>
          {lines.map((line, idx) => {
            const isActive = idx === activeLineIndex;
            const distance = activeLineIndex >= 0 ? Math.min(4, Math.abs(idx - activeLineIndex)) : 0;
            const opacity = !isSynced
              ? 0.9
              : isUserScrolling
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
              blurUnfocusedLyrics && isSynced && !isUserScrolling && activeLineIndex >= 0 && !isActive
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
                      setIsUserScrolling(false);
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
