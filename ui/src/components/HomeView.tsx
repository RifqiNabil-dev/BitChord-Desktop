import { useRef } from 'react';
import { ChevronLeft, ChevronRight, Disc3, ListPlus, Play, RefreshCw, Search } from 'lucide-react';
import { useHomeFeedQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import type { HomeShelf, Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function ShelfRow({ shelf }: { shelf: HomeShelf }) {
  const scrollerRef = useRef<HTMLDivElement>(null);
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);

  const scrollBy = (direction: -1 | 1) => {
    const el = scrollerRef.current;
    if (!el) return;
    el.scrollBy({ left: direction * Math.max(360, el.clientWidth * 0.72), behavior: 'smooth' });
  };

  if (shelf.tracks.length === 0) return null;

  return (
    <section className="group/shelf relative space-y-3">
      <div className="flex items-baseline justify-between">
        <h2 className="text-[17px] leading-[22px] font-bold tracking-[-0.01em] text-[var(--systemPrimary)]">
          {shelf.title}
        </h2>
        <span className="tabular-nums text-[12px] text-[var(--systemTertiary)]">
          {shelf.tracks.length} items
        </span>
      </div>

      <div className="relative">
        <button
          type="button"
          onClick={() => scrollBy(-1)}
          aria-label={`Scroll ${shelf.title} left`}
          className="liquid-glass-thin absolute top-[76px] left-1 z-10 hidden h-[52px] w-[28px] items-center justify-center rounded-[8px] text-[var(--systemPrimary)] opacity-0 transition-opacity group-hover/shelf:opacity-100 lg:flex"
        >
          <ChevronLeft className="h-4 w-4" />
        </button>

        <div
          ref={scrollerRef}
          className="no-scrollbar flex gap-4 overflow-x-auto pb-2"
        >
          {shelf.tracks.map((track: Track) => {
            const isCurrent = currentVideoId === track.videoId;
            return (
              <div
                key={`${shelf.title}-${track.videoId}`}
                className="group/card w-[184px] shrink-0 cursor-pointer"
                onClick={() => playTrackNow(track)}
              >
                <div className="relative aspect-square w-full overflow-hidden rounded-[10px] bg-[var(--systemQuinary)] shadow-sm transition-transform duration-200 group-hover/card:-translate-y-0.5">
                  {track.thumbnailUrl ? (
                    <img
                      src={sizedArtwork(track.thumbnailUrl, 226) ?? track.thumbnailUrl}
                      alt={track.title}
                      referrerPolicy="no-referrer"
                      loading="lazy"
                      className="h-full w-full object-cover transition-transform duration-300 group-hover/card:scale-[1.03]"
                    />
                  ) : (
                    <div className="flex h-full w-full items-center justify-center">
                      <Disc3 className="h-10 w-10 text-[var(--systemTertiary)]" />
                    </div>
                  )}

                  <div
                    className={`absolute inset-0 transition-opacity duration-200 ${
                      isCurrent
                        ? 'bg-[var(--lockupHoverBGColor)] opacity-100'
                        : 'bg-[var(--lockupHoverBGColor)] opacity-0 group-hover/card:opacity-100'
                    }`}
                  />

                  <button
                    type="button"
                    aria-label={`Play ${track.title}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      playTrackNow(track);
                    }}
                    className="liquid-glass-thin absolute bottom-2.5 left-2.5 flex h-9 w-9 items-center justify-center rounded-full text-white opacity-0 transition-all duration-150 group-hover/card:opacity-100 hover:scale-105"
                  >
                    <Play className="ml-0.5 h-4 w-4 fill-current" />
                  </button>

                  <button
                    type="button"
                    aria-label={`Add ${track.title} to queue`}
                    title="Add to Queue"
                    onClick={(e) => {
                      e.stopPropagation();
                      queueEnd(track);
                    }}
                    className="liquid-glass-thin absolute top-2.5 right-2.5 flex h-7 w-7 items-center justify-center rounded-full text-white opacity-0 transition-all duration-150 group-hover/card:opacity-100 hover:scale-105"
                  >
                    <ListPlus className="h-3.5 w-3.5" />
                  </button>
                </div>

                <div className="mt-2 space-y-0.5 px-0.5">
                  <div
                    className={`truncate text-[13px] leading-[17px] font-semibold ${
                      isCurrent ? 'text-[var(--keyColor)]' : 'text-[var(--systemPrimary)]'
                    }`}
                  >
                    {track.title}
                  </div>
                  <div className="truncate text-[12px] leading-[15px] text-[var(--systemSecondary)]">
                    {track.artist}
                  </div>
                </div>
              </div>
            );
          })}
        </div>

        <button
          type="button"
          onClick={() => scrollBy(1)}
          aria-label={`Scroll ${shelf.title} right`}
          className="liquid-glass-thin absolute top-[76px] right-1 z-10 hidden h-[52px] w-[28px] items-center justify-center rounded-[8px] text-[var(--systemPrimary)] opacity-0 transition-opacity group-hover/shelf:opacity-100 lg:flex"
        >
          <ChevronRight className="h-4 w-4" />
        </button>
      </div>
    </section>
  );
}

export function HomeView() {
  const { data, isLoading, isError, error, refetch, isFetching } = useHomeFeedQuery();
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);

  return (
    <div className="space-y-8">
      <div className="flex items-end justify-between border-b border-[var(--labelDivider)] pb-4">
        <div>
          <h1 className="text-[34px] leading-[40px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
            Home
          </h1>
          <p className="mt-1 text-[13px] text-[var(--systemSecondary)]">
            Curated shelves from YouTube Music with automatic lossless add-on resolution.
          </p>
        </div>

        <button
          type="button"
          onClick={() => refetch()}
          disabled={isFetching}
          className="flex items-center gap-1.5 rounded-full border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3.5 py-1.5 text-[12px] font-medium text-[var(--systemSecondary)] transition-colors hover:text-[var(--systemPrimary)] disabled:opacity-50"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${isFetching ? 'animate-spin' : ''}`} />
          <span>Refresh</span>
        </button>
      </div>

      {isLoading ? (
        <div className="space-y-8">
          {[0, 1].map((row) => (
            <div key={row} className="space-y-3">
              <div className="h-5 w-44 animate-pulse rounded bg-[var(--systemQuinary)]" />
              <div className="flex gap-4 overflow-hidden">
                {[0, 1, 2, 3, 4].map((card) => (
                  <div key={card} className="w-[184px] shrink-0 space-y-2">
                    <div className="aspect-square w-full animate-pulse rounded-[10px] bg-[var(--systemQuinary)]" />
                    <div className="h-3.5 w-32 animate-pulse rounded bg-[var(--systemQuinary)]" />
                    <div className="h-3 w-24 animate-pulse rounded bg-[var(--systemQuinary)]" />
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      ) : isError ? (
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="text-[15px] font-semibold text-[var(--systemPrimary)]">
            Unable to load Home Feed
          </div>
          <p className="mt-1 text-[13px] text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : 'Check your internet connection and try again.'}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 rounded-full bg-[var(--button-pill-bg)] px-4 py-1.5 text-[13px] font-semibold text-[var(--button-pill-color)]"
          >
            Try Again
          </button>
        </div>
      ) : !data || data.shelves.length === 0 ? (
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-8 text-center">
          <div className="text-[17px] font-semibold text-[var(--systemPrimary)]">
            Your Home Feed is empty
          </div>
          <p className="mx-auto mt-1.5 max-w-md text-[13px] text-[var(--systemSecondary)]">
            Start by searching for any song, artist, or album — BitChord will automatically resolve
            installed lossless add-ons or fall back seamlessly to YouTube Music.
          </p>
          <button
            type="button"
            onClick={() => setActiveSection('search')}
            className="mt-5 inline-flex items-center gap-2 rounded-full bg-[var(--keyColorBG)] px-5 py-2 text-[13px] font-semibold text-white transition-transform active:scale-95"
          >
            <Search className="h-4 w-4" />
            <span>Open Search</span>
          </button>
        </div>
      ) : (
        <div className="space-y-9">
          {data.shelves.map((shelf, idx) => (
            <ShelfRow key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}
        </div>
      )}
    </div>
  );
}
