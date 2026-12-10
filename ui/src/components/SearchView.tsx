import { useEffect, useMemo, useState } from 'react';
import { Disc3, ListEnd, ListStart } from 'lucide-react';
import {
  CircleArtistCard,
  ClickableArtists,
  SquareCatalogCard,
} from '@/components/CatalogShelfView';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { useMoodsAndGenresQuery, useSearchCatalogQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n, type I18nKey } from '@/lib/i18n';
import {
  formatTimeMs,
  type MoodCategory,
  type MoodCategoryGroup,
  type SearchFilter,
  type Track,
} from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const MUSIC_FILTERS: Array<{ id: SearchFilter; labelKey: I18nKey }> = [
  { id: 'songs', labelKey: 'commonSongs' },
  { id: 'albums', labelKey: 'commonAlbums' },
  { id: 'artists', labelKey: 'commonArtists' },
  { id: 'playlists', labelKey: 'commonPlaylists' },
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

/**
 * Single 16:9 Moods & Genres tile matching BitChord Web (`CategoryTiles.tsx`):
 * - Smooth `color` gradient fallback when `thumbnailUrl` is missing, loading, or fails.
 * - Grayscale cover art with `mix-blend-multiply` + `mix-blend-screen` duotone tint
 *   and bottom contrast scrim so the category title stays crisp.
 * - Solid 4px vertical accent bar on the left edge.
 */
function MoodCategoryTile({
  cat,
  onClick,
}: {
  cat: MoodCategory;
  onClick: (cat: MoodCategory) => void;
}) {
  const [imgLoaded, setImgLoaded] = useState(false);
  const [imgError, setImgError] = useState(false);

  const coverUrl = cat.thumbnailUrl?.trim() || null;

  useEffect(() => {
    setImgLoaded(false);
    setImgError(false);
  }, [coverUrl]);

  const showCover = Boolean(coverUrl && !imgError);
  const fadeStyle: React.CSSProperties = {
    opacity: imgLoaded ? 1 : 0,
    transition: 'opacity 300ms ease',
  };

  return (
    <li className="[content-visibility:auto] [contain-intrinsic-size:auto_160px]">
      <button
        type="button"
        onClick={() => onClick(cat)}
        style={
          {
            '--tile-color': cat.color,
            background: `radial-gradient(120% 90% at 100% 0%, color-mix(in srgb, ${cat.color} 70%, #ffffff) 0%, transparent 70%), linear-gradient(160deg, ${cat.color}, color-mix(in srgb, ${cat.color} 55%, #000000))`,
          } as React.CSSProperties
        }
        className="relative isolate flex aspect-video w-full items-end overflow-hidden rounded-[var(--radius-artwork-large)] px-3.5 py-3 text-left text-white [contain:layout_style_paint] transition-transform duration-200 ease-[var(--ease-out-panel)] hover:scale-[1.015] active:scale-[0.99]"
      >
        {showCover && (
          <>
            <img
              src={coverUrl!}
              alt=""
              referrerPolicy="no-referrer"
              loading="lazy"
              decoding="async"
              draggable={false}
              onLoad={() => setImgLoaded(true)}
              onError={() => setImgError(true)}
              className="pointer-events-none absolute inset-0 size-full object-cover grayscale contrast-[1.05]"
              style={{ ...fadeStyle, objectPosition: '50% 25%' }}
            />
            <span
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 mix-blend-multiply"
              style={{
                ...fadeStyle,
                background: 'color-mix(in srgb, var(--tile-color) 68%, #ffffff)',
              }}
            />
            <span
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 mix-blend-screen"
              style={{
                ...fadeStyle,
                background: 'color-mix(in srgb, var(--tile-color) 32%, #000000)',
              }}
            />
          </>
        )}
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 bottom-0 h-3/5 bg-[linear-gradient(to_top,rgba(0,0,0,0.45),transparent)]"
        />
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 left-0 w-[4px]"
          style={{ background: 'var(--tile-color)' }}
        />
        <span className="relative pl-1 type-title-2-emphasized [text-shadow:0_1px_8px_rgba(0,0,0,0.35)]">
          {cat.title}
        </span>
      </button>
    </li>
  );
}

/**
 * Search view:
 * - Landing: Moods & Genres 16:9 CategoryTiles (from FEmusic_moods_and_genres)
 * - Active query (submitted from the permanent Global TopSearchBar): Songs-first results
 *   with scope tabs: Songs, Albums, Artists, Playlists.
 */
export function SearchView() {
  const { t } = useI18n();
  const searchQuery = usePlayerStore((s) => s.searchQuery);
  const submitSearch = usePlayerStore((s) => s.submitSearch);
  const openBrowseCategory = usePlayerStore((s) => s.openBrowseCategory);
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const playbackStatus = usePlayerStore((s) => s.playback.status);
  const isPlayingNow = playbackStatus === 'playing' || playbackStatus === 'buffering';

  const [filter, setFilter] = useState<SearchFilter>('songs');

  // Always default to Songs whenever a new search query is submitted from TopSearchBar
  useEffect(() => {
    setFilter('songs');
  }, [searchQuery]);

  const { data: moodGroupsData, isLoading: moodsLoading } = useMoodsAndGenresQuery();
  const moodGroups = useMemo(() => {
    const raw =
      moodGroupsData && moodGroupsData.length > 0 ? moodGroupsData : FALLBACK_MOOD_GROUPS;
    return raw.filter((group) => {
      const normalized = group.title.trim().toLowerCase();
      return normalized !== 'for you' && normalized !== 'untuk anda';
    });
  }, [moodGroupsData]);

  const {
    data: catalog,
    isLoading,
    isError,
    error,
    refetch,
  } = useSearchCatalogQuery(searchQuery, filter);

  const tracks = useMemo(() => (catalog?.tracks ?? []).filter((t) => !t.isVideo), [catalog]);
  const albums = useMemo(() => catalog?.albums ?? [], [catalog]);
  const artists = useMemo(() => catalog?.artists ?? [], [catalog]);
  const playlists = useMemo(() => catalog?.playlists ?? [], [catalog]);

  const hasCurrentResults =
    filter === 'songs'
      ? tracks.length > 0
      : filter === 'albums'
        ? albums.length > 0
        : filter === 'artists'
          ? artists.length > 0
          : playlists.length > 0;

  const handleCategoryClick = (cat: MoodCategory) => {
    if (cat.params && cat.browseId) {
      openBrowseCategory(cat.browseId, { params: cat.params, title: cat.title });
    } else {
      submitSearch(cat.title);
    }
  };

  if (!searchQuery) {
    return (
      <div>
        {moodsLoading && !moodGroupsData ? (
          <div className="mx-[var(--body-gutter)] mt-8 mb-8 grid grid-cols-2 gap-5 sm:grid-cols-3 lg:grid-cols-4">
            {Array.from({ length: 12 }).map((_, i) => (
              <div
                key={i}
                className="aspect-video animate-pulse rounded-[var(--radius-artwork-large)] bg-[var(--skeleton-fill)]"
              />
            ))}
          </div>
        ) : (
          <div>
            {moodGroups.map((group) => (
              <section key={group.title} className="pt-3" aria-label={group.title}>
                <h2 className="mx-[var(--body-gutter)] type-title-2-emphasized text-[var(--systemPrimary)]">
                  {group.title || t('searchBrowseCategories')}
                </h2>
                <ul className="mx-[var(--body-gutter)] mt-3 mb-8 grid grid-cols-4 gap-5 max-lg:grid-cols-3 max-[607px]:grid-cols-2 max-[607px]:gap-2.5">
                  {group.items.map((cat) => (
                    <MoodCategoryTile
                      key={`${group.title}-${cat.title}-${cat.params ?? ''}`}
                      cat={cat}
                      onClick={handleCategoryClick}
                    />
                  ))}
                </ul>
              </section>
            ))}
          </div>
        )}
      </div>
    );
  }

  return (
    <div>
      {/* Segmented Scope Filter Bar: Songs, Albums, Artists, Playlists */}
      <div className="mx-[var(--body-gutter)] mt-1 mb-5 flex flex-wrap items-center gap-2">
        <div
          className="inline-flex gap-0.5 rounded-[9px] bg-[var(--segmentedControlBG)] p-0.5"
          role="group"
          aria-label={t('searchFilterAria')}
        >
          {MUSIC_FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              aria-pressed={filter === f.id}
              onClick={() => setFilter(f.id)}
              className="rounded-[7px] px-3 py-[3px] type-callout-emphasized text-[var(--systemSecondary)] transition-colors aria-pressed:bg-[var(--segmentedControlSelectedBG)] aria-pressed:text-[var(--systemPrimary)] aria-pressed:shadow-[0_1px_3px_rgb(0_0_0/0.12)]"
            >
              {t(f.labelKey)}
            </button>
          ))}
        </div>
      </div>

      {isLoading ? (
        filter === 'songs' ? (
          <div className="mx-[var(--body-gutter)] space-y-1.5 pt-1">
            {Array.from({ length: 10 }).map((_, i) => (
              <div
                key={i}
                className="flex h-[54px] items-center gap-3 rounded-[8px] bg-[var(--systemQuinary)]/60 px-2"
              >
                <div className="size-10 animate-pulse rounded-[5px] bg-[var(--skeleton-fill)]" />
                <div className="flex-1 space-y-1.5">
                  <div className="h-3.5 w-52 animate-pulse rounded bg-[var(--skeleton-fill)]" />
                  <div className="h-3 w-36 animate-pulse rounded bg-[var(--skeleton-fill)]" />
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div className="mx-[var(--body-gutter)] grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 pt-1">
            {Array.from({ length: 10 }).map((_, i) => (
              <div key={i} className="space-y-2">
                <div
                  className={`aspect-square w-full animate-pulse bg-[var(--skeleton-fill)] ${
                    filter === 'artists' ? 'rounded-full' : 'rounded-[7px]'
                  }`}
                />
                <div className="h-3.5 w-3/4 animate-pulse rounded bg-[var(--skeleton-fill)]" />
                <div className="h-3 w-1/2 animate-pulse rounded bg-[var(--skeleton-fill)]" />
              </div>
            ))}
          </div>
        )
      ) : isError ? (
        <div className="mx-[var(--body-gutter)] mt-6 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('searchFailed')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : t('searchUnableToReach')}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            {t('commonTryAgain')}
          </button>
        </div>
      ) : !hasCurrentResults ? (
        <div className="mx-[var(--body-gutter)] py-20 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('searchNoResults')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {t('searchNoResultsDesc', { query: searchQuery })}
          </p>
        </div>
      ) : (
        <div>
          {filter === 'songs' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Songs">
              <div className="divide-y divide-[var(--labelDivider)]/60 border-t border-b border-[var(--labelDivider)]/60">
                {tracks.map((track: Track) => {
                  const isCurrent = currentVideoId === track.videoId;
                  const rowPlaying = isCurrent && isPlayingNow;
                  return (
                    <div
                      key={track.videoId}
                      onClick={() => (isCurrent ? togglePlayPause() : playTrackNow(track))}
                      className={`group/row flex h-[54px] cursor-pointer items-center gap-3 rounded-[8px] px-2 transition-colors ${
                        isCurrent
                          ? 'bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)]'
                          : 'hover:bg-[var(--tracklistHoverColor)]'
                      }`}
                    >
                      <div className="artwork-stroke relative size-10 shrink-0 overflow-hidden rounded-[var(--radius-artwork-small)] bg-[var(--genericJoeColor)]">
                        {track.thumbnailUrl ? (
                          <img
                            src={sizedArtwork(track.thumbnailUrl, 60) ?? track.thumbnailUrl}
                            alt={track.title}
                            referrerPolicy="no-referrer"
                            loading="lazy"
                            className="size-full object-cover"
                          />
                        ) : (
                          <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                            <Disc3 size={16} />
                          </div>
                        )}
                        {isCurrent && (
                          <PlayingIndicator
                            playing={rowPlaying}
                            className="pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 group-hover/row:invisible"
                          />
                        )}
                        <div className="absolute inset-0 grid place-items-center bg-[var(--lockupHoverBGColor)] text-white opacity-0 transition-opacity duration-100 ease-in group-hover/row:opacity-100">
                          {rowPlaying ? <PauseIcon size={17} /> : <PlayIcon size={17} />}
                        </div>
                      </div>

                      <div className="min-w-0 flex-1">
                        <div className="flex min-w-0 items-center">
                          <span
                            className={`truncate type-body ${
                              isCurrent ? 'text-[var(--keyColor)]' : 'text-[var(--systemPrimary)]'
                            }`}
                          >
                            {track.title}
                          </span>
                          {track.isExplicit && <ExplicitBadge />}
                        </div>
                        <div className="truncate type-callout text-[var(--systemSecondary)]">
                          <ClickableArtists artists={track.artists} fallback={track.artist} />
                          {track.albumName && (
                            <>
                              {' · '}
                              {track.albumId ? (
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    openAlbum(track.albumId!, {
                                      title: track.albumName ?? undefined,
                                      thumbnailUrl: track.thumbnailUrl,
                                    });
                                  }}
                                  className="hover:text-[var(--systemPrimary)] hover:underline"
                                >
                                  {track.albumName}
                                </button>
                              ) : (
                                <span>{track.albumName}</span>
                              )}
                            </>
                          )}
                        </div>
                      </div>

                      <div className="flex items-center gap-0.5 opacity-0 transition-opacity group-hover/row:opacity-100">
                        <button
                          type="button"
                          title={t('playerPlayNext')}
                          aria-label={`${t('playerPlayNext')} ${track.title}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            queueNext(track);
                          }}
                          className="grid size-7 place-items-center rounded-full text-[var(--keyColor)] hover:bg-[var(--systemQuinary)]"
                        >
                          <ListStart size={14} />
                        </button>
                        <button
                          type="button"
                          title={t('playerAddToQueue')}
                          aria-label={`${t('playerAddToQueue')} ${track.title}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            queueEnd(track);
                          }}
                          className="grid size-7 place-items-center rounded-full text-[var(--keyColor)] hover:bg-[var(--systemQuinary)]"
                        >
                          <ListEnd size={14} />
                        </button>
                      </div>

                      <div className="w-12 text-right type-body tabular-nums text-[var(--systemSecondary)]">
                        {track.durationMs ? formatTimeMs(track.durationMs) : '—'}
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {filter === 'albums' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Albums">
              <ul className="grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-5 min-[1580px]:grid-cols-6">
                {albums.map((album) => (
                  <li key={`search-album-${album.id}`}>
                    <SquareCatalogCard item={album} />
                  </li>
                ))}
              </ul>
            </section>
          )}

          {filter === 'artists' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Artists">
              <ul className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-6">
                {artists.map((artist) => (
                  <li key={`search-artist-${artist.id}`}>
                    <CircleArtistCard item={artist} />
                  </li>
                ))}
              </ul>
            </section>
          )}

          {filter === 'playlists' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Playlists">
              <ul className="grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-5 min-[1580px]:grid-cols-6">
                {playlists.map((playlist) => (
                  <li key={`search-playlist-${playlist.id}`}>
                    <SquareCatalogCard item={playlist} />
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      )}
    </div>
  );
}
