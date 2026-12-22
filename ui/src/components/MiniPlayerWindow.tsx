import { useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Disc3, Heart, Loader2, Maximize2, X } from 'lucide-react';
import { LogoMark } from '@/components/icons/LogoMark';
import {
  BackwardIcon,
  ExplicitBadge,
  ForwardIcon,
  PlayPauseIcon,
  RepeatIcon,
  RepeatOneIcon,
  ShuffleIcon,
  VolumeIcon,
} from '@/components/icons/Transport';
import { highestArtwork, sizedArtwork } from '@/lib/artwork';
import { translate, type I18nKey } from '@/lib/i18nCore';
import {
  FALLBACK_BACKDROP,
  extractTrackPalette,
  formatTimeMs,
  getPlaybackState,
  getQueue,
  getTrackFavoriteStatus,
  getUiContentPreferences,
  isTauriRuntime,
  listenFavoriteChanged,
  listenFavoritesResync,
  listenPaletteChanged,
  listenPlaybackState,
  listenProgress,
  listenQueueChanged,
  listenTrackChanged,
  listenUiPreferencesChanged,
  listenVolumeChanged,
  openMainFromMiniplayer,
  playNextTrack,
  playPreviousTrack,
  seekTo,
  setMuted,
  setRepeatMode,
  setVolume,
  togglePlayback,
  toggleShuffle,
  toggleTrackFavorite,
  type AppLanguage,
  type BackdropTrio,
  type PlaybackStatus,
  type RepeatMode,
  type RgbColor,
  type Track,
} from '@/lib/tauri';

type ResizeDirection =
  | 'East'
  | 'North'
  | 'NorthEast'
  | 'NorthWest'
  | 'South'
  | 'SouthEast'
  | 'SouthWest'
  | 'West';

const MAX_CLOCK_EXTRAPOLATION_MS = 250;
const PROGRESS_THROTTLE_MS = 180; // ~5.5 FPS ceiling during idle playback
const PROGRESS_MIN_PIXEL_STEP = 0.5;
const PROGRESS_FALLBACK_RATIO_DELTA = 0.002;
const VOLUME_THROTTLE_MS = 45;
const FAVORITES_KEY = 'bitchord-favorite-tracks';
const FAVORITE_IDS_KEY = 'bitchord-favorites';

function rgbStr(c: RgbColor, alpha = 1): string {
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
}

function resolveSavedTheme(): 'dark' | 'light' {
  if (typeof window === 'undefined') return 'dark';
  const saved = window.localStorage.getItem('bitchord-theme');
  if (saved === 'light' || saved === 'dark') return saved;
  if (saved === 'system') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return 'dark';
}

function updateLocalStorageFavorites(track: Track, liked: boolean): void {
  if (typeof window === 'undefined') return;
  try {
    const raw = window.localStorage.getItem(FAVORITES_KEY);
    const list: Track[] = raw ? (JSON.parse(raw) as Track[]) : [];
    const filtered = list.filter((t) => t.videoId !== track.videoId);
    const next = liked ? [track, ...filtered] : filtered;
    window.localStorage.setItem(FAVORITES_KEY, JSON.stringify(next));
    window.localStorage.setItem(
      FAVORITE_IDS_KEY,
      JSON.stringify(next.map((t) => t.videoId)),
    );
  } catch {
    // Ignore storage errors.
  }
}

interface MiniClock {
  positionMs: number;
  anchorPositionMs: number;
  anchorPerfTime: number;
  durationMs: number;
  status: PlaybackStatus;
  isScrubbing: boolean;
  scrubPreviewMs: number;
}

export function MiniPlayerWindow() {
  const [theme, setTheme] = useState<'dark' | 'light'>(resolveSavedTheme);
  const [lang, setLang] = useState<AppLanguage>('en');
  const [status, setStatus] = useState<PlaybackStatus>('stopped');
  const [track, setTrack] = useState<Track | null>(null);
  const [volume, setVolumeState] = useState<number>(1);
  const [muted, setMutedState] = useState<boolean>(false);
  const [shuffleEnabled, setShuffleEnabled] = useState<boolean>(false);
  const [repeatMode, setRepeatModeState] = useState<RepeatMode>('off');
  const [backdrop, setBackdrop] = useState<BackdropTrio>(FALLBACK_BACKDROP);
  const [isLiked, setIsLiked] = useState<boolean>(false);
  const [isScrubbing, setIsScrubbing] = useState<boolean>(false);
  const [volumeOpen, setVolumeOpen] = useState<boolean>(false);
  const [draggingVolume, setDraggingVolume] = useState<boolean>(false);
  const [volumeFocused, setVolumeFocused] = useState<boolean>(false);
  const [prevPulse, setPrevPulse] = useState<number>(0);
  const [nextPulse, setNextPulse] = useState<number>(0);
  const [shufflePulse, setShufflePulse] = useState<number>(0);
  const [repeatPulse, setRepeatPulse] = useState<number>(0);

  const scrubberRef = useRef<HTMLDivElement>(null);
  const volumeTrackRef = useRef<HTMLDivElement>(null);
  const draggingVolumeRef = useRef<boolean>(false);
  const barRef = useRef<HTMLDivElement>(null);
  const elapsedRef = useRef<HTMLSpanElement>(null);
  const durationRef = useRef<HTMLSpanElement>(null);
  const lastElapsedSecRef = useRef<number>(-1);
  const lastDurationSecRef = useRef<number>(-1);
  const lastPaintedRatioRef = useRef<number>(-1);
  const lastBarPaintAtRef = useRef<number>(0);
  const barWidthRef = useRef<number>(0);
  const trackIdRef = useRef<string | null>(null);
  const volumeRef = useRef<number>(1);
  const mutedRef = useRef<boolean>(false);
  const volumeTimerRef = useRef<number | null>(null);
  const pendingVolumeRef = useRef<number | null>(null);
  const lastVolumeSentRef = useRef<number>(0);

  const clockRef = useRef<MiniClock>({
    positionMs: 0,
    anchorPositionMs: 0,
    anchorPerfTime: typeof performance !== 'undefined' ? performance.now() : 0,
    durationMs: 0,
    status: 'stopped',
    isScrubbing: false,
    scrubPreviewMs: 0,
  });

  const t = (key: I18nKey, params?: Record<string, string | number>) => translate(lang, key, params);

  const getLivePosMs = (nowMs = performance.now()): number => {
    const c = clockRef.current;
    if (c.isScrubbing) return c.scrubPreviewMs;
    if (c.status !== 'playing') return c.positionMs;
    const elapsed = Math.min(Math.max(0, nowMs - c.anchorPerfTime), MAX_CLOCK_EXTRAPOLATION_MS);
    const raw = c.anchorPositionMs + elapsed;
    return c.durationMs > 0 ? Math.min(raw, c.durationMs) : raw;
  };

  const paintProgress = (nowMs = performance.now(), force = false) => {
    const c = clockRef.current;
    const posMs = getLivePosMs(nowMs);
    const durMs = c.durationMs;
    const ratio = durMs > 0 ? Math.min(1, Math.max(0, posMs / durMs)) : 0;

    if (barRef.current) {
      if (force || c.isScrubbing) {
        if (ratio !== lastPaintedRatioRef.current) {
          lastPaintedRatioRef.current = ratio;
          lastBarPaintAtRef.current = nowMs;
          barRef.current.style.transform = `scaleX(${ratio})`;
        }
      } else if (nowMs - lastBarPaintAtRef.current >= PROGRESS_THROTTLE_MS) {
        if (barWidthRef.current <= 0) {
          const w = barRef.current.offsetWidth;
          if (w > 0) barWidthRef.current = w;
        }
        const minDelta =
          barWidthRef.current > 0
            ? PROGRESS_MIN_PIXEL_STEP / barWidthRef.current
            : PROGRESS_FALLBACK_RATIO_DELTA;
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
    const durSec = Math.floor(durMs / 1000);
    if (durationRef.current && durSec !== lastDurationSecRef.current) {
      lastDurationSecRef.current = durSec;
      durationRef.current.textContent = formatTimeMs(durSec * 1000);
    }
  };

  // Sync theme with localStorage & OS dark/light preference.
  useEffect(() => {
    const apply = () => {
      const resolved = resolveSavedTheme();
      document.documentElement.setAttribute('data-theme', resolved);
      setTheme(resolved);
    };
    apply();
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    mq.addEventListener('change', apply);
    const onStorage = (e: StorageEvent) => {
      if (e.key === 'bitchord-theme') apply();
    };
    window.addEventListener('storage', onStorage);
    return () => {
      mq.removeEventListener('change', apply);
      window.removeEventListener('storage', onStorage);
    };
  }, []);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  // Low-overhead throttled progress bar updates via DOM refs only while playing & visible.
  useEffect(() => {
    lastElapsedSecRef.current = -1;
    lastDurationSecRef.current = -1;
    lastPaintedRatioRef.current = -1;
    lastBarPaintAtRef.current = 0;
    if (barRef.current && barRef.current.offsetWidth > 0) {
      barWidthRef.current = barRef.current.offsetWidth;
    }
    paintProgress(performance.now(), true);

    let resizeObserver: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined' && barRef.current) {
      resizeObserver = new ResizeObserver((entries) => {
        const w = entries[0]?.contentRect.width ?? 0;
        if (w > 0) barWidthRef.current = w;
      });
      resizeObserver.observe(barRef.current);
    }

    let timerId: number | null = null;
    const stopTimer = () => {
      if (timerId !== null) {
        window.clearInterval(timerId);
        timerId = null;
      }
    };
    const startTimer = () => {
      if (timerId !== null || status !== 'playing' || document.hidden) return;
      timerId = window.setInterval(() => {
        if (document.hidden || clockRef.current.status !== 'playing') {
          stopTimer();
          return;
        }
        paintProgress(performance.now(), false);
      }, PROGRESS_THROTTLE_MS);
    };
    const onVisibility = () => {
      if (document.hidden) {
        stopTimer();
      } else {
        paintProgress(performance.now(), true);
        startTimer();
      }
    };
    document.addEventListener('visibilitychange', onVisibility);
    startTimer();
    return () => {
      stopTimer();
      resizeObserver?.disconnect();
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [status, track?.videoId]);

  // Hydrate initial playback/queue/preferences/favorite state and subscribe to player events.
  useEffect(() => {
    let cancelled = false;
    const cleanups: Array<() => void> = [];

    const hydrateTrackExtras = (nextTrack: Track | null) => {
      trackIdRef.current = nextTrack?.videoId ?? null;
      if (!nextTrack) {
        setIsLiked(false);
        setBackdrop(FALLBACK_BACKDROP);
        return;
      }
      void getTrackFavoriteStatus(nextTrack.videoId)
        .then((res) => {
          if (!cancelled && trackIdRef.current === res.videoId) {
            setIsLiked(res.liked);
          }
        })
        .catch(() => {});

      if (nextTrack.thumbnailUrl) {
        void extractTrackPalette(nextTrack.thumbnailUrl)
          .then((pal) => {
            if (!cancelled && trackIdRef.current === nextTrack.videoId) {
              setBackdrop(pal.backdrop);
            }
          })
          .catch(() => {
            if (!cancelled && trackIdRef.current === nextTrack.videoId) {
              setBackdrop(FALLBACK_BACKDROP);
            }
          });
      } else {
        setBackdrop(FALLBACK_BACKDROP);
      }
    };

    void Promise.all([getPlaybackState(), getQueue(), getUiContentPreferences()])
      .then(([pb, q, prefs]) => {
        if (cancelled) return;
        const c = clockRef.current;
        c.positionMs = pb.positionMs;
        c.anchorPositionMs = pb.positionMs;
        c.anchorPerfTime = performance.now();
        c.durationMs = pb.durationMs || pb.currentTrack?.durationMs || 0;
        c.status = pb.status;
        c.isScrubbing = false;

        setStatus(pb.status);
        setTrack(pb.currentTrack);
        setVolumeState(pb.volume);
        setMutedState(pb.muted);
        volumeRef.current = pb.volume;
        mutedRef.current = pb.muted;
        setShuffleEnabled(Boolean(q.shuffleEnabled));
        setRepeatModeState(q.repeatMode);
        setLang(prefs.appLanguage === 'id' ? 'id' : 'en');
        paintProgress(performance.now(), true);
        hydrateTrackExtras(pb.currentTrack);
      })
      .catch(() => {});

    void Promise.all([
      listenPlaybackState((next) => {
        const c = clockRef.current;
        c.positionMs = next.positionMs;
        c.anchorPositionMs = next.positionMs;
        c.anchorPerfTime = performance.now();
        c.durationMs = next.durationMs || next.currentTrack?.durationMs || c.durationMs;
        c.status = next.status;
        if (next.status === 'stopped') {
          c.isScrubbing = false;
          setIsScrubbing(false);
        }
        setStatus(next.status);
        setTrack((prev) => {
          const prevId = prev?.videoId ?? null;
          const nextId = next.currentTrack?.videoId ?? null;
          if (prevId !== nextId) {
            hydrateTrackExtras(next.currentTrack);
          }
          return next.currentTrack;
        });
        if (volumeTimerRef.current === null && pendingVolumeRef.current === null) {
          volumeRef.current = next.volume;
          mutedRef.current = next.muted;
          setVolumeState(next.volume);
          setMutedState(next.muted);
        }
        paintProgress(performance.now(), true);
      }),
      listenTrackChanged((nextTrack) => {
        const c = clockRef.current;
        c.positionMs = 0;
        c.anchorPositionMs = 0;
        c.anchorPerfTime = performance.now();
        c.durationMs = nextTrack?.durationMs ?? 0;
        c.isScrubbing = false;
        setIsScrubbing(false);
        setTrack(nextTrack);
        hydrateTrackExtras(nextTrack);
        lastElapsedSecRef.current = -1;
        lastDurationSecRef.current = -1;
        paintProgress(performance.now(), true);
      }),
      listenProgress(({ positionMs, durationMs }) => {
        const c = clockRef.current;
        if (c.status === 'stopped' && positionMs > 0) return;
        c.positionMs = positionMs;
        c.anchorPositionMs = positionMs;
        c.anchorPerfTime = performance.now();
        if (durationMs > 0) {
          c.durationMs = durationMs;
        }
        paintProgress(c.anchorPerfTime, false);
      }),
      listenVolumeChanged(({ volume: nextVol, muted: nextMuted }) => {
        if (volumeTimerRef.current !== null || pendingVolumeRef.current !== null) return;
        const clamped = Math.min(1, Math.max(0, nextVol));
        volumeRef.current = clamped;
        mutedRef.current = nextMuted;
        setVolumeState(clamped);
        setMutedState(nextMuted);
      }),
      listenPaletteChanged((pal) => {
        setBackdrop(pal?.backdrop ?? FALLBACK_BACKDROP);
      }),
      listenQueueChanged((q) => {
        setShuffleEnabled(Boolean(q.shuffleEnabled));
        setRepeatModeState(q.repeatMode);
      }),
      listenFavoriteChanged((payload) => {
        if (trackIdRef.current === payload.videoId) {
          setIsLiked(payload.liked);
        }
      }),
      listenFavoritesResync((payload) => {
        const currentId = trackIdRef.current;
        if (!currentId) return;
        if (!payload.signedIn) {
          setIsLiked(payload.localFavorites.some((item) => item.videoId === currentId));
        } else {
          void getTrackFavoriteStatus(currentId)
            .then((res) => {
              if (!cancelled && trackIdRef.current === res.videoId) {
                setIsLiked(res.liked);
              }
            })
            .catch(() => {});
        }
      }),
      listenUiPreferencesChanged((prefs) => {
        setLang(prefs.appLanguage === 'id' ? 'id' : 'en');
      }),
    ]).then((unlisteners) => {
      if (cancelled) {
        unlisteners.forEach((fn) => fn());
      } else {
        cleanups.push(...unlisteners);
      }
    });

    return () => {
      cancelled = true;
      cleanups.forEach((fn) => fn());
      if (volumeTimerRef.current !== null) {
        window.clearTimeout(volumeTimerRef.current);
        volumeTimerRef.current = null;
      }
    };
  }, []);

  const dispatchVolume = (nextVol: number) => {
    const clamped = Math.min(1, Math.max(0, nextVol));
    volumeRef.current = clamped;
    mutedRef.current = clamped === 0;
    setVolumeState(clamped);
    setMutedState(clamped === 0);

    pendingVolumeRef.current = clamped;
    const now = performance.now();
    const elapsed = now - lastVolumeSentRef.current;

    const flush = (val: number) => {
      lastVolumeSentRef.current = performance.now();
      void setVolume(val).catch(() => {});
    };

    if (elapsed >= VOLUME_THROTTLE_MS && volumeTimerRef.current === null) {
      pendingVolumeRef.current = null;
      flush(clamped);
      return;
    }

    if (volumeTimerRef.current === null) {
      const delay = Math.max(0, VOLUME_THROTTLE_MS - elapsed);
      volumeTimerRef.current = window.setTimeout(() => {
        volumeTimerRef.current = null;
        if (pendingVolumeRef.current !== null) {
          const v = pendingVolumeRef.current;
          pendingVolumeRef.current = null;
          flush(v);
        }
      }, delay);
    }
  };

  const handleTogglePlayPause = () => {
    if (!track) return;
    void togglePlayback().catch(() => {});
  };

  const handlePrevious = () => {
    if (!track) return;
    setPrevPulse((n) => n + 1);
    if (getLivePosMs() > 3000) {
      void seekTo(0).catch(() => {});
    } else {
      void playPreviousTrack().catch(() => {});
    }
  };

  const handleNext = () => {
    if (!track) return;
    setNextPulse((n) => n + 1);
    void playNextTrack().catch(() => {});
  };

  const handleToggleMute = () => {
    const nextMuted = !mutedRef.current;
    mutedRef.current = nextMuted;
    setMutedState(nextMuted);
    void setMuted(nextMuted).catch(() => {});
  };

  const handleToggleShuffle = () => {
    setShufflePulse((n) => n + 1);
    void toggleShuffle()
      .then((q) => setShuffleEnabled(Boolean(q.shuffleEnabled)))
      .catch(() => {});
  };

  const handleCycleRepeat = () => {
    setRepeatPulse((n) => n + 1);
    const nextMode: RepeatMode =
      repeatMode === 'off' ? 'all' : repeatMode === 'all' ? 'one' : 'off';
    setRepeatModeState(nextMode);
    void setRepeatMode(nextMode)
      .then((q) => setRepeatModeState(q.repeatMode))
      .catch(() => {});
  };

  const handleToggleLike = () => {
    if (!track) return;
    const optimistic = !isLiked;
    setIsLiked(optimistic);
    void toggleTrackFavorite(track)
      .then((res) => {
        if (trackIdRef.current === res.videoId) {
          setIsLiked(res.liked);
        }
        if (!res.signedIn) {
          updateLocalStorageFavorites(track, res.liked);
        }
      })
      .catch(() => {
        if (trackIdRef.current === track.videoId) {
          setIsLiked(!optimistic);
        }
      });
  };

  const handleClose = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow().close();
  };

  const handleOpenMain = () => {
    void openMainFromMiniplayer(true);
  };

  const startResize = (dir: ResizeDirection) => (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !isTauriRuntime()) return;
    e.preventDefault();
    e.stopPropagation();
    void getCurrentWindow().startResizeDragging(dir);
  };

  const ratioFromClientX = (clientX: number): number => {
    const rect = scrubberRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return 0;
    return Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
  };

  const volumeRatioFromClientX = (clientX: number): number => {
    const rect = volumeTrackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return volumeRef.current;
    return Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
  };

  const handleVolumePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    draggingVolumeRef.current = true;
    setDraggingVolume(true);
    dispatchVolume(volumeRatioFromClientX(e.clientX));
  };

  const handleVolumePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingVolumeRef.current) return;
    dispatchVolume(volumeRatioFromClientX(e.clientX));
  };

  const handleVolumePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingVolumeRef.current) return;
    draggingVolumeRef.current = false;
    setDraggingVolume(false);
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  const handleVolumeKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const current = mutedRef.current ? 0 : volumeRef.current;
    let next: number | null = null;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') next = current + 0.05;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') next = current - 0.05;
    else if (e.key === 'PageUp') next = current + 0.1;
    else if (e.key === 'PageDown') next = current - 0.1;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = 1;
    if (next !== null) {
      e.preventDefault();
      e.stopPropagation();
      dispatchVolume(next);
    }
  };

  const handleScrubPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const dur = clockRef.current.durationMs;
    if (dur <= 0) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    const preview = ratioFromClientX(e.clientX) * dur;
    clockRef.current.isScrubbing = true;
    clockRef.current.scrubPreviewMs = preview;
    setIsScrubbing(true);
    paintProgress(performance.now(), true);
  };

  const handleScrubPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!clockRef.current.isScrubbing) return;
    const dur = clockRef.current.durationMs;
    if (dur <= 0) return;
    clockRef.current.scrubPreviewMs = ratioFromClientX(e.clientX) * dur;
    paintProgress(performance.now(), true);
  };

  const handleScrubPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!clockRef.current.isScrubbing) return;
    const dur = clockRef.current.durationMs;
    const targetMs = Math.max(0, Math.round(ratioFromClientX(e.clientX) * dur));
    clockRef.current.isScrubbing = false;
    clockRef.current.positionMs = targetMs;
    clockRef.current.anchorPositionMs = targetMs;
    clockRef.current.anchorPerfTime = performance.now();
    setIsScrubbing(false);
    paintProgress(performance.now(), true);
    void seekTo(targetMs).catch(() => {});
  };

  // Compact keyboard shortcuts when Miniplayer has focus.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target instanceof HTMLInputElement) return;
      if (e.code === 'Space') {
        e.preventDefault();
        void togglePlayback().catch(() => {});
      } else if (e.key.toLowerCase() === 'm' && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        const nextMuted = !mutedRef.current;
        mutedRef.current = nextMuted;
        setMutedState(nextMuted);
        void setMuted(nextMuted).catch(() => {});
      } else if (e.ctrlKey && e.key === 'ArrowRight') {
        e.preventDefault();
        void playNextTrack().catch(() => {});
      } else if (e.ctrlKey && e.key === 'ArrowLeft') {
        e.preventDefault();
        void playPreviousTrack().catch(() => {});
      } else if (e.ctrlKey && e.key === 'ArrowUp') {
        e.preventDefault();
        dispatchVolume(volumeRef.current + 0.05);
      } else if (e.ctrlKey && e.key === 'ArrowDown') {
        e.preventDefault();
        dispatchVolume(volumeRef.current - 0.05);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const isPlaying = status === 'playing';
  const isLoading = status === 'buffering';
  const volumeLevel = muted ? 0 : volume;
  const volumePercent = Math.round(volumeLevel * 100);
  const isVolumeExpanded = volumeOpen || draggingVolume || volumeFocused;
  const artworkSrc = track?.thumbnailUrl
    ? (sizedArtwork(track.thumbnailUrl, 480) ?? highestArtwork(track.thumbnailUrl) ?? track.thumbnailUrl)
    : null;
  const isDark = theme === 'dark';

  const ambientBackground = isDark
    ? `radial-gradient(125% 90% at 20% 0%, ${rgbStr(backdrop.prim, 0.28)} 0%, transparent 62%), radial-gradient(110% 85% at 85% 100%, ${rgbStr(backdrop.acc, 0.22)} 0%, transparent 65%), rgba(20, 20, 24, 0.86)`
    : `radial-gradient(125% 90% at 20% 0%, ${rgbStr(backdrop.prim, 0.16)} 0%, transparent 62%), radial-gradient(110% 85% at 85% 100%, ${rgbStr(backdrop.acc, 0.14)} 0%, transparent 65%), rgba(245, 245, 248, 0.88)`;

  return (
    <div
      className={`group/mini relative isolate flex h-full w-full flex-col overflow-hidden rounded-[10px] select-none ${
        isDark
          ? 'border border-white/12 text-[var(--systemPrimary)]'
          : 'border border-black/10 text-[var(--systemPrimary)]'
      }`}
    >
      {/* Isolated backdrop-filter layer so scrubber & timestamp updates never trigger full-window re-blur */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 -z-10 rounded-[inherit] transition-[background] duration-500"
        style={{
          background: ambientBackground,
          backdropFilter: 'blur(24px) saturate(185%)',
          WebkitBackdropFilter: 'blur(24px) saturate(185%)',
          transform: 'translateZ(0)',
        }}
      />
      {/* Frameless 8-direction resize handles */}
      <div onPointerDown={startResize('North')} className="fixed inset-x-2 top-0 z-40 h-1 cursor-n-resize" />
      <div onPointerDown={startResize('South')} className="fixed inset-x-2 bottom-0 z-40 h-1 cursor-s-resize" />
      <div onPointerDown={startResize('West')} className="fixed inset-y-2 left-0 z-40 w-1 cursor-w-resize" />
      <div onPointerDown={startResize('East')} className="fixed inset-y-2 right-0 z-40 w-1 cursor-e-resize" />
      <div onPointerDown={startResize('NorthWest')} className="fixed top-0 left-0 z-50 size-2.5 cursor-nw-resize" />
      <div onPointerDown={startResize('NorthEast')} className="fixed top-0 right-0 z-50 size-2.5 cursor-ne-resize" />
      <div onPointerDown={startResize('SouthWest')} className="fixed bottom-0 left-0 z-50 size-2.5 cursor-sw-resize" />
      <div onPointerDown={startResize('SouthEast')} className="fixed right-0 bottom-0 z-50 size-2.5 cursor-se-resize" />

      {/* Auto-Hide Overlay Top Drag Bar & Close Button */}
      <header
        data-tauri-drag-region
        className="group/topbar absolute inset-x-0 top-0 z-30 h-9"
      >
        <div
          className="pointer-events-none absolute inset-x-0 top-0 h-12 bg-gradient-to-b from-black/60 via-black/25 to-transparent opacity-0 transition-opacity duration-200 group-hover/mini:opacity-100 group-focus-within/topbar:opacity-100 group-has-[:focus-visible]/mini:opacity-100"
          aria-hidden="true"
        />
        <div
          data-tauri-drag-region
          className="relative flex h-full items-center justify-between px-3.5 pt-2 opacity-0 transition-opacity duration-200 group-hover/mini:opacity-100 group-focus-within/topbar:opacity-100 group-has-[:focus-visible]/mini:opacity-100"
        >
          <div data-tauri-drag-region className="size-6 shrink-0" />
          <div
            data-tauri-drag-region
            className="flex flex-1 items-center justify-center py-1.5"
          >
            <span
              data-tauri-drag-region
              className="h-1 w-8 rounded-full bg-white/75 shadow-[0_1px_3px_rgba(0,0,0,0.5)]"
              aria-hidden="true"
            />
          </div>
          <button
            type="button"
            data-tauri-drag-region="false"
            onPointerDown={(e) => e.stopPropagation()}
            onClick={handleClose}
            aria-label={t('miniClose')}
            className="inline-flex size-6 shrink-0 items-center justify-center rounded-full text-white/90 drop-shadow-[0_1px_3px_rgba(0,0,0,0.65)] transition-colors hover:bg-[#c42b1c] hover:text-white"
          >
            <X className="size-3.5" strokeWidth={2.2} />
          </button>
        </div>
      </header>

      {/* Full-Bleed Rounded Artwork Stage + Hover Controls Overlay */}
      <div
        className="group/stage relative mx-2.5 mt-2.5 min-h-0 flex-1 overflow-hidden rounded-[10px] bg-[var(--genericJoeColor)] shadow-[0_8px_24px_rgba(0,0,0,0.34)] artwork-stroke"
        onWheel={(e) => {
          e.preventDefault();
          dispatchVolume(volumeRef.current + (e.deltaY < 0 ? 0.05 : -0.05));
        }}
      >
        {artworkSrc ? (
          <img
            key={artworkSrc}
            src={artworkSrc}
            alt={track?.title ?? t('miniTitle')}
            referrerPolicy="no-referrer"
            decoding="async"
            className="size-full object-cover transition-transform duration-300 group-hover/stage:scale-[1.03]"
          />
        ) : (
          <div className="flex size-full flex-col items-center justify-center gap-2 bg-black/25 text-[var(--systemTertiary)]">
            {track ? <Disc3 className="size-12 opacity-65" /> : <LogoMark size={38} />}
          </div>
        )}

        {/* Dark Gradient Scrim + Centered Transport Overlay */}
        <div
          className={`absolute inset-0 bg-black/45 text-white transition-opacity duration-200 ${
            !track || !isPlaying || draggingVolume
              ? 'opacity-100'
              : 'opacity-0 group-hover/stage:opacity-100 focus-within:opacity-100'
          }`}
          style={{
            backgroundImage:
              'radial-gradient(circle at 50% 52%, rgba(0, 0, 0, 0.26) 0%, rgba(0, 0, 0, 0.08) 54%, rgba(0, 0, 0, 0.28) 100%), linear-gradient(to top, rgba(0, 0, 0, 0.56) 0%, rgba(0, 0, 0, 0.14) 50%, rgba(0, 0, 0, 0.30) 100%)',
          }}
        >
          {/* Overlay Top Row: Volume + Open Main Window (offset below auto-hide top drag strip) */}
          <div className="absolute inset-x-2.5 top-8 z-10 flex items-center justify-between gap-2">
            <div
              data-tauri-drag-region="false"
              onPointerDown={(e) => e.stopPropagation()}
              onPointerEnter={() => setVolumeOpen(true)}
              onPointerLeave={() => setVolumeOpen(false)}
              onFocus={() => setVolumeFocused(true)}
              onBlur={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                  setVolumeFocused(false);
                }
              }}
              className={`flex h-8 items-center rounded-full bg-black/50 backdrop-blur-md transition-[padding,gap] duration-150 ${
                isVolumeExpanded ? 'gap-1.5 pl-2.5 pr-3' : 'gap-0 px-1'
              }`}
            >
              <button
                type="button"
                data-tauri-drag-region="false"
                onClick={handleToggleMute}
                aria-label={muted ? t('playerUnmute') : t('playerMute')}
                className="inline-flex size-6 shrink-0 items-center justify-center rounded-full text-white/95 transition-colors hover:bg-white/15 hover:text-white"
              >
                <VolumeIcon level={volumeLevel} size={16} />
              </button>
              <div
                className={`flex h-full items-center transition-[width,opacity] duration-150 ${
                  isVolumeExpanded
                    ? 'w-[76px] overflow-visible opacity-100'
                    : 'pointer-events-none w-0 overflow-hidden opacity-0'
                }`}
              >
                <div
                  role="slider"
                  data-tauri-drag-region="false"
                  aria-label={t('playerVolume')}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={volumePercent}
                  aria-valuetext={`${volumePercent}%`}
                  tabIndex={isVolumeExpanded ? 0 : -1}
                  onPointerDown={handleVolumePointerDown}
                  onPointerMove={handleVolumePointerMove}
                  onPointerUp={handleVolumePointerUp}
                  onPointerCancel={handleVolumePointerUp}
                  onKeyDown={handleVolumeKeyDown}
                  className="group/vol flex h-6 w-full cursor-pointer items-center overflow-visible rounded-full px-1.5 touch-none outline-none focus-visible:ring-1 focus-visible:ring-white/75"
                >
                  <div
                    ref={volumeTrackRef}
                    className="relative h-[3.5px] w-full overflow-visible rounded-full bg-white/30"
                  >
                    <div
                      className="pointer-events-none absolute inset-y-0 left-0 rounded-full bg-white"
                      style={{ width: `${volumeLevel * 100}%` }}
                    />
                    <div
                      className={`pointer-events-none absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white shadow-[0_1px_4px_rgba(0,0,0,0.55)] transition-transform duration-100 ${
                        draggingVolume ? 'scale-110' : 'group-hover/vol:scale-110'
                      }`}
                      style={{ left: `${volumeLevel * 100}%` }}
                    />
                  </div>
                </div>
              </div>
            </div>

            <button
              type="button"
              data-tauri-drag-region="false"
              onPointerDown={(e) => e.stopPropagation()}
              onClick={handleOpenMain}
              aria-label={t('miniOpenMainWindow')}
              className="inline-flex size-8 items-center justify-center rounded-full bg-black/50 text-white/95 backdrop-blur-md transition-colors hover:bg-white/20 hover:text-white active:scale-95"
            >
              <Maximize2 className="size-3.5" strokeWidth={2.2} />
            </button>
          </div>

          {/* Overlay Center Row: Shuffle, Previous, Play/Pause, Next, Repeat */}
          <div className="flex size-full items-center justify-center gap-2 pt-4">
            <button
              type="button"
              onClick={handleToggleShuffle}
              aria-label={t('playerShuffle')}
              aria-pressed={shuffleEnabled}
              className={`relative inline-flex size-8 items-center justify-center rounded-full transition-colors ${
                shuffleEnabled
                  ? 'bg-[#fa2d48]/30 text-[#ff5c72]'
                  : 'text-white/90 hover:bg-white/15 hover:text-white'
              }`}
            >
              <ShuffleIcon
                size={22}
                pulse={shufflePulse}
                className="drop-shadow-[0_1px_4px_rgba(0,0,0,0.65)]"
              />
              {shuffleEnabled && (
                <span
                  className="pointer-events-none absolute bottom-1 left-1/2 size-1 -translate-x-1/2 rounded-full bg-[#ff5c72]"
                  aria-hidden="true"
                />
              )}
            </button>

            <button
              type="button"
              disabled={!track}
              onClick={handlePrevious}
              aria-label={t('playerPrevious')}
              className="inline-flex size-9 items-center justify-center rounded-full text-white transition-transform hover:scale-105 hover:bg-white/15 active:scale-95 disabled:opacity-35"
            >
              <BackwardIcon
                size={24}
                pulse={prevPulse}
                className="drop-shadow-[0_1px_4px_rgba(0,0,0,0.65)]"
              />
            </button>

            <button
              type="button"
              disabled={!track}
              onClick={handleTogglePlayPause}
              aria-label={isLoading ? t('playerLoading') : isPlaying ? t('playerPause') : t('playerPlay')}
              className="inline-flex size-12 items-center justify-center rounded-full bg-white text-black shadow-[0_8px_24px_rgba(0,0,0,0.45)] transition-transform hover:scale-105 active:scale-95 disabled:opacity-45"
            >
              {isLoading ? (
                <Loader2 className="size-5 animate-spin" strokeWidth={2.5} aria-hidden="true" />
              ) : (
                <PlayPauseIcon playing={isPlaying} size={24} />
              )}
            </button>

            <button
              type="button"
              disabled={!track}
              onClick={handleNext}
              aria-label={t('playerNext')}
              className="inline-flex size-9 items-center justify-center rounded-full text-white transition-transform hover:scale-105 hover:bg-white/15 active:scale-95 disabled:opacity-35"
            >
              <ForwardIcon
                size={24}
                pulse={nextPulse}
                className="drop-shadow-[0_1px_4px_rgba(0,0,0,0.65)]"
              />
            </button>

            <button
              type="button"
              onClick={handleCycleRepeat}
              aria-label={
                repeatMode === 'one'
                  ? t('playerRepeatOne')
                  : repeatMode === 'all'
                    ? t('playerRepeatAll')
                    : t('playerRepeat')
              }
              aria-pressed={repeatMode !== 'off'}
              className={`relative inline-flex size-8 items-center justify-center rounded-full transition-colors ${
                repeatMode !== 'off'
                  ? 'bg-[#fa2d48]/30 text-[#ff5c72]'
                  : 'text-white/90 hover:bg-white/15 hover:text-white'
              }`}
            >
              {repeatMode === 'one' ? (
                <RepeatOneIcon
                  size={22}
                  pulse={repeatPulse}
                  className="drop-shadow-[0_1px_4px_rgba(0,0,0,0.65)]"
                />
              ) : (
                <RepeatIcon
                  size={22}
                  pulse={repeatPulse}
                  className="drop-shadow-[0_1px_4px_rgba(0,0,0,0.65)]"
                />
              )}
            </button>
          </div>
        </div>
      </div>

      {/* Interactive Slim Scrubber & Tabular Timestamps */}
      <div className="shrink-0 px-3.5 pt-2.5">
        <div
          ref={scrubberRef}
          role="slider"
          aria-label={t('playerSeekPosition')}
          aria-valuemin={0}
          aria-valuemax={clockRef.current.durationMs}
          tabIndex={0}
          onPointerDown={handleScrubPointerDown}
          onPointerMove={handleScrubPointerMove}
          onPointerUp={handleScrubPointerUp}
          onPointerCancel={() => {
            clockRef.current.isScrubbing = false;
            setIsScrubbing(false);
            paintProgress(performance.now(), true);
          }}
          className="group/scrub flex h-3 cursor-pointer items-center touch-none"
        >
          <div
            className={`w-full overflow-hidden rounded-full bg-[var(--systemQuaternary)] transition-[height] duration-100 [contain:layout_style_paint] ${
              isScrubbing ? 'h-1.5' : 'h-1 group-hover/scrub:h-1.5'
            }`}
          >
            <div
              ref={barRef}
              className="size-full origin-left rounded-full bg-[var(--systemPrimary)]"
              style={{ transform: 'scaleX(0)' }}
            />
          </div>
        </div>
        <div className="flex items-center justify-between text-[10.5px] leading-[13px] font-medium text-[var(--systemSecondary)] tabular-nums">
          <span ref={elapsedRef}>0:00</span>
          <span ref={durationRef}>0:00</span>
        </div>
      </div>

      {/* Footer Metadata + Favorite Button */}
      <footer className="flex shrink-0 items-center justify-between gap-2 px-3.5 pt-1.5 pb-3">
        <div className="min-w-0 flex-1">
          <div className="flex min-w-0 items-center gap-1">
            <p className="truncate text-[13.5px] leading-[17px] font-bold text-[var(--systemPrimary)]">
              {track ? track.title : t('playerNothingPlaying')}
            </p>
            {track?.isExplicit && <ExplicitBadge size={11} />}
          </div>
          <p className="truncate text-[12px] leading-[15px] text-[var(--systemSecondary)]">
            {track ? track.artist : t('playerSelectTrackHint')}
          </p>
        </div>

        <button
          type="button"
          disabled={!track}
          onClick={handleToggleLike}
          aria-label={isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}
          aria-pressed={isLiked}
          className={`inline-flex size-8 shrink-0 items-center justify-center rounded-full transition-colors disabled:opacity-35 ${
            isLiked
              ? 'text-[var(--keyColor)] hover:bg-[var(--keyColor)]/12'
              : 'text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]'
          }`}
        >
          <Heart size={17} strokeWidth={2.1} className={isLiked ? 'fill-current' : undefined} />
        </button>
      </footer>
    </div>
  );
}
