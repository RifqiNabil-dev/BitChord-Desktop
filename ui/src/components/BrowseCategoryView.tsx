import { useState } from 'react';
import { ChevronLeft, Disc3, RefreshCw } from 'lucide-react';
import { CatalogShelfView, ClickableArtists } from '@/components/CatalogShelfView';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { TrackActionMenu } from '@/components/TrackActionMenu';
import { useBrowseCategoryQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatTimeMs } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface BrowseCategoryViewProps {
  browseId: string;
  params?: string | null;
  initialTitle?: string;
}

/**
 * Detail view for Moods & Genres tiles and Browse playlists, ported from
 * upstream BrowsePage.tsx.
 */
export function BrowseCategoryView({
  browseId,
  params,
  initialTitle,
}: BrowseCategoryViewProps) {
  const { t } = useI18n();
  const goBackDetail = usePlayerStore((s) => s.goBackDetail);
  const playContextNow = usePlayerStore((s) => s.playContextNow);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const status = usePlayerStore((s) => s.playback.status);
  const isPlaying = status === 'playing' || status === 'buffering';
  const [openMenuKey, setOpenMenuKey] = useState<string | null>(null);

  const { data, isLoading, isError, error, refetch } = useBrowseCategoryQuery(
    browseId,
    params,
    initialTitle,
  );

  const title = data?.title || initialTitle || t('commonBrowse');

  return (
    <div>
      <div className="mx-[var(--body-gutter)] flex items-center gap-3 pt-4">
        <button
          type="button"
          onClick={goBackDetail}
          aria-label={t('commonBack')}
          title={t('commonBack')}
          className="inline-grid size-9 flex-none place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
        >
          <ChevronLeft size={20} strokeWidth={2.2} />
        </button>
        <h1 className="min-w-0 truncate type-header-emphasized text-[var(--systemPrimary)]">
          {title}
        </h1>
      </div>

      {isLoading && !data ? (
        <div className="space-y-9 pt-9">
          {[0, 1].map((row) => (
            <div key={row} className="space-y-3.5 px-[var(--body-gutter)]">
              <div className="h-[22px] w-44 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
              <div className="grid grid-cols-4 gap-5 lg:grid-cols-5 xl:grid-cols-6">
                {Array.from({ length: 6 }).map((_, card) => (
                  <div key={card} className="space-y-2">
                    <div className="aspect-square w-full animate-pulse rounded-[7px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-3/4 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      ) : isError || !data ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('browseUnableToLoad', { title })}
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
      ) : (
        <div>
          {data.shelves.map((shelf, idx) => (
            <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}

          {data.tracks.length > 0 && (
            <section className="mx-[var(--body-gutter)] pt-8" aria-label="Songs">
              <div className="divide-y divide-[var(--labelDivider)]/60 border-t border-b border-[var(--labelDivider)]/60">
                {data.tracks.map((track, idx) => {
                  const rowKey = `${track.videoId}-${idx}`;
                  const isCurrent = currentVideoId === track.videoId;
                  const rowPlaying = isCurrent && isPlaying;
                  const isMenuOpen = openMenuKey === rowKey;
                  return (
                    <div
                      key={rowKey}
                      onClick={() =>
                        isCurrent
                          ? togglePlayPause()
                          : playContextNow(data.tracks, idx, { sourceTitle: title })
                      }
                      data-menu-open={isMenuOpen || undefined}
                      className={`group/row flex h-[54px] cursor-pointer items-center gap-3 rounded-[8px] px-2 transition-colors ${
                        isCurrent
                          ? 'bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)]'
                          : isMenuOpen
                            ? 'bg-[var(--tracklistHoverColor)]'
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
                        <span className="absolute inset-0 grid place-items-center bg-[var(--lockupHoverBGColor)] text-white opacity-0 transition-opacity group-hover/row:opacity-100">
                          {rowPlaying ? <PauseIcon size={16} /> : <PlayIcon size={16} />}
                        </span>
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
                        </div>
                      </div>

                      <div
                        className={`flex items-center transition-opacity ${
                          isMenuOpen ? 'opacity-100' : 'opacity-0 group-hover/row:opacity-100'
                        }`}
                      >
                        <TrackActionMenu
                          track={track}
                          onOpenChange={(open) =>
                            setOpenMenuKey((prev) =>
                              open ? rowKey : prev === rowKey ? null : prev,
                            )
                          }
                          triggerClassName={`grid size-7 place-items-center rounded-full transition-colors hover:bg-[var(--systemQuinary)] ${
                            isMenuOpen
                              ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                              : 'text-[var(--keyColor)]'
                          }`}
                        />
                      </div>

                      <span className="w-12 text-right type-body tabular-nums text-[var(--systemSecondary)]">
                        {track.durationMs ? formatTimeMs(track.durationMs) : '—'}
                      </span>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {data.shelves.length === 0 && data.tracks.length === 0 && (
            <div className="mx-[var(--body-gutter)] py-20 text-center type-body text-[var(--systemSecondary)]">
              {t('commonNothingHere')}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
