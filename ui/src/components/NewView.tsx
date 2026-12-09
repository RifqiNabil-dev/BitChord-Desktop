import { RefreshCw } from 'lucide-react';
import { CatalogShelfView } from '@/components/CatalogShelfView';
import { useExploreFeedQuery } from '@/hooks/useMusicQueries';

/**
 * New / Explore view ported from upstream NewPage.tsx, backed by InnerTube
 * `FEmusic_explore` (New albums & singles, Trending, Charts).
 */
export function NewView() {
  const { data: shelves = [], isLoading, isError, error, refetch, isFetching } =
    useExploreFeedQuery();

  return (
    <div>
      <div className="mx-[var(--body-gutter)] flex items-center justify-between pt-4">
        <h1 className="type-header-emphasized text-[var(--systemPrimary)]">New</h1>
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

      {isLoading ? (
        <div className="space-y-9 pt-9">
          {[0, 1].map((row) => (
            <div key={row} className="space-y-3.5 px-[var(--body-gutter)]">
              <div className="h-[22px] w-48 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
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
            Unable to load New &amp; Explore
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
            No new releases available
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            Try refreshing to fetch the latest YouTube Music Explore shelves.
          </p>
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
