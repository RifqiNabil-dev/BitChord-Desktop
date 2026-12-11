import { useEffect, useMemo, useState } from 'react';
import { ChevronLeft, Disc3, RefreshCw, Shuffle } from 'lucide-react';
import {
  CatalogShelfView,
  ShelfArrows,
  TrackLockupRow,
  useShelfScroll,
} from '@/components/CatalogShelfView';
import { ExplicitBadge, PlayIcon } from '@/components/icons/Transport';
import {
  useAppleArtistArtQuery,
  useArtistDetailQuery,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import { highestArtwork, sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import type { CatalogItem, CatalogShelf } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface ArtistViewProps {
  browseId: string;
  initialName?: string;
  initialThumbnail?: string | null;
}

function parseReleaseYear(subtitle: string): number {
  const match = subtitle.match(/\b(19|20)\d{2}\b/);
  return match ? Number(match[0]) : -1;
}

function pickLatestRelease(shelves: CatalogShelf[]): CatalogItem | null {
  const albums = shelves.flatMap((s) => s.items.filter((i) => i.kind === 'album'));
  if (albums.length === 0) return null;
  let best = albums[0]!;
  let bestYear = parseReleaseYear(best.subtitle);
  for (let i = 1; i < albums.length; i++) {
    const item = albums[i]!;
    const yr = parseReleaseYear(item.subtitle);
    if (yr > bestYear) {
      best = item;
      bestYear = yr;
    }
  }
  return best;
}

export function ArtistView({ browseId, initialName, initialThumbnail }: ArtistViewProps) {
  const { t } = useI18n();
  const { data, isLoading, isError, error, refetch } = useArtistDetailQuery(browseId);
  const { data: uiPrefs } = useUiContentPreferencesQuery();
  const appleArtistArt = uiPrefs?.appleArtistArt ?? true;
  const { data: appleArt } = useAppleArtistArtQuery(
    data?.name ?? initialName,
    appleArtistArt && Boolean(data?.name ?? initialName),
  );
  const [logoFailed, setLogoFailed] = useState(false);
  useEffect(() => {
    setLogoFailed(false);
  }, [appleArt?.logoUrl, browseId]);
  const goBackDetail = usePlayerStore((s) => s.goBackDetail);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const playContextNow = usePlayerStore((s) => s.playContextNow);

  const { ref: topRef, edges: topEdges, measure: measureTop, scrollPage: scrollTop } =
    useShelfScroll<HTMLDivElement>();

  const latestRelease = useMemo(
    () => (data ? pickLatestRelease(data.shelves) : null),
    [data],
  );

  if (isLoading && !data) {
    return (
      <div>
        <div className="relative h-[360px] w-full animate-pulse bg-[var(--skeleton-fill)]">
          <button
            type="button"
            onClick={goBackDetail}
            aria-label="Back"
            className="absolute top-4 left-[var(--body-gutter)] z-10 inline-grid size-9 place-items-center rounded-full bg-black/45 text-white ring-1 ring-white/20"
          >
            <ChevronLeft size={20} strokeWidth={2.2} />
          </button>
          {initialName && (
            <div className="absolute inset-x-0 bottom-8 text-center text-[40px] font-bold text-[var(--systemPrimary)]">
              {initialName}
            </div>
          )}
        </div>
        <div className="mx-[var(--body-gutter)] mt-8 grid grid-cols-1 gap-4 md:grid-cols-2">
          {Array.from({ length: 6 }).map((_, i) => (
            <div key={i} className="h-[55px] animate-pulse rounded-[6px] bg-[var(--skeleton-fill)]" />
          ))}
        </div>
      </div>
    );
  }

  if (isError || !data) {
    return (
      <div className="mx-[var(--body-gutter)] space-y-6 pt-4">
        <button
          type="button"
          onClick={goBackDetail}
          aria-label="Back"
          className="inline-grid size-9 place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]"
        >
          <ChevronLeft size={20} strokeWidth={2.2} />
        </button>
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('artistUnableToLoad')}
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

  const heroSrc =
    (appleArtistArt ? appleArt?.photoUrl : null) ?? data.heroImage ?? initialThumbnail ?? null;
  const artistLogo = appleArtistArt && !logoFailed ? (appleArt?.logoUrl ?? null) : null;
  const accentColor = appleArtistArt ? (appleArt?.accentColor ?? null) : null;
  const topSourceTitle = `${data.name}: Top Songs`;
  const hasTopSongs = data.topSongs.length > 0;

  return (
    <div>
      {/* Full-bleed upstream Artist Hero */}
      <header
        className="relative flex min-h-[340px] max-h-[min(540px,65vh)] w-full items-end justify-center overflow-hidden bg-[var(--genericJoeColor)]"
        style={accentColor ? { backgroundColor: accentColor } : undefined}
      >
        <button
          type="button"
          onClick={goBackDetail}
          aria-label={t('commonBack')}
          title={t('commonBack')}
          className="absolute top-4 left-[var(--body-gutter)] z-20 inline-grid size-9 place-items-center rounded-full bg-black/45 text-white shadow-[0_4px_16px_#00000033] ring-1 ring-white/20 transition-colors hover:bg-black/65"
        >
          <ChevronLeft size={20} strokeWidth={2.2} />
        </button>

        {heroSrc && (
          <img
            src={highestArtwork(heroSrc) ?? heroSrc}
            alt={data.name}
            referrerPolicy="no-referrer"
            className="absolute inset-0 size-full object-cover object-[50%_22%]"
          />
        )}

        {/* Left seam blur + melt next to sidebar */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 z-10 bg-[linear-gradient(90deg,var(--pageBG)_0%,color-mix(in_srgb,var(--pageBG)_75%,transparent)_4%,transparent_16%)]"
        />

        {/* Bottom melt into pageBG */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 z-10 bg-[linear-gradient(180deg,transparent_40%,color-mix(in_srgb,var(--pageBG)_72%,transparent)_78%,var(--pageBG)_100%)]"
        />

        {accentColor && (
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 z-10 opacity-35"
            style={{
              background: `radial-gradient(ellipse 80% 60% at 50% 0%, ${accentColor}, transparent 75%)`,
            }}
          />
        )}

        <div className="relative z-20 flex flex-col items-center gap-1.5 px-[var(--body-gutter)] pb-6 text-center">
          {artistLogo ? (
            <>
              <h1 className="sr-only">{data.name}</h1>
              <img
                src={artistLogo}
                alt={data.name}
                referrerPolicy="no-referrer"
                onError={() => setLogoFailed(true)}
                className="max-h-[76px] max-w-[min(420px,78vw)] object-contain drop-shadow-[0_2px_20px_rgba(0,0,0,0.55)]"
              />
            </>
          ) : (
            <h1 className="text-[clamp(34px,5vw,64px)] leading-[1.05] font-bold tracking-[-0.02em] text-[var(--systemPrimary)] [text-shadow:0_2px_20px_#00000059]">
              {data.name}
            </h1>
          )}
          {data.audience && (
            <p className="type-callout-emphasized text-[var(--systemSecondary)]">
              {data.audience}
            </p>
          )}
          <div className="mt-2.5 flex items-center gap-3">
            <button
              type="button"
              disabled={!hasTopSongs}
              onClick={() =>
                playContextNow(data.topSongs, 0, {
                  shuffle: false,
                  sourceTitle: topSourceTitle,
                })
              }
              aria-label={`Play ${data.name}`}
              className="grid size-14 place-items-center rounded-full bg-[var(--keyColorBG)] text-white shadow-[0_2px_10px_#0006,inset_0_0_2px_#ffffff1a] transition-transform disabled:opacity-40 enabled:hover:scale-[1.04] active:scale-95"
            >
              <PlayIcon size={26} />
            </button>
            <button
              type="button"
              disabled={!hasTopSongs}
              onClick={() =>
                playContextNow(data.topSongs, 0, {
                  shuffle: true,
                  sourceTitle: topSourceTitle,
                })
              }
              aria-label={`${t('playerShuffle')} ${data.name}`}
              title={t('artistShuffleTopSongs')}
              className="grid size-10 place-items-center rounded-full border border-white/15 bg-black/45 text-[var(--systemPrimary)] transition-transform disabled:opacity-40 enabled:hover:scale-[1.05] active:scale-95"
            >
              <Shuffle size={17} />
            </button>
          </div>
        </div>
      </header>

      {/* Upstream shared horizontal scroller pairing Latest Release with Top Songs */}
      {(latestRelease || hasTopSongs) && (
        <div className="group/shelf relative pt-9">
          <div
            ref={topRef}
            onScroll={measureTop}
            className="no-scrollbar flex flex-col gap-y-8 md:flex-row md:items-start md:gap-x-7 md:-my-[15px] md:px-[var(--body-gutter)] md:py-[15px] md:scroll-px-[var(--body-gutter)] md:overflow-x-auto md:overflow-y-hidden md:overscroll-x-none md:snap-x md:snap-mandatory md:scroll-smooth"
          >
            {latestRelease && (
              <section
                className="shrink-0 max-md:px-[var(--body-gutter)] md:snap-start"
                aria-label="Latest Release"
              >
                <div className="mb-3.5 flex min-h-[22px] items-center">
                  <h2 className="type-title-2-emphasized text-[var(--systemPrimary)]">
                    {t('artistLatestRelease')}
                  </h2>
                </div>
                <div
                  onClick={() =>
                    openAlbum(latestRelease.id, {
                      title: latestRelease.title,
                      thumbnailUrl: latestRelease.thumbnailUrl,
                    })
                  }
                  className="group/latest inline-flex max-w-full cursor-pointer items-center gap-4"
                >
                  <div className="artwork-stroke relative size-[184px] shrink-0 overflow-hidden rounded-[var(--radius-artwork-large)] bg-[var(--genericJoeColor)] shadow-[0_8px_24px_-6px_#00000066]">
                    {latestRelease.thumbnailUrl ? (
                      <img
                        src={
                          sizedArtwork(latestRelease.thumbnailUrl, 360) ??
                          latestRelease.thumbnailUrl
                        }
                        alt={latestRelease.title}
                        referrerPolicy="no-referrer"
                        className="size-full object-cover"
                      />
                    ) : (
                      <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                        <Disc3 size={48} />
                      </div>
                    )}
                    <div className="pointer-events-none absolute inset-0 bg-[var(--lockupHoverBGColor)] opacity-0 transition-opacity duration-100 ease-in group-hover/latest:opacity-100" />
                  </div>
                  <div className="flex min-w-0 max-w-[168px] flex-col gap-0.5">
                    {latestRelease.subtitle && (
                      <span className="truncate type-callout text-[var(--systemSecondary)]">
                        {latestRelease.subtitle}
                      </span>
                    )}
                    <span className="flex min-w-0 items-baseline type-body-emphasized text-[var(--systemPrimary)] group-hover/latest:underline">
                      <span className="line-clamp-2 min-w-0 break-words">
                        {latestRelease.title}
                      </span>
                      {latestRelease.isExplicit && <ExplicitBadge />}
                    </span>
                  </div>
                </div>
              </section>
            )}

            {hasTopSongs && (
              <section className="min-w-0 md:flex-none" aria-label="Top Songs">
                <div className="mb-3.5 flex min-h-[22px] items-center max-md:mx-[var(--body-gutter)]">
                  <h2 className="type-title-2-emphasized text-[var(--systemPrimary)]">
                    {t('artistTopSongs')}
                  </h2>
                </div>
                <ul className="no-scrollbar grid grid-flow-col grid-rows-[repeat(4,max-content)] auto-cols-[270px] gap-x-2.5 gap-y-0 *:min-w-0 *:snap-start max-md:overflow-x-auto max-md:px-[var(--body-gutter)] md:auto-cols-[295px] lg:auto-cols-[310px] lg:gap-x-5 xl:auto-cols-[330px]">
                  {data.topSongs.map((track, idx) => (
                    <li key={`${track.videoId}-${idx}`}>
                      <TrackLockupRow
                        track={track}
                        onPlay={() =>
                          playContextNow(data.topSongs, idx, {
                            shuffle: false,
                            sourceTitle: topSourceTitle,
                          })
                        }
                      />
                    </li>
                  ))}
                </ul>
              </section>
            )}
          </div>
          <ShelfArrows edges={topEdges} onPage={scrollTop} label="Top Songs" />
        </div>
      )}

      {data.shelves.map((shelf, idx) => (
        <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
      ))}

      {data.description && (
        <section
          className="mx-[var(--body-gutter)] mt-8 mb-10 max-w-[720px]"
          aria-label={`About ${data.name}`}
        >
          <h2 className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('artistAbout', { name: data.name })}
          </h2>
          <p className="mt-2 whitespace-pre-line type-body-tall text-[var(--systemSecondary)]">
            {data.description}
          </p>
        </section>
      )}
    </div>
  );
}
