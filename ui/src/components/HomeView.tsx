import { useEffect, useMemo, useRef } from 'react';
import { ChevronRight, RefreshCw, Search, Sparkles } from 'lucide-react';
import { CatalogShelfView } from '@/components/CatalogShelfView';
import {
  useHomeFeedQuery,
  useReplayStatsQuery,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import type { CatalogItem, CatalogShelf, HomeShelf, Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const RECENTS_SHELF_PATTERNS = [
  'recently played',
  'listen again',
  'baru diputar',
  'dengarkan lagi',
  'putar lagi',
];

const VIDEO_SHELF_PATTERNS = [
  'music video',
  'recommended music video',
  'video musik',
  'videos',
  'live performance',
];

const TOP_PICKS_SHELF_PATTERNS = [
  'quick picks',
  'top picks',
  'pilihan cepat',
  'pilihan teratas',
];

const MOODS_SHELF_PATTERNS = [
  'mood',
  'genre',
  'suasana',
  'feel good',
  'chill',
  'energize',
  'workout',
  'focus',
  'commute',
  'party',
  'sleep',
  'romance',
];

function matchesAnyPattern(title: string, patterns: string[]): boolean {
  const lower = title.trim().toLowerCase();
  return patterns.some((pat) => lower.includes(pat));
}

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
  const {
    data,
    isLoading,
    isError,
    error,
    refetch,
    isFetching,
    fetchNextPage,
    hasNextPage,
    isFetchingNextPage,
  } = useHomeFeedQuery();
  const { data: prefs } = useUiContentPreferencesQuery();
  const { t } = useI18n();
  const recentTracks = usePlayerStore((s) => s.recentTracks);
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const setReplayModalOpen = usePlayerStore((s) => s.setReplayModalOpen);
  const loadMoreRef = useRef<HTMLDivElement | null>(null);

  const hideRecents = Boolean(prefs?.hideRecents);
  const hideVideosFromHome = Boolean(prefs?.hideVideosFromHome);
  const hideTopPicks = Boolean(prefs?.hideTopPicks);
  const hideMoods = Boolean(prefs?.hideMoods);

  const now = new Date();
  const isDecember = now.getMonth() === 11;
  const currentYear = now.getFullYear();
  const { data: replayStats } = useReplayStatsQuery(currentYear, isDecember);
  const showReplayBanner = isDecember && Boolean(replayStats?.hasHistory);

  const mergedHomeShelves = useMemo(() => {
    const seenTitles = new Set<string>();
    const merged: HomeShelf[] = [];
    for (const page of data?.pages ?? []) {
      for (const shelf of page.shelves) {
        const normalizedTitle = shelf.title.trim().toLowerCase();
        if (!normalizedTitle || seenTitles.has(normalizedTitle)) {
          continue;
        }
        seenTitles.add(normalizedTitle);
        merged.push(shelf);
      }
    }
    return merged;
  }, [data?.pages]);

  useEffect(() => {
    const sentinel = loadMoreRef.current;
    if (!sentinel || !hasNextPage) return;

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting) && hasNextPage && !isFetchingNextPage) {
          void fetchNextPage();
        }
      },
      { rootMargin: '400px 0px' },
    );

    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [hasNextPage, isFetchingNextPage, fetchNextPage]);

  const shelves = mergedHomeShelves
    .map((shelf) => {
      if (!hideVideosFromHome) return toCatalogShelf(shelf);
      const filteredTracks = shelf.tracks.filter((track) => !track.isVideo);
      const videoIds = new Set(shelf.tracks.filter((track) => track.isVideo).map((track) => track.videoId));
      const filteredItems = shelf.items?.filter((item) => !videoIds.has(item.id));
      return toCatalogShelf({
        ...shelf,
        tracks: filteredTracks,
        items: filteredItems,
      });
    })
    .filter((s) => {
      if (s.items.length === 0) return false;
      if (hideRecents && matchesAnyPattern(s.title, RECENTS_SHELF_PATTERNS)) return false;
      if (hideVideosFromHome && matchesAnyPattern(s.title, VIDEO_SHELF_PATTERNS)) return false;
      if (hideTopPicks && matchesAnyPattern(s.title, TOP_PICKS_SHELF_PATTERNS)) return false;
      if (hideMoods && matchesAnyPattern(s.title, MOODS_SHELF_PATTERNS)) return false;
      if (
        !hideRecents &&
        recentTracks.length > 0 &&
        s.title.trim().toLowerCase() === 'recently played'
      ) {
        return false;
      }
      return true;
    });

  return (
    <div>
      {/* Upstream PageHeader */}
      <div className="mx-[var(--body-gutter)] flex items-center justify-between pt-4">
        <h1 className="type-header-emphasized text-[var(--systemPrimary)]">{t('homeTitle')}</h1>
        <button
          type="button"
          onClick={() => refetch()}
          disabled={isFetching && !isFetchingNextPage}
          className="inline-flex items-center gap-1.5 rounded-full bg-[var(--systemQuinary)] px-3 py-1.5 type-callout-emphasized text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)] hover:text-[var(--systemPrimary)] disabled:opacity-50"
        >
          <RefreshCw size={13} className={isFetching && !isFetchingNextPage ? 'animate-spin' : ''} />
          <span>{t('homeRefresh')}</span>
        </button>
      </div>

      {/* Automatic December Replay Banner Card */}
      {showReplayBanner && replayStats && (
        <div className="mx-[var(--body-gutter)] mt-5">
          <button
            type="button"
            onClick={() => setReplayModalOpen(true)}
            className="group relative flex w-full items-center justify-between gap-4 overflow-hidden rounded-[18px] border border-white/15 bg-[var(--systemQuinary)] px-6 py-5 text-left transition-transform duration-200 hover:scale-[1.005] active:scale-[0.995]"
          >
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 opacity-60 transition-opacity duration-300 group-hover:opacity-80"
              style={{
                background:
                  'radial-gradient(ellipse 65% 120% at 8% 50%, color-mix(in srgb, var(--keyColor) 45%, transparent), transparent 72%), radial-gradient(ellipse 55% 110% at 92% 20%, rgba(255, 118, 145, 0.25), transparent 70%)',
              }}
            />
            <div className="relative flex min-w-0 items-center gap-4">
              <div className="flex size-12 shrink-0 items-center justify-center rounded-[14px] bg-[var(--keyColor)]/25 text-[var(--keyColor)] shadow-inner backdrop-blur-md">
                <Sparkles className="h-6 w-6" />
              </div>
              <div className="min-w-0">
                <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--keyColor)] uppercase">
                  {t('homeYearInMusic')}
                </div>
                <div className="mt-0.5 text-[22px] leading-[26px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
                  Replay {replayStats.year}
                </div>
                <p className="tabular-nums mt-0.5 truncate text-[13px] text-[var(--systemSecondary)]">
                  {replayStats.totalMinutesListened > 0
                    ? t('homeMinutesListened', {
                        minutes: replayStats.totalMinutesListened.toLocaleString(),
                      })
                    : t('homeStatsReady')}{' '}
                  · {t('homePlaysCount', { count: replayStats.totalPlays.toLocaleString() })}
                  {replayStats.topArtists[0]
                    ? ` · ${t('homeTopArtist', { artist: replayStats.topArtists[0].artist })}`
                    : ''}
                </p>
              </div>
            </div>

            <div className="relative inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12.5px] font-semibold text-[var(--button-pill-color)] shadow-sm">
              <span>{t('homeViewReplay')}</span>
              <ChevronRight className="h-4 w-4 transition-transform group-hover:translate-x-0.5" />
            </div>
          </button>
        </div>
      )}

      {!hideRecents && recentTracks.length > 0 && (
        <CatalogShelfView
          shelf={{
            ...recentToShelf(recentTracks),
            title: t('navRecentlyPlayed'),
          }}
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
            {t('homeUnableToLoad')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : t('commonCheckConnection')}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            {t('commonTryAgain')}
          </button>
        </div>
      ) : shelves.length === 0 ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-8 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('homeEmptyTitle')}
          </div>
          <p className="mx-auto mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
            {t('homeEmptyDesc')}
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
            <span>{t('homeExploreMusic')}</span>
          </button>
        </div>
      ) : (
        <div>
          {shelves.map((shelf, idx) => (
            <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}

          {isFetchingNextPage && (
            <div className="space-y-3.5 px-[var(--body-gutter)] pt-9">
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
          )}

          {hasNextPage && <div ref={loadMoreRef} className="h-6" aria-hidden="true" />}
        </div>
      )}
    </div>
  );
}
