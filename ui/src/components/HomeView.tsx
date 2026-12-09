import { RefreshCw, Search } from 'lucide-react';
import { CatalogShelfView } from '@/components/CatalogShelfView';
import { useHomeFeedQuery } from '@/hooks/useMusicQueries';
import type { CatalogItem, CatalogShelf, HomeShelf, Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function toCatalogShelf(shelf: HomeShelf): CatalogShelf {
  if (shelf.items && shelf.items.length > 0) {
    return {
      title: shelf.title,
      layout: shelf.layout || 'square',
      items: shelf.items,
    };
  }
  const items: CatalogItem[] = shelf.tracks.map((t) => ({
    kind: 'song',
    id: t.videoId,
    title: t.title,
    subtitle: t.artist || t.albumName || '',
    artists: t.artists,
    albumId: t.albumId,
    albumName: t.albumName,
    thumbnailUrl: t.thumbnailUrl,
    durationMs: t.durationMs,
    isExplicit: Boolean(t.isExplicit),
  }));
  return {
    title: shelf.title,
    layout: shelf.layout || 'square',
    items,
  };
}

function recentToShelf(tracks: Track[]): CatalogShelf {
  return {
    title: 'Recently Played',
    layout: 'tracks',
    items: tracks.slice(0, 16).map((t) => ({
      kind: 'song',
      id: t.videoId,
      title: t.title,
      subtitle: t.artist || t.albumName || '',
      artists: t.artists,
      albumId: t.albumId,
      albumName: t.albumName,
      thumbnailUrl: t.thumbnailUrl,
      durationMs: t.durationMs,
      isExplicit: Boolean(t.isExplicit),
    })),
  };
}

export function HomeView() {
  const { data, isLoading, isError, error, refetch, isFetching } = useHomeFeedQuery();
  const recentTracks = usePlayerStore((s) => s.recentTracks);
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);

  const shelves = (data?.shelves ?? [])
    .map(toCatalogShelf)
    .filter(
      (s) =>
        !(
          recentTracks.length > 0 &&
          s.title.trim().toLowerCase() === 'recently played'
        ),
    );

  return (
    <div>
      {/* Upstream PageHeader */}
      <div className="mx-[var(--body-gutter)] flex items-center justify-between pt-4">
        <h1 className="type-header-emphasized text-[var(--systemPrimary)]">Home</h1>
        <button
          type="button"
          onClick={() => refetch()}
          disabled={isFetching}
          className="inline-flex items-center gap-1.5 rounded-full bg-[var(--systemQuinary)] px-3 py-1.5 type-callout-emphasized text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)] hover:text-[var(--systemPrimary)] disabled:opacity-50"
        >
          <RefreshCw size={13} className={isFetching ? 'animate-spin' : ''} />
          <span>Refresh</span>
        </button>
      </div>

      {recentTracks.length > 0 && (
        <CatalogShelfView
          shelf={recentToShelf(recentTracks)}
          onTitleClick={() => setActiveSection('library-recent')}
        />
      )}

      {isLoading ? (
        <div className="space-y-9 pt-9">
          {[0, 1].map((row) => (
            <div key={row} className="space-y-3.5 px-[var(--body-gutter)]">
              <div className="h-[22px] w-44 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
              <div className="grid grid-cols-4 gap-5 lg:grid-cols-5 xl:grid-cols-6">
                {Array.from({ length: 6 }).map((_, card) => (
                  <div key={card} className="space-y-2">
                    <div className="aspect-square w-full animate-pulse rounded-[7px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-3/4 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-1/2 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      ) : isError ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            Unable to load Home Feed
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : 'Check your internet connection and try again.'}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            Try Again
          </button>
        </div>
      ) : shelves.length === 0 ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-8 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            Your Home Feed is empty
          </div>
          <p className="mx-auto mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
            Search for any song, artist, or album in the top bar — BitChord automatically resolves
            lossless add-ons or falls back seamlessly to YouTube Music.
          </p>
          <button
            type="button"
            onClick={() => {
              setActiveSection('search');
              window.setTimeout(() => window.dispatchEvent(new Event('bitchord:focus-search')), 30);
            }}
            className="mt-5 inline-flex items-center gap-2 rounded-full bg-[var(--keyColorBG)] px-5 py-2 type-body-emphasized text-white transition-transform active:scale-95"
          >
            <Search size={15} />
            <span>Explore Music</span>
          </button>
        </div>
      ) : (
        <div>
          {shelves.map((shelf, idx) => (
            <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}
        </div>
      )}
    </div>
  );
}
