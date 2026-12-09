import { useState } from 'react';
import {
  Disc3,
  ListOrdered,
  Maximize2,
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
import { formatAudioBadge, formatTimeMs } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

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

  const [volumeOpen, setVolumeOpen] = useState(false);

  const track = playback.currentTrack;
  const isPlaying = playback.status === 'playing';
  const durationMs = playback.durationMs || track?.durationMs || 0;
  const progressRatio = durationMs > 0 ? Math.min(1, Math.max(0, displayPositionMs / durationMs)) : 0;
  const qualityBadge = formatAudioBadge(playback.audioFormat);
  const isLossless = Boolean(playback.audioFormat?.isLossless);
  const isHiRes = Boolean(playback.audioFormat?.isHiRes);

  const handleScrubPointer = (e: React.MouseEvent<HTMLDivElement>) => {
    if (durationMs <= 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    seek(ratio * durationMs);
  };

  return (
    <div
      className="pointer-events-none fixed bottom-5 left-[var(--sidebar-width)] z-30 flex justify-center px-5 transition-[right] duration-300"
      style={{
        right: sidePanel ? 'var(--sidepanel-width)' : '0px',
        transitionTimingFunction: 'var(--ease-out-panel)',
      }}
    >
      <div className="glass-pill pointer-events-auto relative grid h-[var(--player-pill-height)] w-full max-w-[var(--player-pill-max-width)] grid-cols-[168px_minmax(180px,1fr)_auto] items-center gap-3 rounded-full px-4">
        {/* Left: Transport Controls */}
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={toggleQueueShuffle}
            aria-label="Shuffle"
            aria-pressed={queue.shuffleEnabled}
            className={`rounded-full p-1.5 transition-colors ${
              queue.shuffleEnabled
                ? 'text-[var(--keyColor)]'
                : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            <Shuffle className="h-3.5 w-3.5" />
          </button>

          <button
            type="button"
            onClick={previousTrack}
            aria-label="Previous track"
            className="rounded-full p-1 text-[var(--systemSecondary)] transition-colors hover:text-[var(--systemPrimary)]"
          >
            <SkipBack className="h-4 w-4 fill-current" />
          </button>

          <button
            type="button"
            onClick={togglePlayPause}
            aria-label={isPlaying ? 'Pause' : 'Play'}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-[var(--button-pill-bg)] text-[var(--button-pill-color)] transition-transform active:scale-95"
          >
            {isPlaying ? (
              <Pause className="h-4 w-4 fill-current" />
            ) : (
              <Play className="ml-0.5 h-4 w-4 fill-current" />
            )}
          </button>

          <button
            type="button"
            onClick={nextTrack}
            aria-label="Next track"
            className="rounded-full p-1 text-[var(--systemSecondary)] transition-colors hover:text-[var(--systemPrimary)]"
          >
            <SkipForward className="h-4 w-4 fill-current" />
          </button>

          <button
            type="button"
            onClick={cycleRepeat}
            aria-label={`Repeat mode: ${queue.repeatMode}`}
            className={`rounded-full p-1.5 transition-colors ${
              queue.repeatMode !== 'off'
                ? 'text-[var(--keyColor)]'
                : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            {queue.repeatMode === 'one' ? (
              <Repeat1 className="h-3.5 w-3.5" />
            ) : (
              <Repeat className="h-3.5 w-3.5" />
            )}
          </button>
        </div>

        {/* Center: LCD Artwork + Metadata + Quality Badge + Scrubber */}
        <div className="group/lcd relative flex min-w-0 items-center gap-2.5 py-1">
          <button
            type="button"
            onClick={() => setNowPlayingOpen(true)}
            aria-label="Open Full-Screen Now Playing"
            className="group/art relative flex h-[34px] w-[34px] shrink-0 items-center justify-center overflow-hidden rounded-[6px] bg-[var(--systemQuaternary)]"
          >
            {track?.thumbnailUrl ? (
              <img
                src={track.thumbnailUrl}
                alt={track.title}
                className="h-full w-full object-cover"
              />
            ) : (
              <Disc3 className="h-4 w-4 text-[var(--systemSecondary)]" />
            )}
            <span className="absolute inset-0 flex items-center justify-center bg-black/55 opacity-0 transition-opacity group-hover/art:opacity-100">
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
                {track ? track.title : 'BitChord Desktop'}
              </button>

              <button
                type="button"
                onClick={() => setStatsOpen(true)}
                title="Click for Audio Pipeline / Stats for Nerds"
                className={`tabular-nums shrink-0 rounded-full px-1.5 py-0.5 text-[10px] leading-[12px] font-semibold transition-colors ${
                  isHiRes
                    ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)] ring-1 ring-[var(--keyColor)]/40'
                    : isLossless
                      ? 'bg-[var(--systemGreen)]/15 text-[var(--systemGreen)] ring-1 ring-[var(--systemGreen)]/35'
                      : 'bg-[var(--systemQuinary)] text-[var(--systemSecondary)] ring-1 ring-[var(--labelDivider)] hover:text-[var(--systemPrimary)]'
                }`}
              >
                {qualityBadge}
              </button>
            </div>

            <div className="flex items-center justify-between gap-2">
              <span className="truncate text-[12px] leading-[15px] font-medium text-[var(--systemSecondary)]">
                {track ? track.artist : 'Search or pick a track to play'}
              </span>
              {durationMs > 0 && (
                <span className="tabular-nums hidden shrink-0 text-[10px] font-semibold text-[var(--systemTertiary)] group-hover/lcd:inline">
                  {formatTimeMs(displayPositionMs)} / {formatTimeMs(durationMs)}
                </span>
              )}
            </div>

            {/* Interactive Bottom Scrubber */}
            <div
              role="slider"
              aria-label="Playback progress"
              aria-valuemin={0}
              aria-valuemax={durationMs}
              aria-valuenow={Math.round(displayPositionMs)}
              tabIndex={0}
              onClick={handleScrubPointer}
              onMouseDown={() => setScrubbing(true)}
              onMouseUp={() => setScrubbing(false)}
              className="mt-1 flex h-2 cursor-pointer items-center"
            >
              <div className="h-[2px] w-full overflow-hidden rounded-full bg-[var(--systemQuaternary)] transition-[height] duration-150 group-hover/lcd:h-[4px]">
                <div
                  className="h-full rounded-full bg-[var(--systemPrimary)] transition-[width] duration-75"
                  style={{ width: `${progressRatio * 100}%` }}
                />
              </div>
            </div>
          </div>
        </div>

        {/* Right: Lyrics, Queue, Volume */}
        <div className="relative flex items-center gap-1">
          <button
            type="button"
            onClick={() => toggleSidePanel('lyrics')}
            aria-label="Toggle Lyrics panel"
            aria-pressed={sidePanel === 'lyrics'}
            className={`rounded-full p-1.5 transition-colors ${
              sidePanel === 'lyrics'
                ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)]'
                : 'text-[var(--systemSecondary)] hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            <Mic2 className="h-4 w-4" />
          </button>

          <button
            type="button"
            onClick={() => toggleSidePanel('queue')}
            aria-label="Toggle Queue panel"
            aria-pressed={sidePanel === 'queue'}
            className={`rounded-full p-1.5 transition-colors ${
              sidePanel === 'queue'
                ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)]'
                : 'text-[var(--systemSecondary)] hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            <ListOrdered className="h-4 w-4" />
          </button>

          <div
            className="relative"
            onMouseEnter={() => setVolumeOpen(true)}
            onMouseLeave={() => setVolumeOpen(false)}
          >
            <button
              type="button"
              onClick={toggleMute}
              aria-label={playback.muted ? 'Unmute' : 'Mute'}
              className="rounded-full p-1.5 text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]"
            >
              {playback.muted || playback.volume === 0 ? (
                <VolumeX className="h-4 w-4" />
              ) : (
                <Volume2 className="h-4 w-4" />
              )}
            </button>

            {volumeOpen && (
              <div className="liquid-glass absolute right-0 bottom-full mb-2 flex items-center gap-2 rounded-full px-3 py-2">
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={playback.muted ? 0 : playback.volume}
                  onChange={(e) => changeVolume(parseFloat(e.target.value))}
                  aria-label="Volume"
                  className="h-1 w-24 cursor-pointer accent-[var(--keyColor)]"
                />
                <span className="tabular-nums w-8 text-right text-[11px] font-semibold text-[var(--systemSecondary)]">
                  {Math.round((playback.muted ? 0 : playback.volume) * 100)}%
                </span>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
