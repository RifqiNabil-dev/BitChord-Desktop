import {
  Disc3,
  ListOrdered,
  Mic2,
  Pause,
  Play,
  Repeat,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
} from 'lucide-react';
import type { PlaybackState } from '@/lib/tauri';

interface PlayerBarProps {
  playback: PlaybackState;
  onTogglePlayback: () => void;
}

export function PlayerBar({ playback, onTogglePlayback }: PlayerBarProps) {
  const track = playback.currentTrack;
  const isPlaying = playback.status === 'playing';
  const qualityBadge = playback.audioFormat
    ? playback.audioFormat.isLossless
      ? `${playback.audioFormat.codec.toUpperCase()} ${playback.audioFormat.bitDepth ?? 16}-bit`
      : `${playback.audioFormat.codec.toUpperCase()} ${playback.audioFormat.bitrateKbps ?? 160}kbps`
    : 'Ready';

  return (
    <div className="pointer-events-none absolute right-0 bottom-5 left-0 flex justify-center px-5">
      <div className="glass-pill pointer-events-auto grid h-14 w-full max-w-[668px] grid-cols-[164px_1fr_auto] items-center gap-3 rounded-full px-4">
        <div className="flex items-center gap-2">
          <button
            type="button"
            aria-label="Shuffle"
            className="rounded-full p-1.5 text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]"
          >
            <Shuffle className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            aria-label="Previous"
            className="rounded-full p-1 text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]"
          >
            <SkipBack className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={onTogglePlayback}
            aria-label={isPlaying ? 'Pause' : 'Play'}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-white text-black transition-transform active:scale-95"
          >
            {isPlaying ? <Pause className="h-4 w-4 fill-current" /> : <Play className="ml-0.5 h-4 w-4 fill-current" />}
          </button>
          <button
            type="button"
            aria-label="Next"
            className="rounded-full p-1 text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]"
          >
            <SkipForward className="h-4 w-4" />
          </button>
          <button
            type="button"
            aria-label="Repeat"
            className="rounded-full p-1.5 text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]"
          >
            <Repeat className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="flex min-w-0 items-center gap-2.5">
          <div className="flex h-[34px] w-[34px] shrink-0 items-center justify-center rounded-[6px] bg-[var(--systemQuaternary)]">
            <Disc3 className="h-4 w-4 text-[var(--systemSecondary)]" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <span className="truncate text-[13px] font-semibold text-[var(--systemPrimary)]">
                {track ? track.title : 'BitChord Desktop'}
              </span>
              <span className="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium text-[var(--systemSecondary)] ring-1 ring-white/15">
                {qualityBadge}
              </span>
            </div>
            <div className="truncate text-[12px] font-medium text-[var(--systemSecondary)]">
              {track ? track.artist : 'Select a track or configure an add-on'}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            aria-label="Lyrics"
            className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
          >
            <Mic2 className="h-4 w-4" />
          </button>
          <button
            type="button"
            aria-label="Queue"
            className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
          >
            <ListOrdered className="h-4 w-4" />
          </button>
          <button
            type="button"
            aria-label="Volume"
            className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
          >
            <Volume2 className="h-4 w-4" />
          </button>
        </div>
      </div>
    </div>
  );
}
