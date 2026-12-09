import { useEffect, useMemo, useRef, useState } from 'react';
import { Disc3, ListEnd, ListStart, Play, Search, X } from 'lucide-react';
import { useMoodsAndGenresQuery, useSearchTracksQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import {
  formatTimeMs,
  type MoodCategoryGroup,
  type SearchFilter,
  type Track,
} from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const MUSIC_FILTERS: Array<{ id: SearchFilter; label: string }> = [
  { id: 'songs', label: 'Songs' },
  { id: 'all', label: 'Top Music' },
  { id: 'albums', label: 'Albums' },
  { id: 'artists', label: 'Artists' },
  { id: 'playlists', label: 'Playlists' },
];

const FALLBACK_MOOD_GROUPS: MoodCategoryGroup[] = [
  {
    title: 'Moods & moments',
    items: [
      { title: 'Chill', color: '#8fa8d8', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Commute', color: '#eab308', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Energize', color: '#facc15', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Feel good', color: '#86efac', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Focus', color: '#cbd5e1', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Gaming', color: '#a1a1aa', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Party', color: '#c084fc', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Romance', color: '#ef4444', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Sad', color: '#94a3b8', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Sleep', color: '#818cf8', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Workout', color: '#fb923c', browseId: 'FEmusic_moods_and_genres_category', params: null },
    ],
  },
  {
    title: 'Genres',
    items: [
      { title: 'Pop', color: '#f43f5e', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Hip-Hop', color: '#f97316', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'R&B & Soul', color: '#a855f7', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Indie & Alternative', color: '#14b8a6', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Rock', color: '#dc2626', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'K-Pop', color: '#ec4899', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Electronic', color: '#3b82f6', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Jazz', color: '#d97706', browseId: 'FEmusic_moods_and_genres_category', params: null },
    ],
  },
];

export function SearchView() {
  const [rawQuery, setRawQuery] = useState('');
  const [debouncedQuery, setDebouncedQuery] = useState('');
  const [filter, setFilter] = useState<SearchFilter>('songs');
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
    const timer = window.setTimeout(() => setDebouncedQuery(rawQuery.trim()), 260);
    return () => window.clearTimeout(timer);
  }, [rawQuery]);

  const { data: moodGroupsData, isLoading: moodsLoading } = useMoodsAndGenresQuery();
  const moodGroups =
    moodGroupsData && moodGroupsData.length > 0 ? moodGroupsData : FALLBACK_MOOD_GROUPS;

  const {
    data: rawTracks = [],
    isLoading,
    isError,
    error,
  } = useSearchTracksQuery(debouncedQuery, filter);

  // Strict YouTube Music audio-only guard (never display YouTube Videos).
  const tracks = useMemo(() => rawTracks.filter((t) => !t.isVideo), [rawTracks]);
  const topResults = useMemo(() => tracks.slice(0, 3), [tracks]);
  const listTracks = useMemo(() => (tracks.length > 3 ? tracks.slice(3) : tracks), [tracks]);

  const selectCategory = (title: string) => {
    setRawQuery(title);
    setDebouncedQuery(title);
    setFilter('songs');
  };

  return (
    <div className="space-y-6">
      {/* Centered Apple Music / BitChord Pill Search Bar */}
      <div className="sticky top-0 z-20 -mx-[var(--body-gutter)] bg-[var(--pageBG)]/75 px-[var(--body-gutter)] pt-3.5 pb-3 backdrop-blur-2xl">
        <div className="mx-auto flex w-full max-w-[492px] flex-col items-center gap-3">
          <div className="relative w-full">
            <Search
              className="pointer-events-none absolute top-1/2 left-3.5 h-[15px] w-[15px] -translate-y-1/2 text-[var(--systemSecondary)]"
              strokeWidth={2.2}
            />
            <input
              ref={inputRef}
              type="text"
              value={rawQuery}
              onChange={(e) => setRawQuery(e.target.value)}
              placeholder="Artists, Songs, Lyrics, and More"
              aria-label="Search YouTube Music"
              className="h-[38px] w-full rounded-full border border-[var(--labelDivider)] bg-[var(--systemQuinary)] pr-9 pl-9 text-[13px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] transition-colors focus:border-[var(--keyColor)] focus:outline-none"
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
                className="absolute top-1/2 right-2.5 flex h-4 w-4 -translate-y-1/2 items-center justify-center rounded-full bg-[var(--systemTertiary)] text-black transition-opacity hover:opacity-90"
              >
                <X className="h-3 w-3" strokeWidth={2.8} />
              </button>
            )}
          </div>

          {/* Music-only scope chips shown when searching */}
          {rawQuery.trim().length > 0 && (
            <div className="flex flex-wrap items-center justify-center gap-1.5">
              {MUSIC_FILTERS.map((f) => {
                const active = filter === f.id;
                return (
                  <button
                    key={f.id}
                    type="button"
                    onClick={() => setFilter(f.id)}
                    className={`rounded-full px-3 py-1 text-[12px] font-semibold transition-colors ${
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
          )}
        </div>
      </div>

      {/* Landing State: Moods & moments + Genres Category Tiles */}
      {!debouncedQuery ? (
        moodsLoading && !moodGroupsData ? (
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4">
            {Array.from({ length: 12 }).map((_, i) => (
              <div
                key={i}
                className="aspect-video animate-pulse rounded-[10px] bg-[var(--systemQuinary)]"
              />
            ))}
          </div>
        ) : (
          <div className="space-y-8">
            {moodGroups.map((group) => (
              <section key={group.title} className="space-y-3.5" aria-label={group.title}>
                <h2 className="text-[17px] leading-[22px] font-bold tracking-[-0.01em] text-[var(--systemPrimary)]">
                  {group.title}
                </h2>
                <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4">
                  {group.items.map((cat) => (
                    <button
                      key={`${group.title}-${cat.title}`}
                      type="button"
                      onClick={() => selectCategory(cat.title)}
                      style={
                        {
                          '--tile-color': cat.color,
                          background: `radial-gradient(120% 90% at 100% 0%, color-mix(in srgb, ${cat.color} 68%, #ffffff) 0%, transparent 72%), linear-gradient(155deg, color-mix(in srgb, ${cat.color} 78%, #1c1c1e), color-mix(in srgb, ${cat.color} 38%, #0c0c0e))`,
                        } as React.CSSProperties
                      }
                      className="group relative flex aspect-video cursor-pointer items-end overflow-hidden rounded-[10px] px-4 py-3 text-left text-white transition-transform duration-200 hover:scale-[1.018] active:scale-[0.99]"
                    >
                      <span
                        aria-hidden="true"
                        className="absolute inset-y-0 left-0 w-2"
                        style={{ backgroundColor: cat.color }}
                      />
                      <span
                        aria-hidden="true"
                        className="pointer-events-none absolute inset-x-0 bottom-0 h-1/2 bg-gradient-to-t from-black/45 to-transparent"
                      />
                      <span className="relative pl-1 text-[16px] leading-[20px] font-bold tracking-[-0.01em] drop-shadow-[0_1px_8px_rgba(0,0,0,0.45)]">
                        {cat.title}
                      </span>
                    </button>
                  ))}
                </div>
              </section>
            ))}
          </div>
        )
      ) : isLoading ? (
        <div className="space-y-6">
          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            {[0, 1, 2].map((i) => (
              <div
                key={i}
                className="flex h-[96px] items-center gap-3.5 rounded-[10px] bg-[var(--systemQuinary)] p-3"
              >
                <div className="h-[72px] w-[72px] animate-pulse rounded-[7px] bg-[var(--systemQuaternary)]" />
                <div className="flex-1 space-y-2">
                  <div className="h-4 w-3/4 animate-pulse rounded bg-[var(--systemQuaternary)]" />
                  <div className="h-3 w-1/2 animate-pulse rounded bg-[var(--systemQuaternary)]" />
                </div>
              </div>
            ))}
          </div>
          <div className="space-y-2">
            {[0, 1, 2, 3, 4].map((i) => (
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
        </div>
      ) : isError ? (
        <div className="rounded-[12px] border border-[var(--systemRed)]/30 bg-[var(--systemRed)]/10 p-4 text-[13px] text-[var(--systemPrimary)]">
          {error instanceof Error ? error.message : 'Search request failed'}
        </div>
      ) : tracks.length === 0 ? (
        <div className="py-16 text-center text-[14px] text-[var(--systemSecondary)]">
          No YouTube Music results found for &ldquo;{debouncedQuery}&rdquo;.
        </div>
      ) : (
        <div className="space-y-7">
          {/* Top Results (3-column Apple Music style highlight cards) */}
          {topResults.length > 0 && (
            <section className="space-y-3" aria-label="Top Results">
              <h2 className="text-[17px] leading-[22px] font-bold tracking-[-0.01em] text-[var(--systemPrimary)]">
                Top Results
              </h2>
              <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
                {topResults.map((track) => {
                  const isCurrent = currentVideoId === track.videoId;
                  return (
                    <div
                      key={`top-${track.videoId}`}
                      onClick={() => playTrackNow(track)}
                      className="group relative flex cursor-pointer items-center gap-3.5 rounded-[10px] bg-[var(--systemQuinary)] p-3 transition-colors hover:bg-[var(--systemQuaternary)]"
                    >
                      <div className="relative h-[72px] w-[72px] shrink-0 overflow-hidden rounded-[7px] bg-[var(--systemQuaternary)]">
                        {track.thumbnailUrl ? (
                          <img
                            src={sizedArtwork(track.thumbnailUrl, 120) ?? track.thumbnailUrl}
                            alt={track.title}
                            referrerPolicy="no-referrer"
                            loading="lazy"
                            className="h-full w-full object-cover"
                          />
                        ) : (
                          <div className="flex h-full w-full items-center justify-center">
                            <Disc3 className="h-6 w-6 text-[var(--systemTertiary)]" />
                          </div>
                        )}
                        <div className="absolute inset-0 flex items-center justify-center bg-black/45 opacity-0 transition-opacity group-hover:opacity-100">
                          <Play className="ml-0.5 h-5 w-5 fill-white text-white" />
                        </div>
                      </div>

                      <div className="min-w-0 flex-1 pr-6">
                        <div
                          className={`line-clamp-2 text-[14px] leading-[18px] font-semibold ${
                            isCurrent ? 'text-[var(--keyColor)]' : 'text-[var(--systemPrimary)]'
                          }`}
                        >
                          {track.title}
                        </div>
                        <div className="mt-0.5 truncate text-[12px] text-[var(--systemSecondary)]">
                          Song · {track.artist || 'YouTube Music'}
                        </div>
                      </div>

                      <button
                        type="button"
                        title="Add to Queue"
                        aria-label={`Add ${track.title} to queue`}
                        onClick={(e) => {
                          e.stopPropagation();
                          queueEnd(track);
                        }}
                        className="absolute right-2 bottom-2 rounded-full p-1.5 text-[var(--systemSecondary)] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/10 hover:text-[var(--systemPrimary)]"
                      >
                        <ListEnd className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {/* Songs Tracklist */}
          <section className="space-y-2.5" aria-label="Songs">
            <h2 className="text-[17px] leading-[22px] font-bold tracking-[-0.01em] text-[var(--systemPrimary)]">
              Songs
            </h2>
            <div className="divide-y divide-[var(--labelDivider)]/50">
              {listTracks.map((track: Track) => {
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
                          src={sizedArtwork(track.thumbnailUrl, 60) ?? track.thumbnailUrl}
                          alt={track.title}
                          referrerPolicy="no-referrer"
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
          </section>
        </div>
      )}
    </div>
  );
}
