import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  Activity,
  Disc3,
  FastForward,
  ListEnd,
  ListOrdered,
  ListStart,
  Maximize2,
  MessageSquareQuote,
  MoreHorizontal,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Rewind,
  Shuffle,
  Star,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { sizedArtwork } from '@/lib/artwork';
import { formatAudioBadge, formatTimeMs } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const VOLUME_LEAVE_GRACE_MS = 450;

function loadFavorites(): Set<string> {
  if (typeof window === 'undefined') return new Set();
  try {
    const raw = window.localStorage.getItem('bitchord-favorites');
    if (!raw) return new Set();
    return new Set(JSON.parse(raw) as string[]);
  } catch {
    return new Set();
  }
}

function saveFavorites(favs: Set<string>): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem('bitchord-favorites', JSON.stringify([...favs]));
  } catch {
    // Ignore storage quota errors.
  }
}

export function PlayerBar() {
  const playback = usePlayerStore((s) => s.playback);
  const queue = usePlayerStore((s) => s.queue);
  const displayPositionMs = usePlayerStore((s) => s.displayPositionMs);
  const sidePanel = usePlayerStore((s) => s.sidePanel);
  const toggleSidePanel = usePlayerStore((s) => s.toggleSidePanel);
  const setNowPlayingOpen = usePlayerStore((s) => s.setNowPlayingOpen);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);

  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const nextTrack = usePlayerStore((s) => s.nextTrack);
  const previousTrack = usePlayerStore((s) => s.previousTrack);
  const seek = usePlayerStore((s) => s.seek);
  const setScrubbing = usePlayerStore((s) => s.setScrubbing);
  const changeVolume = usePlayerStore((s) => s.changeVolume);
  const toggleMute = usePlayerStore((s) => s.toggleMute);
  const cycleRepeat = usePlayerStore((s) => s.cycleRepeat);
  const toggleQueueShuffle = usePlayerStore((s) => s.toggleQueueShuffle);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);

  const [volumeOpen, setVolumeOpen] = useState(false);
  const [draggingVolume, setDraggingVolume] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [menuPos, setMenuPos] = useState<{ right: number; bottom: number } | null>(null);
  const [pressed, setPressed] = useState(false);
  const [favorites, setFavorites] = useState<Set<string>>(() => loadFavorites());

  const volumeLeaveTimer = useRef<number | null>(null);
  const actionsRowRef = useRef<HTMLDivElement>(null);
  const menuBtnRef = useRef<HTMLButtonElement>(null);
  const menuPortalRef = useRef<HTMLDivElement>(null);

  const track = playback.currentTrack;
  const isPlaying = playback.status === 'playing';
  const durationMs = playback.durationMs || track?.durationMs || 0;
  const progressRatio = durationMs > 0 ? Math.min(1, Math.max(0, displayPositionMs / durationMs)) : 0;
  const volumeLevel = playback.muted ? 0 : playback.volume;
  const qualityBadge = formatAudioBadge(playback.audioFormat);
  const isLossless = Boolean(playback.audioFormat?.isLossless);
  const isHiRes = Boolean(playback.audioFormat?.isHiRes);
  const isFavorited = Boolean(track && favorites.has(track.videoId));

  const openVolume = () => {
    if (volumeLeaveTimer.current !== null) {
      window.clearTimeout(volumeLeaveTimer.current);
      volumeLeaveTimer.current = null;
    }
    setMenuOpen(false);
    setVolumeOpen(true);
  };

  const scheduleCloseVolume = () => {
    if (draggingVolume) return;
    if (volumeLeaveTimer.current !== null) {
      window.clearTimeout(volumeLeaveTimer.current);
    }
    volumeLeaveTimer.current = window.setTimeout(() => {
      setVolumeOpen(false);
      volumeLeaveTimer.current = null;
    }, VOLUME_LEAVE_GRACE_MS);
  };

  useEffect(() => {
    return () => {
      if (volumeLeaveTimer.current !== null) {
        window.clearTimeout(volumeLeaveTimer.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!draggingVolume) return;
    const stop = () => setDraggingVolume(false);
    window.addEventListener('pointerup', stop);
    window.addEventListener('pointercancel', stop);
    return () => {
      window.removeEventListener('pointerup', stop);
      window.removeEventListener('pointercancel', stop);
    };
  }, [draggingVolume]);

  // Close track context menu on outside click, resize, or Escape
  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (
        menuPortalRef.current &&
        !menuPortalRef.current.contains(target) &&
        menuBtnRef.current &&
        !menuBtnRef.current.contains(target)
      ) {
        setMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    const onResize = () => setMenuOpen(false);
    window.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
  }, [menuOpen]);

  const toggleMenu = () => {
    if (menuOpen) {
      setMenuOpen(false);
      return;
    }
    const rect = menuBtnRef.current?.getBoundingClientRect();
    if (rect) {
      setMenuPos({
        right: Math.max(12, window.innerWidth - rect.right),
        bottom: window.innerHeight - rect.top + 14,
      });
    }
    setMenuOpen(true);
  };

  // Non-passive mouse-wheel volume adjustment over the speaker/slider area
  useEffect(() => {
    const el = actionsRowRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!volumeOpen && !(e.target as HTMLElement | null)?.closest('[data-volume-trigger]')) {
        return;
      }
      e.preventDefault();
      openVolume();
      const step = e.deltaY < 0 ? 0.05 : -0.05;
      const current = usePlayerStore.getState().playback.volume;
      usePlayerStore.getState().changeVolume(Math.min(1, Math.max(0, current + step)));
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [volumeOpen]);

  const toggleFavorite = () => {
    if (!track) return;
    setFavorites((prev) => {
      const next = new Set(prev);
      if (next.has(track.videoId)) next.delete(track.videoId);
      else next.add(track.videoId);
      saveFavorites(next);
      return next;
    });
  };

  const handleScrubPointer = (e: React.MouseEvent<HTMLDivElement>) => {
    if (durationMs <= 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    seek(ratio * durationMs);
  };

  const actionBtn =
    'grid h-7 w-7 place-items-center rounded-[7px] text-[var(--systemSecondary)] transition-all duration-150 hover:text-[var(--systemPrimary)]';
  const fadeOnVolume = volumeOpen
    ? 'pointer-events-none invisible opacity-0'
    : 'visible opacity-100';

  return (
    <div
      className="pointer-events-none fixed bottom-5 left-[var(--sidebar-width)] z-30 flex justify-center px-5 transition-[right] duration-300"
      style={{
        right: sidePanel ? 'var(--sidepanel-width)' : '0px',
        transitionTimingFunction: 'var(--ease-out-panel)',
      }}
    >
      <div
        role="region"
        aria-label="Player"
        onPointerDown={(e) => {
          if (!track) return;
          if ((e.target as HTMLElement).closest('button, a, input, [data-scrubber]')) return;
          setPressed(true);
        }}
        onPointerUp={() => setPressed(false)}
        onPointerCancel={() => setPressed(false)}
        onPointerLeave={() => setPressed(false)}
        onClick={(e) => {
          if (!track) return;
          if ((e.target as HTMLElement).closest('button, a, input, [data-scrubber]')) return;
          setPressed(false);
          setNowPlayingOpen(true);
        }}
        style={{
          transform: pressed ? 'scale(0.986)' : undefined,
          transition: 'transform 0.24s var(--spring-soft)',
        }}
        className={`glass-pill pointer-events-auto relative grid h-[var(--player-pill-height)] w-full max-w-[var(--player-pill-max-width)] grid-cols-[172px_minmax(180px,1fr)_auto] items-center gap-3 rounded-full px-4 ${
          track ? 'cursor-pointer' : ''
        }`}
      >
        {/* Left: Clean Apple Music / BitChord Transport Controls (no white circle) */}
        <div className="flex items-center justify-between pr-1">
          <button
            type="button"
            onClick={toggleQueueShuffle}
            aria-label="Shuffle"
            aria-pressed={queue.shuffleEnabled}
            className={`grid h-7 w-7 place-items-center rounded-[7px] transition-colors ${
              queue.shuffleEnabled
                ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            <Shuffle className="h-[15px] w-[15px]" />
          </button>

          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={previousTrack}
              disabled={!track}
              aria-label="Previous track"
              className="grid h-8 w-8 place-items-center rounded-full text-[var(--systemPrimary)] transition-transform hover:scale-105 active:scale-90 disabled:opacity-40"
            >
              <Rewind className="h-[19px] w-[19px] fill-current" />
            </button>

            <button
              type="button"
              onClick={togglePlayPause}
              disabled={!track}
              aria-label={isPlaying ? 'Pause' : 'Play'}
              className="grid h-8 w-8 place-items-center rounded-full text-[var(--systemPrimary)] transition-transform hover:scale-105 active:scale-90 disabled:opacity-40"
            >
              {isPlaying ? (
                <Pause className="h-[22px] w-[22px] fill-current" />
              ) : (
                <Play className="ml-0.5 h-[22px] w-[22px] fill-current" />
              )}
            </button>

            <button
              type="button"
              onClick={nextTrack}
              disabled={!track}
              aria-label="Next track"
              className="grid h-8 w-8 place-items-center rounded-full text-[var(--systemPrimary)] transition-transform hover:scale-105 active:scale-90 disabled:opacity-40"
            >
              <FastForward className="h-[19px] w-[19px] fill-current" />
            </button>
          </div>

          <button
            type="button"
            onClick={cycleRepeat}
            aria-label={`Repeat mode: ${queue.repeatMode}`}
            aria-pressed={queue.repeatMode !== 'off'}
            className={`grid h-7 w-7 place-items-center rounded-[7px] transition-colors ${
              queue.repeatMode !== 'off'
                ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            {queue.repeatMode === 'one' ? (
              <Repeat1 className="h-[15px] w-[15px]" />
            ) : (
              <Repeat className="h-[15px] w-[15px]" />
            )}
          </button>
        </div>

        {/* Center: LCD Artwork + Metadata + Full-Width Bottom Scrubber (or clean BitChord emblem when idle) */}
        {track ? (
          <div className="group/lcd relative flex h-full min-w-0 flex-col justify-center">
            <div className="flex min-w-0 items-center gap-2.5 pb-1">
              <button
                type="button"
                onClick={() => setNowPlayingOpen(true)}
                aria-label="Open Full-Screen Now Playing"
                className="group/art relative flex h-[34px] w-[34px] shrink-0 items-center justify-center overflow-hidden rounded-[6px] bg-[var(--systemQuaternary)]"
              >
                {track.thumbnailUrl ? (
                  <img
                    src={sizedArtwork(track.thumbnailUrl, 60) ?? track.thumbnailUrl}
                    alt={track.title}
                    referrerPolicy="no-referrer"
                    className="h-full w-full object-cover"
                  />
                ) : (
                  <Disc3 className="h-4 w-4 text-[var(--systemSecondary)]" />
                )}
                <span className="absolute inset-0 flex items-center justify-center bg-black/50 opacity-0 transition-opacity group-hover/art:opacity-100">
                  <Maximize2 className="h-3.5 w-3.5 text-white" />
                </span>
              </button>

              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setNowPlayingOpen(true)}
                    className="truncate text-left text-[13px] leading-[16px] font-semibold text-[var(--systemPrimary)] hover:underline"
                  >
                    {track.title}
                  </button>

                  {playback.audioFormat && (
                    <button
                      type="button"
                      onClick={() => setStatsOpen(true)}
                      title="Audio Pipeline / Stats for Nerds"
                      className={`tabular-nums shrink-0 rounded-full px-1.5 py-px text-[9.5px] leading-[13px] font-semibold transition-colors ${
                        isHiRes
                          ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)] ring-1 ring-[var(--keyColor)]/35'
                          : isLossless
                            ? 'bg-[var(--systemGreen)]/15 text-[var(--systemGreen)] ring-1 ring-[var(--systemGreen)]/30'
                            : 'bg-[var(--systemQuinary)] text-[var(--systemTertiary)] ring-1 ring-[var(--labelDivider)] hover:text-[var(--systemPrimary)]'
                      }`}
                    >
                      {qualityBadge}
                    </button>
                  )}
                </div>

                <div className="flex items-center justify-between gap-2">
                  <span className="truncate text-[12px] leading-[15px] font-medium text-[var(--systemSecondary)]">
                    {track.artist}
                  </span>
                  {durationMs > 0 && (
                    <span className="tabular-nums hidden shrink-0 text-[10px] font-semibold text-[var(--systemTertiary)] group-hover/lcd:inline">
                      {formatTimeMs(displayPositionMs)} / {formatTimeMs(durationMs)}
                    </span>
                  )}
                </div>
              </div>
            </div>

            {/* Full-width bottom scrubber spanning under artwork + text */}
            <div
              data-scrubber
              role="slider"
              aria-label="Playback progress"
              aria-valuemin={0}
              aria-valuemax={durationMs}
              aria-valuenow={Math.round(displayPositionMs)}
              tabIndex={0}
              onClick={handleScrubPointer}
              onMouseDown={() => setScrubbing(true)}
              onMouseUp={() => setScrubbing(false)}
              className="absolute right-0 bottom-[5px] left-0 flex h-2.5 cursor-pointer items-end"
            >
              <div className="h-[2px] w-full overflow-hidden rounded-full bg-[var(--systemQuaternary)] transition-[height] duration-150 group-hover/lcd:h-[4px]">
                <div
                  className="h-full rounded-full bg-[var(--systemPrimary)]/90 transition-[width] duration-75"
                  style={{ width: `${progressRatio * 100}%` }}
                />
              </div>
            </div>
          </div>
        ) : (
          <div className="flex h-full items-center justify-center text-[var(--systemTertiary)]" aria-hidden="true">
            <svg viewBox="0 0 28 22" className="h-5 w-6 fill-none stroke-current" strokeWidth="2.4" strokeLinecap="round">
              <path d="M5 4.5C9.5 7.5 18.5 7.5 23 4.5" />
              <path d="M3.5 10.5C9 14 19 14 24.5 10.5" />
              <path d="M5 16.5C9.5 19.5 18.5 19.5 23 16.5" />
            </svg>
          </div>
        )}

        {/* Right: Actions Row with Inline Volume Slider Overlay (Web BitChord style) */}
        <div
          ref={actionsRowRef}
          onMouseLeave={scheduleCloseVolume}
          className="relative flex items-center gap-1"
        >
          {/* Inline Volume Slider slides over Favorite / More / Lyrics / Queue */}
          <div
            data-volume-trigger
            onMouseEnter={openVolume}
            className={`absolute top-1/2 right-[34px] z-10 flex h-8 w-[124px] -translate-y-1/2 items-center transition-all duration-200 ${
              volumeOpen
                ? 'pointer-events-auto translate-x-0 opacity-100'
                : 'pointer-events-none translate-x-2 opacity-0'
            }`}
          >
            <div className="relative flex h-4 w-full items-center">
              <div className="h-[4px] w-full overflow-hidden rounded-full bg-[var(--systemQuaternary)]">
                <div
                  className="h-full rounded-full bg-white"
                  style={{ width: `${volumeLevel * 100}%` }}
                />
              </div>
              <div
                className="pointer-events-none absolute top-1/2 h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white shadow-[0_1px_6px_rgba(0,0,0,0.45)]"
                style={{ left: `${volumeLevel * 100}%` }}
              />
              <input
                type="range"
                min={0}
                max={1}
                step={0.01}
                value={volumeLevel}
                tabIndex={volumeOpen ? 0 : -1}
                onPointerDown={() => setDraggingVolume(true)}
                onChange={(e) => changeVolume(parseFloat(e.target.value))}
                aria-label="Volume"
                className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
              />
            </div>
          </div>

          {/* Favorite Star & More (...) Menu: only shown when a track is loaded */}
          {track && (
            <>
              <button
                type="button"
                onClick={toggleFavorite}
                aria-label={isFavorited ? 'Unfavorite' : 'Favorite'}
                aria-pressed={isFavorited}
                className={`${actionBtn} ${fadeOnVolume} ${
                  isFavorited ? 'text-[var(--keyColor)] hover:text-[var(--keyColor)]' : ''
                }`}
              >
                <Star className={`h-[16px] w-[16px] ${isFavorited ? 'fill-current' : ''}`} />
              </button>

              <div className={`relative ${fadeOnVolume}`}>
                <button
                  ref={menuBtnRef}
                  type="button"
                  onClick={toggleMenu}
                  aria-label="More track actions"
                  aria-expanded={menuOpen}
                  className={actionBtn}
                >
                  <MoreHorizontal className="h-[17px] w-[17px]" />
                </button>
              </div>
            </>
          )}

          {/* Lyrics (Apple Music Quote Bubble Icon) */}
          <button
            type="button"
            onClick={() => toggleSidePanel('lyrics')}
            aria-label="Toggle Lyrics panel"
            aria-pressed={sidePanel === 'lyrics'}
            className={`${actionBtn} ${fadeOnVolume} ${
              sidePanel === 'lyrics'
                ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                : ''
            }`}
          >
            <MessageSquareQuote className="h-[16px] w-[16px]" />
          </button>

          {/* Queue (Up Next) */}
          <button
            type="button"
            onClick={() => toggleSidePanel('queue')}
            aria-label="Toggle Queue panel"
            aria-pressed={sidePanel === 'queue'}
            className={`${actionBtn} ${fadeOnVolume} ${
              sidePanel === 'queue'
                ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                : ''
            }`}
          >
            <ListOrdered className="h-[16px] w-[16px]" />
          </button>

          {/* Speaker Button (hover slides inline volume bar in) */}
          <button
            type="button"
            data-volume-trigger
            onClick={toggleMute}
            onMouseEnter={openVolume}
            onFocus={openVolume}
            aria-label={playback.muted ? 'Unmute' : 'Mute'}
            aria-pressed={playback.muted}
            className={actionBtn}
          >
            {playback.muted || playback.volume === 0 ? (
              <VolumeX className="h-[17px] w-[17px]" />
            ) : (
              <Volume2 className="h-[17px] w-[17px]" />
            )}
          </button>
        </div>
      </div>

      {/* Portal menu outside .glass-pill so backdrop-filter blurs the page behind it identically to PlayerBar */}
      {menuOpen &&
        track &&
        menuPos &&
        createPortal(
          <div
            ref={menuPortalRef}
            role="menu"
            style={{ right: `${menuPos.right}px`, bottom: `${menuPos.bottom}px` }}
            className="glass-pill fixed z-50 w-[204px] rounded-[14px] p-1.5 text-[13px] text-[var(--systemPrimary)]"
          >
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                queueNext(track);
                setMenuOpen(false);
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <ListStart className="h-4 w-4 text-[var(--systemSecondary)]" />
              <span>Play Next</span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                queueEnd(track);
                setMenuOpen(false);
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <ListEnd className="h-4 w-4 text-[var(--systemSecondary)]" />
              <span>Add to Queue</span>
            </button>

            <div className="my-1 border-t border-[var(--vibrantDivider)]" />

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                toggleFavorite();
                setMenuOpen(false);
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <Star
                className={`h-4 w-4 ${
                  isFavorited
                    ? 'fill-[var(--keyColor)] text-[var(--keyColor)]'
                    : 'text-[var(--systemSecondary)]'
                }`}
              />
              <span>{isFavorited ? 'Unfavorite' : 'Favorite'}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setStatsOpen(true);
                setMenuOpen(false);
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <Activity className="h-4 w-4 text-[var(--systemSecondary)]" />
              <span>Stats for Nerds</span>
            </button>
          </div>,
          document.body,
        )}
    </div>
  );
}
