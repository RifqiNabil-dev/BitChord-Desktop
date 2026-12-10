import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  Activity,
  Disc3,
  Heart,
  ListEnd,
  ListStart,
  Loader2,
  Maximize2,
  MoreHorizontal,
  User,
} from 'lucide-react';
import { ClickableArtists } from '@/components/CatalogShelfView';
import { LogoMark } from '@/components/icons/LogoMark';
import {
  BackwardIcon,
  ExplicitBadge,
  ForwardIcon,
  LyricsActiveIcon,
  LyricsIcon,
  PlayPauseIcon,
  RepeatIcon,
  RepeatOneIcon,
  ShuffleIcon,
  UpNextIcon,
  VolumeIcon,
} from '@/components/icons/Transport';
import {
  useLikedSongsQuery,
  useToggleLikedTrackMutation,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { useProgressRefs } from '@/hooks/useProgressRefs';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatAudioBadge } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const VOLUME_LEAVE_GRACE_MS = 450;

const controlBtn =
  'inline-flex items-center justify-center rounded-[6px] leading-none transition-colors disabled:opacity-40';
const toggleBtn = `${controlBtn} size-7 text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)] aria-pressed:bg-[var(--systemQuinary)] aria-pressed:text-[var(--systemPrimary)]`;
const transportBtn = `${controlBtn} size-7 text-[var(--systemPrimary)]`;
const actionBtnBase =
  'h-7 w-6 items-center justify-center rounded-[6px] leading-none text-[var(--systemSecondary)] transition-colors hover:text-[var(--systemPrimary)] aria-pressed:bg-[var(--systemQuinary)] aria-pressed:text-[var(--systemPrimary)]';
const actionBtn = `inline-flex ${actionBtnBase}`;

export function PlayerBar() {
  const { t } = useI18n();
  const playback = usePlayerStore((s) => s.playback);
  const volume = usePlayerStore((s) => s.volume);
  const muted = usePlayerStore((s) => s.muted);
  const queue = usePlayerStore((s) => s.queue);
  const isShuffled = usePlayerStore((s) => s.isShuffled);
  const sidePanel = usePlayerStore((s) => s.sidePanel);
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const toggleSidePanel = usePlayerStore((s) => s.toggleSidePanel);
  const setNowPlayingOpen = usePlayerStore((s) => s.setNowPlayingOpen);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const prevPulse = usePlayerStore((s) => s.prevPulse);
  const nextPulse = usePlayerStore((s) => s.nextPulse);
  const { data: authStatus } = useYouTubeAuthQuery();
  const signedIn = Boolean(authStatus?.signedIn);
  const { data: remoteLikedSongs = [] } = useLikedSongsQuery(signedIn);
  const toggleLikedMutation = useToggleLikedTrackMutation();

  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const nextTrack = usePlayerStore((s) => s.nextTrack);
  const previousTrack = usePlayerStore((s) => s.previousTrack);
  const seek = usePlayerStore((s) => s.seek);
  const setScrubbing = usePlayerStore((s) => s.setScrubbing);
  const isScrubbing = usePlayerStore((s) => s.isScrubbing);
  const changeVolume = usePlayerStore((s) => s.changeVolume);
  const toggleMute = usePlayerStore((s) => s.toggleMute);
  const cycleRepeat = usePlayerStore((s) => s.cycleRepeat);
  const toggleShuffle = usePlayerStore((s) => s.toggleShuffle);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const openArtist = usePlayerStore((s) => s.openArtist);

  const [volumeOpen, setVolumeOpen] = useState(false);
  const [draggingVolume, setDraggingVolume] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [menuPos, setMenuPos] = useState<{ right: number; bottom: number } | null>(null);
  const [pressed, setPressed] = useState(false);
  const [shufflePulse, setShufflePulse] = useState(0);
  const [repeatPulse, setRepeatPulse] = useState(0);

  const volumeLeaveTimer = useRef<number | null>(null);
  const actionsRowRef = useRef<HTMLDivElement>(null);
  const menuBtnRef = useRef<HTMLButtonElement>(null);
  const menuPortalRef = useRef<HTMLDivElement>(null);
  const scrubberRef = useRef<HTMLDivElement>(null);

  const track = playback.currentTrack;
  const isPlaying = playback.status === 'playing';
  const isLoading = playback.status === 'buffering';
  const durationMs = playback.durationMs || track?.durationMs || 0;
  const volumeLevel = muted ? 0 : volume;
  const qualityBadge = formatAudioBadge(playback.audioFormat);
  const isLossless = Boolean(playback.audioFormat?.isLossless);
  const isHiRes = Boolean(playback.audioFormat?.isHiRes);
  const isLiked = Boolean(
    track &&
      (signedIn
        ? remoteLikedSongs.some((t) => t.videoId === track.videoId)
        : favoriteTracks.some((t) => t.videoId === track.videoId)),
  );
  const handleToggleLike = () => {
    if (!track) return;
    toggleLikedMutation.mutate({ track, nextLiked: !isLiked, signedIn });
  };

  const { barRef, elapsedRef, remainingRef } = useProgressRefs({
    playing: isPlaying,
    enabled: Boolean(track) && !nowPlayingOpen,
    fallbackDurationMs: durationMs,
  });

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
      const current = usePlayerStore.getState().volume;
      usePlayerStore.getState().changeVolume(Math.min(1, Math.max(0, current + step)));
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [volumeOpen]);

  const ratioFromClientX = (clientX: number) => {
    const rect = scrubberRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return 0;
    return Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
  };

  const handleScrubPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (durationMs <= 0) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    const ratio = ratioFromClientX(e.clientX);
    setScrubbing(true, ratio * durationMs);
  };

  const handleScrubPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isScrubbing || durationMs <= 0) return;
    const ratio = ratioFromClientX(e.clientX);
    setScrubbing(true, ratio * durationMs);
  };

  const handleScrubPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isScrubbing || durationMs <= 0) return;
    const ratio = ratioFromClientX(e.clientX);
    seek(ratio * durationMs);
  };

  const fadeOnVolume = volumeOpen
    ? 'pointer-events-none opacity-0 transition-opacity'
    : 'opacity-100 transition-opacity';

  return (
    <div
      data-panel-open={sidePanel !== null}
      className="@container pointer-events-none absolute right-0 bottom-[var(--player-bottom-offset)] left-[var(--web-navigation-width)] z-30 flex justify-center px-5 duration-[var(--duration-panel)] ease-[var(--ease-out-panel)] min-[1280px]:transition-transform min-[1280px]:will-change-transform min-[1280px]:data-[panel-open=true]:-translate-x-[calc(var(--side-panel-width)/2)] max-[1279px]:transition-[padding-inline-end] max-[1279px]:data-[panel-open=true]:pe-[calc(var(--side-panel-width)+20px)]"
    >
      <div className="relative h-[var(--player-pill-height)] w-fit min-w-[min(520px,100%)] max-w-[min(668px,100%)] rounded-full">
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
          className={`glass-pill group/pill pointer-events-auto relative size-full rounded-full px-3 @[540px]:px-4 ${
            track ? 'cursor-pointer' : ''
          }`}
        >
          <div className="grid size-full grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-2">
            {/* Left: Apple Music Transport Controls */}
            <div className="flex h-full shrink-0 -translate-y-px items-center gap-0.5 @[540px]:gap-3">
              <button
                type="button"
                className={`${controlBtn} pointer-events-auto relative size-7 ${
                  isShuffled
                    ? 'bg-[#fa2d48]/15 text-[#fa2d48] hover:text-[#fa2d48]'
                    : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
                }`}
                aria-label={t('playerShuffle')}
                aria-pressed={isShuffled}
                onPointerDown={(e) => e.stopPropagation()}
                onClick={(e) => {
                  e.stopPropagation();
                  setShufflePulse((n) => n + 1);
                  void toggleShuffle();
                }}
              >
                <ShuffleIcon size={28} pulse={shufflePulse} />
                {isShuffled && (
                  <span
                    className="pointer-events-none absolute bottom-0.5 left-1/2 h-1 w-1 -translate-x-1/2 rounded-full bg-[#fa2d48]"
                    aria-hidden="true"
                  />
                )}
              </button>

              <div className="flex items-center gap-0.5 @[540px]:gap-1.5">
                <button
                  type="button"
                  className={transportBtn}
                  disabled={!track}
                  aria-label={t('playerPrevious')}
                  onClick={previousTrack}
                >
                  <BackwardIcon size={26} pulse={prevPulse} />
                </button>
                <button
                  type="button"
                  className={transportBtn}
                  disabled={!track}
                  aria-label={isLoading ? t('playerLoading') : isPlaying ? t('playerPause') : t('playerPlay')}
                  onClick={togglePlayPause}
                >
                  {isLoading ? (
                    <Loader2 size={20} strokeWidth={2.4} className="animate-spin" aria-hidden="true" />
                  ) : (
                    <PlayPauseIcon playing={isPlaying} size={28} />
                  )}
                </button>
                <button
                  type="button"
                  className={transportBtn}
                  disabled={!track}
                  aria-label={t('playerNext')}
                  onClick={nextTrack}
                >
                  <ForwardIcon size={26} pulse={nextPulse} />
                </button>
              </div>

              <button
                type="button"
                className={toggleBtn}
                aria-label={
                  queue.repeatMode === 'one'
                    ? t('playerRepeatOne')
                    : queue.repeatMode === 'all'
                      ? t('playerRepeatAll')
                      : t('playerRepeat')
                }
                aria-pressed={queue.repeatMode !== 'off'}
                onClick={() => {
                  setRepeatPulse((n) => n + 1);
                  cycleRepeat();
                }}
              >
                {queue.repeatMode === 'one' ? (
                  <RepeatOneIcon size={28} pulse={repeatPulse} />
                ) : (
                  <RepeatIcon size={28} pulse={repeatPulse} />
                )}
              </button>
            </div>

            {/* Center: Upstream LCD (Artwork + Metadata + Dynamic Audio Quality Pill + Scrubber) */}
            <div className="h-full min-w-0 overflow-hidden px-1 @[540px]:px-2">
              {!track ? (
                <div className="grid h-full place-items-center text-[var(--systemTertiary)]">
                  <LogoMark size={26} />
                </div>
              ) : (
                <div className="group/lcd relative grid h-full grid-cols-[34px_minmax(0,1fr)] items-center gap-x-2 pb-1">
                  <button
                    type="button"
                    onClick={() => setNowPlayingOpen(true)}
                    aria-label={t('playerOpenFullScreen')}
                    className="group/art relative block size-[34px] overflow-hidden rounded-[6px] bg-[var(--genericJoeColor)]"
                  >
                    {track.thumbnailUrl ? (
                      <img
                        key={track.thumbnailUrl}
                        src={sizedArtwork(track.thumbnailUrl, 48) ?? track.thumbnailUrl}
                        alt={track.title}
                        referrerPolicy="no-referrer"
                        decoding="async"
                        className="size-full object-cover"
                      />
                    ) : (
                      <div className="grid size-full place-items-center text-[var(--systemSecondary)]">
                        <Disc3 size={16} />
                      </div>
                    )}
                    <span
                      className="absolute inset-0 grid place-items-center bg-black/50 text-white opacity-0 transition-opacity duration-200 group-hover/pill:opacity-100"
                      aria-hidden="true"
                    >
                      <Maximize2 size={14} strokeWidth={2.25} />
                    </span>
                  </button>

                  <div
                    className={`flex min-w-0 flex-col transition-[filter,opacity] group-has-[[data-scrubber]:hover]/lcd:opacity-30 group-has-[[data-scrubber]:hover]/lcd:blur-[3px] ${
                      isScrubbing ? 'opacity-30 blur-[3px]' : ''
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => {
                          if (track.albumId) {
                            openAlbum(track.albumId, {
                              title: track.albumName ?? undefined,
                              thumbnailUrl: track.thumbnailUrl,
                            });
                          } else {
                            setNowPlayingOpen(true);
                          }
                        }}
                        className="min-w-0 truncate text-left type-body-emphasized text-[var(--systemPrimary)] hover:underline"
                      >
                        {track.title}
                      </button>
                      {track.isExplicit && <ExplicitBadge size={11} />}
                      {playback.audioFormat && (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            setStatsOpen(true);
                          }}
                          title="Audio Pipeline • Stats for Nerds"
                          className={`hidden @[540px]:inline-flex items-center tabular-nums shrink-0 rounded-full px-1.5 py-px text-[9.5px] leading-[13px] font-semibold transition-colors ${
                            isHiRes
                              ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)] ring-1 ring-[var(--keyColor)]/35 hover:bg-[var(--keyColor)]/30'
                              : isLossless
                                ? 'bg-[var(--systemGreen)]/15 text-[var(--systemGreen)] ring-1 ring-[var(--systemGreen)]/30 hover:bg-[var(--systemGreen)]/25'
                                : 'bg-[var(--systemQuinary)] text-[var(--systemSecondary)] ring-1 ring-[var(--labelDivider)] hover:text-[var(--systemPrimary)]'
                          }`}
                        >
                          {qualityBadge}
                        </button>
                      )}
                    </div>

                    <div className="truncate type-callout-medium text-[var(--systemSecondary)]">
                      <ClickableArtists artists={track.artists} fallback={track.artist} />
                    </div>
                  </div>

                  {/* Scrubber along bottom of LCD (DOM-ref driven, zero React setState per frame) */}
                  <div
                    ref={scrubberRef}
                    data-scrubber
                    data-dragging={isScrubbing || undefined}
                    role="slider"
                    aria-label="Playback progress"
                    aria-valuemin={0}
                    aria-valuemax={durationMs}
                    tabIndex={0}
                    onPointerDown={handleScrubPointerDown}
                    onPointerMove={handleScrubPointerMove}
                    onPointerUp={handleScrubPointerUp}
                    onPointerCancel={() => setScrubbing(false)}
                    className="group/scrub absolute inset-x-0 bottom-0 h-3.5 cursor-pointer touch-none"
                  >
                    <span
                      ref={elapsedRef}
                      className={`pointer-events-none absolute bottom-[11px] left-0 text-[11px] leading-[13px] font-semibold tabular-nums text-[var(--systemPrimary)] transition-opacity ${
                        isScrubbing ? 'opacity-100' : 'opacity-0 group-hover/scrub:opacity-100'
                      }`}
                    >
                      0:00
                    </span>
                    <span
                      ref={remainingRef}
                      className={`pointer-events-none absolute right-0 bottom-[11px] text-[11px] leading-[13px] font-semibold tabular-nums text-[var(--systemPrimary)] transition-opacity ${
                        isScrubbing ? 'opacity-100' : 'opacity-0 group-hover/scrub:opacity-100'
                      }`}
                    >
                      -0:00
                    </span>
                    <div
                      className={`absolute inset-x-0 overflow-hidden rounded-[1px] bg-[var(--systemQuaternary)] transition-[height,bottom] duration-100 ease-in ${
                        isScrubbing
                          ? 'bottom-[5px] h-1'
                          : 'bottom-1.5 h-0.5 group-hover/scrub:bottom-[5px] group-hover/scrub:h-1'
                      }`}
                      aria-hidden="true"
                    >
                      <div
                        ref={barRef}
                        className="relative size-full origin-left bg-[var(--systemSecondary)] will-change-transform"
                        style={{ transform: 'scaleX(0)' }}
                      />
                    </div>
                  </div>
                </div>
              )}
            </div>

            {/* Right: Actions Row + Inline Hover Volume Control */}
            <div
              ref={actionsRowRef}
              onPointerEnter={() => {
                if (volumeLeaveTimer.current !== null) {
                  window.clearTimeout(volumeLeaveTimer.current);
                  volumeLeaveTimer.current = null;
                }
              }}
              onPointerLeave={scheduleCloseVolume}
              className="relative flex h-full shrink-0 -translate-y-px items-center justify-end gap-1 @[540px]:gap-[9px]"
            >
              {/* Inline Volume Slider */}
              <div
                data-volume-trigger
                onPointerEnter={openVolume}
                className={`group/volhit absolute top-1/2 right-7 -mt-4 flex h-8 w-20 items-center transition-[opacity,transform] duration-150 @[460px]:w-24 @[540px]:right-[33px] ${
                  volumeOpen
                    ? 'pointer-events-auto translate-x-0 opacity-100'
                    : 'pointer-events-none translate-x-2 opacity-0'
                }`}
              >
                <div
                  className={`relative w-full overflow-hidden rounded-full bg-[var(--systemQuaternary)] transition-[height] duration-120 ease-in ${
                    draggingVolume ? 'h-2' : 'h-1 group-hover/volhit:h-2'
                  }`}
                  aria-hidden="true"
                >
                  <div
                    className={`size-full origin-left transition-[background-color] duration-120 ease-in ${
                      draggingVolume
                        ? 'bg-[var(--systemPrimary)]'
                        : 'bg-[var(--systemSecondary)] group-hover/volhit:bg-[var(--systemPrimary)]'
                    }`}
                    style={{ transform: `scaleX(${volumeLevel})` }}
                  />
                </div>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={volumeLevel}
                  aria-label="Volume"
                  tabIndex={volumeOpen ? 0 : -1}
                  onPointerDown={() => setDraggingVolume(true)}
                  onChange={(e) => changeVolume(Number(e.currentTarget.value))}
                  className="absolute inset-0 size-full cursor-pointer opacity-0"
                />
              </div>

              {track && (
                <>
                  <button
                    type="button"
                    onClick={handleToggleLike}
                    aria-label={isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}
                    title={isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}
                    aria-pressed={isLiked}
                    className={`hidden @[460px]:inline-flex ${actionBtnBase} ${fadeOnVolume} ${
                      isLiked ? 'text-[var(--keyColor)] hover:text-[var(--keyColor)]' : ''
                    }`}
                  >
                    <Heart
                      size={16}
                      strokeWidth={2}
                      className={isLiked ? 'fill-current' : undefined}
                    />
                  </button>

                  <button
                    ref={menuBtnRef}
                    type="button"
                    onClick={toggleMenu}
                    aria-label={t('playerMoreActions')}
                    aria-expanded={menuOpen}
                    className={`${actionBtn} ${fadeOnVolume}`}
                  >
                    <MoreHorizontal size={17} />
                  </button>
                </>
              )}

              <button
                type="button"
                onClick={() => toggleSidePanel('lyrics')}
                aria-label={t('playerLyrics')}
                aria-pressed={sidePanel === 'lyrics'}
                className={`${actionBtn} ${fadeOnVolume}`}
              >
                {sidePanel === 'lyrics' ? <LyricsActiveIcon size={18} /> : <LyricsIcon size={18} />}
              </button>

              <button
                type="button"
                onClick={() => toggleSidePanel('queue')}
                aria-label={t('playerUpNext')}
                aria-pressed={sidePanel === 'queue'}
                className={`${actionBtn} ${fadeOnVolume}`}
              >
                <UpNextIcon size={18} />
              </button>

              <button
                type="button"
                data-volume-trigger
                onClick={toggleMute}
                onPointerEnter={openVolume}
                onFocus={openVolume}
                aria-label={muted ? t('playerUnmute') : t('playerMute')}
                aria-pressed={muted}
                className={actionBtn}
              >
                <VolumeIcon level={volumeLevel} size={20} />
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* Portal menu outside glass-pill so backdrop-filter blurs the page underneath */}
      {menuOpen &&
        track &&
        menuPos &&
        createPortal(
          <div
            ref={menuPortalRef}
            role="menu"
            style={{ right: `${menuPos.right}px`, bottom: `${menuPos.bottom}px` }}
            className="glass-pill animate-menu-in fixed z-50 w-[212px] rounded-[14px] p-1.5 text-[13px] text-[var(--systemPrimary)]"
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
              <span>{t('playerPlayNext')}</span>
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
              <span>{t('playerAddToQueue')}</span>
            </button>

            <div className="my-1 border-t border-[var(--vibrantDivider)]" />

            {track.artists.find((a) => a.browseId) && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  const first = track.artists.find((a) => a.browseId);
                  if (first?.browseId) {
                    openArtist(first.browseId, { name: first.name });
                  }
                  setMenuOpen(false);
                }}
                className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
              >
                <User className="h-4 w-4 text-[var(--systemSecondary)]" />
                <span>{t('playerGoToArtist')}</span>
              </button>
            )}

            {track.albumId && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  openAlbum(track.albumId!, {
                    title: track.albumName ?? undefined,
                    thumbnailUrl: track.thumbnailUrl,
                  });
                  setMenuOpen(false);
                }}
                className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
              >
                <Disc3 className="h-4 w-4 text-[var(--systemSecondary)]" />
                <span>{t('playerGoToAlbum')}</span>
              </button>
            )}

            {(track.artists.some((a) => a.browseId) || track.albumId) && (
              <div className="my-1 border-t border-[var(--vibrantDivider)]" />
            )}

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                handleToggleLike();
                setMenuOpen(false);
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <Heart
                className={`h-4 w-4 ${
                  isLiked
                    ? 'fill-[var(--keyColor)] text-[var(--keyColor)]'
                    : 'text-[var(--systemSecondary)]'
                }`}
              />
              <span>{isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}</span>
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
              <span>{t('playerStatsForNerds')}</span>
            </button>
          </div>,
          document.body,
        )}
    </div>
  );
}
