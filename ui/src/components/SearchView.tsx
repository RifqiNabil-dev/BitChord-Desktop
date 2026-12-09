import { useEffect, useRef, useState } from 'react';
import { Disc3, ListEnd, ListStart, Play, Search, X } from 'lucide-react';
import { useSearchTracksQuery } from '@/hooks/useMusicQueries';
import { formatTimeMs, type SearchFilter, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const FILTERS: Array<{ id: SearchFilter; label: string }> = [
  { id: 'all', label: 'All' },
  { id: 'songs', label: 'Songs' },
  { id: 'videos', label: 'Videos' },
  { id: 'albums', label: 'Albums' },
  { id: 'artists', label: 'Artists' },
  { id: 'playlists', label: 'Playlists' },
];

export function SearchView() {
  const [rawQuery, setRawQuery] = useState('');
  const [debouncedQuery, setDebouncedQuery] = useState('');
  const [filter, setFilter] = useState<SearchFilter>('all');
  const inputRef = useRef<HTMLInputElement>(null);

  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);

  useEffect(() => {
    inputRef.current?.focus();
    const onFocusSearch = () => {
      inputRef.current?.focus();
      inputRef.current?.select();
    };
    window.addEventListener('bitchord:focus-search', onFocusSearch);
    return () => window.removeEventListener('bitchord:focus-search', onFocusSearch);
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedQuery(rawQuery.trim()), 280);
    return () => window.clearTimeout(timer);
  }, [rawQuery]);

  const { data: tracks = [], isLoading, isError, error } = useSearchTracksQuery(debouncedQuery, filter);

  return (
    <div className="space-y-6">
      <div className="space-y-4 border-b border-[var(--labelDivider)] pb-5">
        <h1 className="text-[34px] leading-[40px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
          Search
        </h1>

        <div className="relative max-w-xl">
          <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-[var(--systemTertiary)]" />
          <input
            ref={inputRef}
            type="text"
            value={rawQuery}
            onChange={(e) => setRawQuery(e.target.value)}
            placeholder="Songs, artists, albums, or playlists..."
            className="h-10 w-full rounded-full border border-[var(--labelDivider)] bg-[var(--systemQuinary)] pr-10 pl-10 text-[14px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none"
          />
          {rawQuery && (
            <button
              type="button"
              onClick={() => {
                setRawQuery('');
                setDebouncedQuery('');
                inputRef.current?.focus();
              }}
              aria-label="Clear search"
              className="absolute top-1/2 right-3 -translate-y-1/2 rounded-full p-0.5 text-[var(--systemTertiary)] hover:text-[var(--systemPrimary)]"
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>

        <div className="flex flex-wrap gap-2">
          {FILTERS.map((f) => {
            const active = filter === f.id;
            return (
              <button
                key={f.id}
                type="button"
                onClick={() => setFilter(f.id)}
                className={`rounded-full px-3.5 py-1.5 text-[12px] font-semibold transition-colors ${
                  active
                    ? 'bg-[var(--button-pill-bg)] text-[var(--button-pill-color)]'
                    : 'bg-[var(--systemQuinary)] text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)] hover:text-[var(--systemPrimary)]'
                }`}
              >
                {f.label}
              </button>
            );
          })}
        </div>
      </div>

      {!debouncedQuery ? (
        <div className="py-16 text-center text-[13px] text-[var(--systemTertiary)]">
          Type a query above or press <kbd className="rounded bg-[var(--systemQuinary)] px-1.5 py-0.5 text-[11px] text-[var(--systemSecondary)]">Ctrl+F</kbd> anytime to search YouTube Music.
        </div>
      ) : isLoading ? (
        <div className="space-y-2">
          {[0, 1, 2, 3, 4, 5].map((i) => (
            <div
              key={i}
              className="flex h-14 items-center gap-3 rounded-[8px] bg-[var(--systemQuinary)]/60 px-3"
            >
              <div className="h-10 w-10 animate-pulse rounded-[5px] bg-[var(--systemQuaternary)]" />
              <div className="flex-1 space-y-1.5">
                <div className="h-3.5 w-48 animate-pulse rounded bg-[var(--systemQuaternary)]" />
                <div className="h-3 w-32 animate-pulse rounded bg-[var(--systemQuaternary)]" />
              </div>
            </div>
          ))}
        </div>
      ) : isError ? (
        <div className="rounded-[12px] border border-[var(--systemRed)]/30 bg-[var(--systemRed)]/10 p-4 text-[13px] text-[var(--systemPrimary)]">
          {error instanceof Error ? error.message : 'Search request failed'}
        </div>
      ) : tracks.length === 0 ? (
        <div className="py-16 text-center text-[14px] text-[var(--systemSecondary)]">
          No results found for &ldquo;{debouncedQuery}&rdquo;.
        </div>
      ) : (
        <div className="divide-y divide-[var(--labelDivider)]/50">
          {tracks.map((track: Track) => {
            const isCurrent = currentVideoId === track.videoId;
            return (
              <div
                key={track.videoId}
                onClick={() => playTrackNow(track)}
                className="group flex h-[56px] cursor-pointer items-center gap-3 rounded-[6px] px-2.5 transition-colors hover:bg-[var(--tracklistHoverColor)]"
              >
                <div className="relative h-10 w-10 shrink-0 overflow-hidden rounded-[5px] bg-[var(--systemQuinary)]">
                  {track.thumbnailUrl ? (
                    <img
                      src={track.thumbnailUrl}
                      alt={track.title}
                      loading="lazy"
                      className="h-full w-full object-cover"
                    />
                  ) : (
                    <div className="flex h-full w-full items-center justify-center">
                      <Disc3 className="h-4 w-4 text-[var(--systemTertiary)]" />
                    </div>
                  )}
                  <div className="absolute inset-0 flex items-center justify-center bg-black/45 opacity-0 transition-opacity group-hover:opacity-100">
                    <Play className="ml-0.5 h-4 w-4 fill-white text-white" />
                  </div>
                </div>

                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span
                      className={`truncate text-[13px] leading-[16px] font-semibold ${
                        isCurrent ? 'text-[var(--keyColor)]' : 'text-[var(--systemPrimary)]'
                      }`}
                    >
                      {track.title}
                    </span>
                    {track.isExplicit && (
                      <span className="shrink-0 rounded bg-[var(--systemQuaternary)] px-1 py-px text-[9px] font-bold text-[var(--systemSecondary)]">
                        E
                      </span>
                    )}
                  </div>
                  <div className="truncate text-[12px] leading-[15px] text-[var(--systemSecondary)]">
                    {track.artist}
                    {track.albumName ? ` · ${track.albumName}` : ''}
                  </div>
                </div>

                <div className="flex items-center gap-1 opacity-0 transition-opacity group-hover:opacity-100">
                  <button
                    type="button"
                    title="Play Next"
                    aria-label={`Play ${track.title} next`}
                    onClick={(e) => {
                      e.stopPropagation();
                      queueNext(track);
                    }}
                    className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
                  >
                    <ListStart className="h-4 w-4" />
                  </button>
                  <button
                    type="button"
                    title="Add to Queue"
                    aria-label={`Add ${track.title} to queue`}
                    onClick={(e) => {
                      e.stopPropagation();
                      queueEnd(track);
                    }}
                    className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
                  >
                    <ListEnd className="h-4 w-4" />
                  </button>
                </div>

                <div className="tabular-nums w-12 text-right text-[12px] text-[var(--systemTertiary)]">
                  {track.durationMs ? formatTimeMs(track.durationMs) : '—'}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
