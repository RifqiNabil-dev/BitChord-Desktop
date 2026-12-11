import { useState } from 'react';
import {
  ChevronLeft,
  Disc3,
  RefreshCw,
  Shuffle,
} from 'lucide-react';
import { CatalogShelfView, ClickableArtists } from '@/components/CatalogShelfView';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { MotionArtwork } from '@/components/MotionArtwork';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { TrackActionMenu } from '@/components/TrackActionMenu';
import {
  useAlbumDetailQuery,
  useAppleAlbumArtworkQuery,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import { highestArtwork, sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatTimeMs, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface AlbumViewProps {
  browseId: string;
  initialTitle?: string;
  initialThumbnail?: string | null;
}

export function AlbumView({ browseId, initialTitle, initialThumbnail }: AlbumViewProps) {
  const { t } = useI18n();
  const { data, isLoading, isError, error, refetch } = useAlbumDetailQuery(browseId);
  const [descExpanded, setDescExpanded] = useState(false);
  const [openMenuKey, setOpenMenuKey] = useState<string | null>(null);

  const goBackDetail = usePlayerStore((s) => s.goBackDetail);
  const playContextNow = usePlayerStore((s) => s.playContextNow);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);

  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const status = usePlayerStore((s) => s.playback.status);
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const isPlaying = status === 'playing' || status === 'buffering';

  const { data: uiPrefs } = useUiContentPreferencesQuery();
  const appleAnimatedArtwork = uiPrefs?.appleAnimatedArtwork ?? true;
  const { data: appleArtwork } = useAppleAlbumArtworkQuery(
    data?.title,
    data?.artists.map((a) => a.name).join(', '),
    appleAnimatedArtwork && Boolean(data?.title),
  );

  const backButton = (
    <div className="mx-[var(--body-gutter)] pt-4">
      <button
        type="button"
        onClick={goBackDetail}
        aria-label={t('commonBack')}
        title={t('commonBack')}
        className="inline-grid size-9 place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
      >
        <ChevronLeft size={20} strokeWidth={2.2} />
      </button>
    </div>
  );

  if (isLoading && !data) {
    return (
      <div>
        {backButton}
        <div className="mx-[var(--body-gutter)] mt-5 mb-10 grid grid-cols-1 gap-x-[34px] gap-y-5 md:grid-cols-[270px_minmax(0,1fr)]">
          <div className="aspect-square w-[270px] animate-pulse overflow-hidden rounded-[var(--radius-artwork-large)] bg-[var(--skeleton-fill)]">
            {initialThumbnail && (
              <img
                src={sizedArtwork(initialThumbnail, 320) ?? initialThumbnail}
                alt={initialTitle ?? 'Album'}
                referrerPolicy="no-referrer"
                className="size-full object-cover opacity-60"
              />
            )}
          </div>
          <div className="flex flex-col justify-end space-y-3 py-4">
            <div className="h-7 w-64 animate-pulse rounded bg-[var(--skeleton-fill)]" />
            <div className="h-6 w-44 animate-pulse rounded bg-[var(--skeleton-fill)]" />
            <div className="h-4 w-52 animate-pulse rounded bg-[var(--skeleton-fill)]" />
            <div className="flex gap-3 pt-4">
              <div className="size-9 animate-pulse rounded-full bg-[var(--skeleton-fill)]" />
              <div className="h-9 w-[150px] animate-pulse rounded-full bg-[var(--skeleton-fill)]" />
            </div>
          </div>
        </div>
        <div className="mx-[var(--body-gutter)] space-y-1">
          {Array.from({ length: 8 }).map((_, i) => (
            <div key={i} className="h-[46px] animate-pulse rounded-[6px] bg-[var(--skeleton-fill)]" />
          ))}
        </div>
      </div>
    );
  }

  if (isError || !data) {
    return (
      <div>
        {backButton}
        <div className="mx-[var(--body-gutter)] mt-6 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('albumUnableToLoad')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : t('commonCheckConnection')}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 inline-flex items-center gap-1.5 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            <RefreshCw size={14} />
            <span>{t('commonRetry')}</span>
          </button>
        </div>
      </div>
    );
  }

  const coverUrl = data.thumbnailUrl ?? initialThumbnail ?? null;
  const tracks = data.tracks;
  const canPlay = tracks.length > 0;
  const albumPlaying = tracks.some((t) => t.videoId === currentVideoId);
  const artistNames = data.artists.map((a) => a.name).join(', ');

  const handleTrackClick = (track: Track, index: number) => {
    if (currentVideoId === track.videoId) {
      togglePlayPause();
    } else {
      playContextNow(tracks, index, { shuffle: false, sourceTitle: data.title });
    }
  };

  return (
    <div>
      {backButton}

      {/* Upstream DetailHeader layout */}
      <header className="mx-[var(--body-gutter)] mb-10 grid grid-cols-[auto_minmax(0,1fr)] grid-rows-[auto_1fr_auto] gap-x-[34px] pt-5 [grid-template-areas:'artwork_headings'_'artwork_description'_'artwork_actions'] max-md:grid-cols-[1fr] max-md:grid-rows-[auto] max-md:justify-items-center max-md:pt-3 max-md:text-center max-md:[grid-template-areas:'artwork'_'headings'_'actions'_'description']">
        <div className="relative w-[270px] self-start rounded-[var(--radius-artwork-large)] shadow-[0_10px_20px_0_var(--radiosityShadowColor)] [grid-area:artwork] max-lg:w-[220px]">
          {coverUrl && (
            <img
              src={sizedArtwork(coverUrl, 120) ?? coverUrl}
              alt=""
              aria-hidden="true"
              referrerPolicy="no-referrer"
              className="pointer-events-none absolute inset-0 -z-10 scale-[0.88] rounded-[var(--radius-artwork-large)] object-cover opacity-30 blur-[20px] saturate-200"
            />
          )}
          <div className="artwork-stroke relative aspect-square w-full overflow-hidden rounded-[var(--radius-artwork-large)] bg-[var(--genericJoeColor)]">
            {coverUrl ? (
              <img
                src={highestArtwork(coverUrl) ?? coverUrl}
                alt={data.title}
                referrerPolicy="no-referrer"
                className="size-full object-cover"
              />
            ) : (
              <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                <Disc3 size={64} />
              </div>
            )}
            <MotionArtwork
              src={appleArtwork?.animatedVideoUrl}
              poster={
                appleArtwork?.posterUrl ??
                (coverUrl ? (highestArtwork(coverUrl) ?? coverUrl) : null)
              }
              active={appleAnimatedArtwork && !nowPlayingOpen && status !== 'paused'}
              className="absolute inset-0 size-full object-cover"
            />
            {albumPlaying && (
              <PlayingIndicator
                playing={isPlaying}
                className="pointer-events-none absolute right-3 bottom-3 z-10"
              />
            )}
          </div>
        </div>

        <div className="flex flex-col pt-7 [grid-area:headings] max-md:items-center max-md:pt-5">
          <h1 className="flex items-center type-large-title-emphasized leading-[30px] text-[var(--systemPrimary)] max-md:justify-center">
            <span className="min-w-0 break-words">{data.title}</span>
            {data.isExplicit && <ExplicitBadge size={16} />}
          </h1>
          {data.artists.length > 0 && (
            <div className="type-large-title leading-[30px] text-[var(--keyColor)]">
              <ClickableArtists artists={data.artists} />
            </div>
          )}
          <div className="mt-1 type-callout-emphasized text-[var(--systemSecondary)]">
            {[data.subtitle, data.meta].filter(Boolean).join(' · ')}
          </div>
        </div>

        {data.description && (
          <div className="mt-8 flex max-w-[460px] items-end type-body-tall text-[var(--systemSecondary)] [grid-area:description] max-md:mt-5">
            <p className={descExpanded ? 'min-w-0' : 'line-clamp-3 min-w-0'}>{data.description}</p>
            {!descExpanded && data.description.length > 180 && (
              <button
                type="button"
                onClick={() => setDescExpanded(true)}
                className="shrink-0 ps-[5px] type-subhead-emphasized text-[var(--systemPrimary)]"
              >
                {t('commonMore')}
              </button>
            )}
          </div>
        )}

        <div className="mt-3.5 flex items-center gap-3.5 self-end [grid-area:actions]">
          <button
            type="button"
            onClick={() => canPlay && playContextNow(tracks, 0, { shuffle: true, sourceTitle: data.title })}
            disabled={!canPlay}
            aria-label={t('playerShuffle')}
            className="grid size-9 place-items-center rounded-full border-[0.75px] border-[var(--systemQuaternary)] bg-[var(--systemQuinary)] text-[var(--systemPrimary)] disabled:opacity-40 enabled:hover:bg-[var(--systemQuaternary)]"
          >
            <Shuffle size={18} strokeWidth={2.2} />
          </button>
          <button
            type="button"
            onClick={() => canPlay && playContextNow(tracks, 0, { shuffle: false, sourceTitle: data.title })}
            disabled={!canPlay}
            className="inline-flex h-9 min-w-[150px] items-center justify-center gap-1.5 rounded-full bg-[var(--button-pill-background-color)] px-3 type-title-3-emphasized text-[var(--button-pill-color)] disabled:opacity-40 enabled:hover:opacity-90"
          >
            <PlayIcon size={18} />
            <span>{t('commonPlay')}</span>
          </button>
        </div>
      </header>

      {/* Numbered Album TrackList (upstream 46px rows with hairline top borders) */}
      <section className="mx-[var(--body-gutter)]" aria-label="Songs">
        {tracks.map((track, idx) => {
          const rowKey = `${track.videoId}-${idx}`;
          const isCurrent = currentVideoId === track.videoId;
          const rowPlaying = isCurrent && isPlaying;
          const isMenuOpen = openMenuKey === rowKey;
          return (
            <div
              key={rowKey}
              onClick={() => handleTrackClick(track, idx)}
              data-current={isCurrent || undefined}
              data-menu-open={isMenuOpen || undefined}
              className="group/row relative grid h-[46px] cursor-pointer grid-cols-[minmax(0,1fr)_auto] items-center rounded-[var(--radius-track-row)] bg-transparent [contain:layout_style] before:pointer-events-none before:absolute before:inset-x-0 before:top-0 before:border-t-[0.5px] before:border-t-[var(--labelDivider)] hover:bg-[var(--tracklistHoverColor)] hover:before:border-t-transparent data-[menu-open]:bg-[var(--tracklistHoverColor)] data-[menu-open]:before:border-t-transparent data-current:bg-[color-mix(in_srgb,var(--systemPrimary)_12%,transparent)] data-current:before:border-t-transparent [&:hover+&]:before:border-t-transparent [&[data-menu-open]+&]:before:border-t-transparent [&[data-current]+&]:before:border-t-transparent"
            >
              <div className="flex h-full min-w-0 items-center gap-3">
                <div className="relative grid w-10 shrink-0 place-items-center">
                  <span className="type-body tabular-nums text-[var(--systemSecondary)] group-hover/row:invisible">
                    {isCurrent ? (
                      <PlayingIndicator
                        playing={rowPlaying}
                        plate={false}
                        className="text-[var(--keyColor)]"
                      />
                    ) : (
                      idx + 1
                    )}
                  </span>
                  <button
                    type="button"
                    aria-label={rowPlaying ? `Pause ${track.title}` : `Play ${track.title}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      handleTrackClick(track, idx);
                    }}
                    className="absolute inset-0 grid place-items-center text-[var(--systemPrimary)] opacity-0 group-hover/row:opacity-100"
                  >
                    {rowPlaying ? <PauseIcon size={16} /> : <PlayIcon size={16} />}
                  </button>
                </div>

                <div className="flex min-w-0 flex-col">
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
                  {track.artists.length > 0 &&
                    track.artist.toLowerCase() !== artistNames.toLowerCase() && (
                      <div className="truncate type-callout text-[var(--systemSecondary)]">
                        <ClickableArtists artists={track.artists} fallback={track.artist} />
                      </div>
                    )}
                </div>
              </div>

              <div className="relative flex items-center justify-end gap-1 pe-3">
                <div className={isMenuOpen ? 'flex items-center' : 'hidden items-center group-hover/row:flex'}>
                  <TrackActionMenu
                    track={track}
                    onOpenChange={(open) =>
                      setOpenMenuKey((prev) => (open ? rowKey : prev === rowKey ? null : prev))
                    }
                    triggerClassName={`grid size-7 place-items-center rounded-full transition-colors hover:bg-[var(--systemQuinary)] ${
                      isMenuOpen
                        ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                        : 'text-[var(--keyColor)]'
                    }`}
                  />
                </div>
                <span
                  className={`type-body tabular-nums text-[var(--systemSecondary)] ${
                    isMenuOpen ? 'hidden' : 'group-hover/row:hidden'
                  }`}
                >
                  {track.durationMs ? formatTimeMs(track.durationMs) : '—'}
                </span>
              </div>
            </div>
          );
        })}
      </section>

      <footer className="mx-[var(--body-gutter)] mt-[34px] px-3 pb-10 type-body-tall text-[var(--systemSecondary)]">
        {data.subtitle && <p>{data.subtitle}</p>}
        {data.meta && <p>{data.meta}</p>}
        {artistNames && <p>{artistNames}</p>}
      </footer>

      {data.moreShelves.length > 0 && (
        <div className="bg-[var(--shelfBG)] pb-8">
          {data.moreShelves.map((shelf, idx) => (
            <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}
        </div>
      )}
    </div>
  );
}
