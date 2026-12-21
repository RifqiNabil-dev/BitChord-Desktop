import { memo, useEffect, useRef, useState } from 'react';
import {
  ChevronDown,
  Disc3,
  ListOrdered,
  Loader2,
  Mic2,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { ClickableArtists } from '@/components/CatalogShelfView';
import { LyricsView } from '@/components/LyricsView';
import { MotionArtwork } from '@/components/MotionArtwork';
import { QueueListView } from '@/components/RightSidePanel';
import {
  useAppleAlbumArtworkQuery,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import { useProgressRefs } from '@/hooks/useProgressRefs';
import { highestArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatAudioBadge, type BackdropTrio, type RgbColor } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function rgbStr(c: RgbColor, alpha = 1): string {
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
}

/**
 * 3-pool Ambient Mesh Gradient canvas driven by `BackdropTrio` (`deep`, `prim`, `acc`).
 * Capped at 15 FPS, 64x36 backing store and automatically halts when paused, hidden, or reduced-motion is enabled.
 */
function AmbientMeshBackdrop({
  backdrop,
  active,
}: {
  backdrop: BackdropTrio;
  active: boolean;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const phaseRef = useRef(0);

  // Capture canvas node at mount so unmount cleanup reliably releases the 2D backing store
  // even when paused or when reduced-motion prevented the rAF loop from starting.
  useEffect(() => {
    const canvas = canvasRef.current;
    return () => {
      if (!canvas) return;
      const ctx = canvas.getContext('2d');
      ctx?.clearRect(0, 0, canvas.width, canvas.height);
      canvas.width = 0;
      canvas.height = 0;
    };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
    // Tiny backing store; CSS bilinear upscaling smooths the gradients at a fraction of the fill cost.
    const w = 64;
    const h = 36;
    if (canvas.width !== w) canvas.width = w;
    if (canvas.height !== h) canvas.height = h;

    const drawFrame = (t: number) => {
      ctx.fillStyle = rgbStr(backdrop.deep, 1);
      ctx.fillRect(0, 0, w, h);

      const pools: Array<{ color: RgbColor; x: number; y: number; r: number; alpha: number }> = [
        {
          color: backdrop.prim,
          x: w * (0.28 + Math.sin(t * 0.09) * 0.14),
          y: h * (0.32 + Math.cos(t * 0.07) * 0.15),
          r: w * 0.62,
          alpha: 0.85,
        },
        {
          color: backdrop.acc,
          x: w * (0.74 + Math.cos(t * 0.08) * 0.14),
          y: h * (0.64 + Math.sin(t * 0.1) * 0.14),
          r: w * 0.56,
          alpha: 0.72,
        },
        {
          color: backdrop.prim,
          x: w * (0.5 + Math.sin(t * 0.05 + 2.1) * 0.2),
          y: h * (0.85 + Math.cos(t * 0.06 + 1.2) * 0.12),
          r: w * 0.5,
          alpha: 0.55,
        },
      ];

      for (const p of pools) {
        const grad = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, p.r);
        grad.addColorStop(0, rgbStr(p.color, p.alpha));
        grad.addColorStop(1, rgbStr(p.color, 0));
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, w, h);
      }
    };

    drawFrame(phaseRef.current);

    let rafId = 0;
    let lastRender = performance.now();
    const minFrameMs = 1000 / 15; // Slow ambient drift capped at 15 FPS

    const stopLoop = () => {
      if (rafId) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };

    const startLoop = () => {
      if (rafId || !active || document.hidden || reducedMotionQuery.matches) return;
      lastRender = performance.now();
      const loop = (now: number) => {
        if (document.hidden || reducedMotionQuery.matches) {
          rafId = 0;
          return;
        }
        if (now - lastRender >= minFrameMs) {
          const dt = Math.min(0.1, (now - lastRender) / 1000);
          phaseRef.current += dt;
          drawFrame(phaseRef.current);
          lastRender = now;
        }
        rafId = window.requestAnimationFrame(loop);
      };
      rafId = window.requestAnimationFrame(loop);
    };

    const onVisibilityOrMotionChange = () => {
      if (document.hidden || reducedMotionQuery.matches) {
        stopLoop();
      } else {
        startLoop();
      }
    };

    document.addEventListener('visibilitychange', onVisibilityOrMotionChange);
    reducedMotionQuery.addEventListener('change', onVisibilityOrMotionChange);
    startLoop();

    return () => {
      stopLoop();
      document.removeEventListener('visibilitychange', onVisibilityOrMotionChange);
      reducedMotionQuery.removeEventListener('change', onVisibilityOrMotionChange);
    };
  }, [backdrop, active]);

  return (
    <div
      className="pointer-events-none absolute inset-0 overflow-hidden transition-colors duration-[900ms] ease-out"
      style={{ backgroundColor: rgbStr(backdrop.deep, 1) }}
    >
      <canvas
        ref={canvasRef}
        className="h-full w-full scale-110 saturate-[1.25]"
        style={{ imageRendering: 'auto' }}
      />
      <div
        className="absolute inset-0"
        style={{
          background:
            'linear-gradient(180deg, rgba(0,0,0,0.22) 0%, rgba(0,0,0,0.34) 55%, rgba(0,0,0,0.56) 100%)',
        }}
      />
    </div>
  );
}

const NowPlayingVolumeControl = memo(function NowPlayingVolumeControl() {
  const { t } = useI18n();
  const volume = usePlayerStore((s) => s.volume);
  const muted = usePlayerStore((s) => s.muted);
  const changeVolume = usePlayerStore((s) => s.changeVolume);
  const toggleMute = usePlayerStore((s) => s.toggleMute);

  return (
    <div className="mt-5 flex w-full max-w-[315px] items-center gap-3">
      <button
        type="button"
        onClick={toggleMute}
        aria-label={muted ? t('playerUnmute') : t('playerMute')}
        className="text-white/70 hover:text-white"
      >
        {muted || volume === 0 ? (
          <VolumeX className="h-4 w-4" />
        ) : (
          <Volume2 className="h-4 w-4" />
        )}
      </button>
      <input
        type="range"
        min={0}
        max={1}
        step={0.01}
        value={muted ? 0 : volume}
        onChange={(e) => changeVolume(parseFloat(e.target.value))}
        aria-label={t('playerVolume')}
        className="h-1 flex-1 cursor-pointer accent-white"
      />
    </div>
  );
});

type RightPaneMode = 'lyrics' | 'queue' | null;

/**
 * Thin shell that only subscribes to `nowPlayingOpen` so closing Full-Screen Now Playing
 * completely unmounts `NowPlayingOverlay` (canvas, video, progress refs, lyrics timers,
 * and Zustand selectors) with zero dangling listeners or timers.
 */
export function NowPlayingView() {
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const [rightPane, setRightPane] = useState<RightPaneMode>('lyrics');

  if (!nowPlayingOpen) return null;

  return <NowPlayingOverlay rightPane={rightPane} setRightPane={setRightPane} />;
}

function NowPlayingOverlay({
  rightPane,
  setRightPane,
}: {
  rightPane: RightPaneMode;
  setRightPane: React.Dispatch<React.SetStateAction<RightPaneMode>>;
}) {
  const { t } = useI18n();
  const setNowPlayingOpen = usePlayerStore((s) => s.setNowPlayingOpen);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);

  const playback = usePlayerStore((s) => s.playback);
  const queue = usePlayerStore((s) => s.queue);
  const backdrop = usePlayerStore((s) => s.backdrop);

  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const nextTrack = usePlayerStore((s) => s.nextTrack);
  const previousTrack = usePlayerStore((s) => s.previousTrack);
  const seek = usePlayerStore((s) => s.seek);
  const cycleRepeat = usePlayerStore((s) => s.cycleRepeat);
  const toggleQueueShuffle = usePlayerStore((s) => s.toggleQueueShuffle);
  const openAlbum = usePlayerStore((s) => s.openAlbum);

  const track = playback.currentTrack;
  const isPlaying = playback.status === 'playing';
  const isLoading = playback.status === 'buffering';
  const durationMs = playback.durationMs || track?.durationMs || 0;
  const qualityBadge = formatAudioBadge(playback.audioFormat);

  const { data: uiPrefs } = useUiContentPreferencesQuery();
  const appleAnimatedArtwork = uiPrefs?.appleAnimatedArtwork ?? true;
  const { data: appleArtwork } = useAppleAlbumArtworkQuery(
    track?.albumName ?? track?.title,
    track?.artist,
    appleAnimatedArtwork && Boolean(track),
  );

  const { barRef, elapsedRef, remainingRef } = useProgressRefs({
    playing: isPlaying,
    enabled: Boolean(track),
    fallbackDurationMs: durationMs,
  });

  const handleScrub = (e: React.MouseEvent<HTMLDivElement>) => {
    if (durationMs <= 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    seek(ratio * durationMs);
  };

  return (
    <div
      className="fixed inset-0 z-40 flex flex-col overflow-hidden text-white"
      role="dialog"
      aria-label="Full-Screen Now Playing"
    >
      <AmbientMeshBackdrop backdrop={backdrop} active={isPlaying} />

      {/* Top Bar (semi-transparent pills without extra backdrop-filter over canvas) */}
      <div className="relative z-10 flex h-14 shrink-0 items-center justify-between px-6">
        <button
          type="button"
          onClick={() => setNowPlayingOpen(false)}
          aria-label={t('playerMinimizeNowPlaying')}
          className="flex h-9 items-center gap-1.5 rounded-full border border-white/15 bg-white/12 px-3.5 text-[13px] font-semibold text-white/90 transition-colors hover:bg-white/20 active:scale-95"
        >
          <ChevronDown className="h-4 w-4" />
          <span>{t('commonClose')}</span>
        </button>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setRightPane((p) => (p === 'lyrics' ? null : 'lyrics'))}
            aria-pressed={rightPane === 'lyrics'}
            className={`flex h-9 items-center gap-1.5 rounded-full border border-white/15 px-3.5 text-[12px] font-semibold transition-colors ${
              rightPane === 'lyrics' ? 'bg-white/25 text-white' : 'bg-white/10 text-white/75 hover:text-white'
            }`}
          >
            <Mic2 className="h-3.5 w-3.5" />
            <span>{t('playerLyrics')}</span>
          </button>

          <button
            type="button"
            onClick={() => setRightPane((p) => (p === 'queue' ? null : 'queue'))}
            aria-pressed={rightPane === 'queue'}
            className={`flex h-9 items-center gap-1.5 rounded-full border border-white/15 px-3.5 text-[12px] font-semibold transition-colors ${
              rightPane === 'queue' ? 'bg-white/25 text-white' : 'bg-white/10 text-white/75 hover:text-white'
            }`}
          >
            <ListOrdered className="h-3.5 w-3.5" />
            <span>{t('playerUpNext')}</span>
          </button>
        </div>
      </div>

      {/* Main Content: 1-Column Centered or 2-Column Split */}
      <div
        className={`relative z-10 mx-auto grid min-h-0 w-full max-w-[1380px] flex-1 items-center gap-10 px-8 pb-8 transition-all duration-[620ms] ${
          rightPane ? 'grid-cols-1 lg:grid-cols-[minmax(340px,460px)_1fr]' : 'grid-cols-1 place-items-center'
        }`}
        style={{ transitionTimingFunction: 'var(--ease-out-panel)' }}
      >
        {/* Left Column: Artwork + Scrubber + Quality Pill + Controls */}
        <div className="flex w-full max-w-[440px] flex-col items-center">
          {/* Cover Art with Play/Pause Scale Animation (1.0 -> 0.92) & Radiosity Glow */}
          <div className="relative mb-7 w-full max-w-[380px] aspect-square">
            <div
              className="pointer-events-none absolute inset-4 rounded-[20px] opacity-65 blur-[36px] transition-transform duration-[450ms]"
              style={{
                background: rgbStr(backdrop.acc, 0.7),
                transform: isPlaying ? 'scale(1.02)' : 'scale(0.86)',
                transitionTimingFunction: 'var(--spring-cover)',
              }}
            />
            <div
              className="relative h-full w-full overflow-hidden rounded-[12px] bg-white/10 shadow-[0_24px_60px_rgba(0,0,0,0.48)] transition-transform duration-[450ms]"
              style={{
                transform: isPlaying ? 'scale(1)' : 'scale(0.92)',
                transitionTimingFunction: 'var(--spring-cover)',
              }}
            >
              {track?.thumbnailUrl ? (
                <img
                  src={highestArtwork(track.thumbnailUrl) ?? track.thumbnailUrl}
                  alt={track.title}
                  referrerPolicy="no-referrer"
                  className="h-full w-full object-cover"
                />
              ) : (
                <div className="flex h-full w-full items-center justify-center">
                  <Disc3 className="h-20 w-20 text-white/40" />
                </div>
              )}
              <MotionArtwork
                src={appleArtwork?.animatedVideoUrl}
                poster={
                  appleArtwork?.posterUrl ??
                  (track?.thumbnailUrl
                    ? (highestArtwork(track.thumbnailUrl) ?? track.thumbnailUrl)
                    : null)
                }
                active={appleAnimatedArtwork && isPlaying}
                className="absolute inset-0 h-full w-full object-cover"
              />
            </div>
          </div>

          {/* Track Metadata */}
          <div className="w-full space-y-1 text-left">
            <h2 className="truncate text-[22px] leading-[28px] font-bold tracking-[-0.015em] text-white">
              {track ? track.title : t('playerNothingPlaying')}
            </h2>
            <div className="truncate text-[15px] leading-[20px] text-white/75">
              {track ? (
                <>
                  <ClickableArtists
                    artists={track.artists}
                    fallback={track.artist}
                    className="hover:text-white"
                  />
                  {track.albumName && (
                    <>
                      {' — '}
                      {track.albumId ? (
                        <button
                          type="button"
                          onClick={() =>
                            openAlbum(track.albumId!, {
                              title: track.albumName ?? undefined,
                              thumbnailUrl: track.thumbnailUrl,
                            })
                          }
                          className="hover:text-white hover:underline"
                        >
                          {track.albumName}
                        </button>
                      ) : (
                        <span>{track.albumName}</span>
                      )}
                    </>
                  )}
                </>
              ) : (
                t('playerSelectTrackHint')
              )}
            </div>
          </div>

          {/* Interactive Scrubber (DOM-ref driven, 4px -> 8px hover) */}
          <div className="group/scrub mt-5 w-full space-y-1.5">
            <div
              role="slider"
              aria-label={t('playerSeekPosition')}
              aria-valuemin={0}
              aria-valuemax={durationMs}
              tabIndex={0}
              onClick={handleScrub}
              className="flex h-4 cursor-pointer items-center"
            >
              <div className="h-[4px] w-full overflow-hidden rounded-full bg-white/25 transition-[height] duration-150 group-hover/scrub:h-[8px]">
                <div
                  ref={barRef}
                  className="h-full w-full origin-left rounded-full bg-white will-change-transform"
                  style={{ transform: 'scaleX(0)' }}
                />
              </div>
            </div>

            <div className="flex items-center justify-between">
              <span
                ref={elapsedRef}
                className="tabular-nums text-[11px] font-semibold text-white/65"
              >
                0:00
              </span>

              <button
                type="button"
                onClick={() => setStatsOpen(true)}
                className="tabular-nums rounded-full bg-white/15 px-2.5 py-0.5 text-[10px] font-bold tracking-wide text-white/95 transition-colors hover:bg-white/25"
              >
                {qualityBadge}
              </button>

              <span
                ref={remainingRef}
                className="tabular-nums text-[11px] font-semibold text-white/65"
              >
                -0:00
              </span>
            </div>
          </div>

          {/* Transport Controls */}
          <div className="mt-5 flex w-full max-w-[315px] items-center justify-between">
            <button
              type="button"
              onClick={toggleQueueShuffle}
              aria-label={t('playerShuffle')}
              className={`rounded-full p-2 transition-colors ${
                queue.shuffleEnabled ? 'text-[var(--keyColor)]' : 'text-white/70 hover:text-white'
              }`}
            >
              <Shuffle className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={previousTrack}
              aria-label={t('playerPrevious')}
              className="rounded-full p-2 text-white/90 transition-transform hover:scale-105 active:scale-95"
            >
              <SkipBack className="h-7 w-7 fill-current" />
            </button>

            <button
              type="button"
              onClick={togglePlayPause}
              aria-label={isLoading ? t('playerLoading') : isPlaying ? t('playerPause') : t('playerPlay')}
              className="flex h-13 w-13 items-center justify-center rounded-full bg-white text-black shadow-lg transition-transform hover:scale-105 active:scale-95"
            >
              {isLoading ? (
                <Loader2 className="h-6 w-6 animate-spin" />
              ) : isPlaying ? (
                <Pause className="h-6 w-6 fill-current" />
              ) : (
                <Play className="ml-0.5 h-6 w-6 fill-current" />
              )}
            </button>

            <button
              type="button"
              onClick={nextTrack}
              aria-label={t('playerNext')}
              className="rounded-full p-2 text-white/90 transition-transform hover:scale-105 active:scale-95"
            >
              <SkipForward className="h-7 w-7 fill-current" />
            </button>

            <button
              type="button"
              onClick={cycleRepeat}
              aria-label={t('playerRepeat')}
              className={`rounded-full p-2 transition-colors ${
                queue.repeatMode !== 'off' ? 'text-[var(--keyColor)]' : 'text-white/70 hover:text-white'
              }`}
            >
              {queue.repeatMode === 'one' ? (
                <Repeat1 className="h-4 w-4" />
              ) : (
                <Repeat className="h-4 w-4" />
              )}
            </button>
          </div>

          {/* Volume Bar (isolated Zustand selector so dragging never re-renders NowPlayingView/LyricsView) */}
          <NowPlayingVolumeControl />
        </div>

        {/* Right Column: Karaoke Lyrics or 3-Tier Queue */}
        {rightPane && (
          <div className="hidden h-full max-h-[78vh] min-h-0 flex-col overflow-hidden rounded-[16px] lg:flex">
            {rightPane === 'lyrics' ? (
              <LyricsView variant="fullscreen" />
            ) : (
              <div className="liquid-glass h-full overflow-hidden rounded-[16px]">
                <QueueListView />
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
