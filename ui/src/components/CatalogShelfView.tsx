import { useCallback, useEffect, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight, Disc3, ListEnd, ListPlus, ListStart, User } from 'lucide-react';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import type { ArtistRef, CatalogItem, CatalogShelf, Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

export function catalogItemToTrack(item: CatalogItem): Track {
  return {
    videoId: item.id,
    title: item.title,
    artist: item.artists.map((a) => a.name).join(', ') || item.subtitle,
    artists: item.artists,
    albumId: item.albumId,
    albumName: item.albumName,
    durationMs: item.durationMs,
    thumbnailUrl: item.thumbnailUrl,
    isVideo: Boolean(item.isVideo),
    isExplicit: item.isExplicit,
    queueTier: 'CONTEXT',
    queueEntryId: null,
    playbackSource: 'YouTube Music',
  };
}

export function ClickableArtists({
  artists,
  fallback,
  className = '',
}: {
  artists: ArtistRef[];
  fallback?: string;
  className?: string;
}) {
  const openArtist = usePlayerStore((s) => s.openArtist);

  if (artists.length === 0) {
    return <span className={className}>{fallback ?? ''}</span>;
  }

  return (
    <span className={className}>
      {artists.map((artist, idx) => (
        <span key={`${artist.name}-${idx}`}>
          {idx > 0 && ', '}
          {artist.browseId ? (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                openArtist(artist.browseId!, { name: artist.name });
              }}
              className="hover:text-[var(--systemPrimary)] hover:underline"
            >
              {artist.name}
            </button>
          ) : (
            artist.name
          )}
        </span>
      ))}
    </span>
  );
}

export function useShelfScroll<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const rafRef = useRef<number>(0);
  const [edges, setEdges] = useState({ start: true, end: true });

  const measure = useCallback(() => {
    const el = ref.current;
    if (!el) return;
    const start = el.scrollLeft <= 2;
    const end = el.scrollLeft + el.clientWidth >= el.scrollWidth - 2;
    setEdges((prev) => (prev.start === start && prev.end === end ? prev : { start, end }));
  }, []);

  const onScroll = useCallback(() => {
    if (rafRef.current) return;
    rafRef.current = requestAnimationFrame(() => {
      rafRef.current = 0;
      measure();
    });
  }, [measure]);

  useEffect(() => {
    measure();
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => {
      ro.disconnect();
      cancelAnimationFrame(rafRef.current);
      rafRef.current = 0;
    };
  }, [measure]);

  const scrollPage = useCallback((dir: -1 | 1) => {
    const el = ref.current;
    if (!el) return;
    const gutter = Number.parseFloat(getComputedStyle(el).paddingInlineStart) || 0;
    el.scrollBy({
      left: dir * Math.max(320, el.clientWidth - gutter * 2),
      behavior: 'smooth',
    });
  }, []);

  return { ref, edges, measure: onScroll, scrollPage };
}

export function ShelfArrows({
  edges,
  onPage,
  label,
}: {
  edges: { start: boolean; end: boolean };
  onPage: (dir: -1 | 1) => void;
  label: string;
}) {
  const base =
    'absolute top-1/2 z-10 hidden h-[52px] w-7 -translate-y-1/2 place-items-center rounded-full border border-[var(--labelDivider)] bg-[var(--systemStandardThickMaterialSover)] text-[var(--systemSecondary)] opacity-0 transition-[opacity,background-color,color] duration-[var(--duration-arrow)] ease-linear hover:text-[var(--systemPrimary)] disabled:pointer-events-none lg:grid lg:enabled:group-hover/shelf:opacity-100';
  return (
    <>
      <button
        type="button"
        disabled={edges.start}
        onClick={() => onPage(-1)}
        aria-label={`Previous ${label}`}
        className={`${base} left-1.5`}
      >
        <ChevronLeft size={20} strokeWidth={2.4} />
      </button>
      <button
        type="button"
        disabled={edges.end}
        onClick={() => onPage(1)}
        aria-label={`Next ${label}`}
        className={`${base} right-1.5`}
      >
        <ChevronRight size={20} strokeWidth={2.4} />
      </button>
    </>
  );
}

/** Square Album, Playlist, or Song Lockup Card matching upstream Lockups.tsx */
export function SquareCatalogCard({ item }: { item: CatalogItem }) {
  const { t } = useI18n();
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const openArtist = usePlayerStore((s) => s.openArtist);
  const openPlaylist = usePlayerStore((s) => s.openPlaylist);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const isPlaying = usePlayerStore(
    (s) => s.playback.status === 'playing' || s.playback.status === 'buffering',
  );

  const isSong = item.kind === 'song';
  const isCurrent = isSong && currentVideoId === item.id;

  const handlePrimaryClick = () => {
    if (item.kind === 'album') {
      openAlbum(item.id, { title: item.title, thumbnailUrl: item.thumbnailUrl });
    } else if (item.kind === 'artist') {
      openArtist(item.id, { name: item.title, thumbnailUrl: item.thumbnailUrl });
    } else if (item.kind === 'playlist') {
      openPlaylist(item.id.startsWith('VL') ? item.id : `VL${item.id}`, {
        title: item.title,
        thumbnailUrl: item.thumbnailUrl,
      });
    } else if (isSong) {
      playTrackNow(catalogItemToTrack(item));
    }
  };

  return (
    <div
      className="group/card flex min-w-0 cursor-pointer flex-col [contain:layout_style]"
      onClick={handlePrimaryClick}
    >
      <div className="artwork-stroke relative aspect-square w-full overflow-hidden rounded-[var(--radius-artwork-medium)] bg-[var(--genericJoeColor)]">
        {item.thumbnailUrl ? (
          <img
            src={sizedArtwork(item.thumbnailUrl, 280) ?? item.thumbnailUrl}
            alt={item.title}
            referrerPolicy="no-referrer"
            loading="lazy"
            decoding="async"
            className="size-full object-cover"
          />
        ) : (
          <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
            <Disc3 size={36} />
          </div>
        )}

        {isCurrent && (
          <PlayingIndicator
            playing={isPlaying}
            className="pointer-events-none absolute bottom-2.5 left-2.5 z-10 group-hover/card:invisible"
          />
        )}

        <div className="pointer-events-none absolute inset-0 z-10 rounded-[inherit] bg-[var(--lockupHoverBGColor)] opacity-0 transition-opacity duration-100 ease-in group-hover/card:opacity-100" />

        {isSong && (
          <>
            <button
              type="button"
              aria-label={`Play ${item.title}`}
              onClick={(e) => {
                e.stopPropagation();
                playTrackNow(catalogItemToTrack(item));
              }}
              className="absolute bottom-2.5 left-2.5 z-20 grid size-[30px] place-items-center rounded-full bg-black/65 text-white opacity-0 transition-[opacity,background-color] duration-100 ease-in group-hover/card:opacity-100 hover:bg-[var(--keyColorBG)]"
            >
              <PlayIcon size={16} />
            </button>

            <button
              type="button"
              aria-label={`${t('playerAddToQueue')} ${item.title}`}
              title={t('playerAddToQueue')}
              onClick={(e) => {
                e.stopPropagation();
                queueEnd(catalogItemToTrack(item));
              }}
              className="absolute top-2 right-2 z-20 grid size-7 place-items-center rounded-full bg-black/65 text-white opacity-0 transition-[opacity,background-color] duration-100 ease-in group-hover/card:opacity-100 hover:bg-[var(--keyColorBG)]"
            >
              <ListPlus size={14} />
            </button>
          </>
        )}
      </div>

      <div className="mt-2 flex min-w-0 flex-col gap-px">
        <div className="flex min-w-0 items-center type-callout">
          <span
            className={`truncate group-hover/card:underline ${
              isCurrent ? 'text-[var(--keyColor)]' : 'text-[var(--systemPrimary)]'
            }`}
          >
            {item.title}
          </span>
          {item.isExplicit && <ExplicitBadge />}
        </div>
        <div className="truncate type-callout text-[var(--systemSecondary)]">
          {item.kind === 'song' && item.artists.some((a) => a.browseId) ? (
            <ClickableArtists artists={item.artists} fallback={item.subtitle} />
          ) : (
            item.subtitle || item.artists.map((a) => a.name).join(', ')
          )}
        </div>
      </div>
    </div>
  );
}

/** Widescreen 16:9 Music Video Lockup Card (plays audio-only with automatic ATV resolution). */
export function VideoCatalogCard({
  item,
  onPlay,
}: {
  item: CatalogItem;
  onPlay?: () => void;
}) {
  const { t } = useI18n();
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const isPlaying = usePlayerStore(
    (s) => s.playback.status === 'playing' || s.playback.status === 'buffering',
  );

  const isCurrent = currentVideoId === item.id;
  const triggerPlay = () => {
    if (onPlay) {
      onPlay();
    } else {
      playTrackNow(catalogItemToTrack(item));
    }
  };

  return (
    <div
      className="group/card flex min-w-0 cursor-pointer flex-col [contain:layout_style]"
      onClick={triggerPlay}
    >
      <div className="artwork-stroke relative aspect-video w-full overflow-hidden rounded-[var(--radius-artwork,var(--radius-artwork-medium))] bg-[var(--genericJoeColor)]">
        {item.thumbnailUrl ? (
          <img
            src={item.thumbnailUrl}
            alt={item.title}
            referrerPolicy="no-referrer"
            loading="lazy"
            decoding="async"
            className="size-full object-cover"
          />
        ) : (
          <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
            <Disc3 size={36} />
          </div>
        )}

        {isCurrent && (
          <PlayingIndicator
            playing={isPlaying}
            className="pointer-events-none absolute bottom-2.5 left-2.5 z-10 group-hover/card:invisible"
          />
        )}

        <div className="pointer-events-none absolute inset-0 z-10 rounded-[inherit] bg-[var(--lockupHoverBGColor)] opacity-0 transition-opacity duration-100 ease-in group-hover/card:opacity-100" />

        <button
          type="button"
          aria-label={`Play ${item.title}`}
          onClick={(e) => {
            e.stopPropagation();
            triggerPlay();
          }}
          className="absolute bottom-2.5 left-2.5 z-20 grid size-[30px] place-items-center rounded-full bg-black/65 text-white opacity-0 transition-[opacity,background-color] duration-100 ease-in group-hover/card:opacity-100 hover:bg-[var(--keyColorBG)]"
        >
          <PlayIcon size={16} />
        </button>

        <button
          type="button"
          aria-label={`${t('playerAddToQueue')} ${item.title}`}
          title={t('playerAddToQueue')}
          onClick={(e) => {
            e.stopPropagation();
            queueEnd(catalogItemToTrack(item));
          }}
          className="absolute top-2 right-2 z-20 grid size-7 place-items-center rounded-full bg-black/65 text-white opacity-0 transition-[opacity,background-color] duration-100 ease-in group-hover/card:opacity-100 hover:bg-[var(--keyColorBG)]"
        >
          <ListPlus size={14} />
        </button>
      </div>

      <div className="mt-2 flex min-w-0 flex-col gap-px">
        <div className="flex min-w-0 items-center type-callout">
          <span
            className={`truncate group-hover/card:underline ${
              isCurrent ? 'text-[var(--keyColor)]' : 'text-[var(--systemPrimary)]'
            }`}
          >
            {item.title}
          </span>
          {item.isExplicit && <ExplicitBadge />}
        </div>
        <div className="truncate type-callout text-[var(--systemSecondary)]">
          {item.artists.some((a) => a.browseId) ? (
            <ClickableArtists artists={item.artists} fallback={item.subtitle} />
          ) : (
            item.subtitle || item.artists.map((a) => a.name).join(', ')
          )}
        </div>
      </div>
    </div>
  );
}

/** Circular Artist Lockup Card matching upstream CircleLockup */
export function CircleArtistCard({ item }: { item: CatalogItem }) {
  const openArtist = usePlayerStore((s) => s.openArtist);

  return (
    <button
      type="button"
      onClick={() => openArtist(item.id, { name: item.title, thumbnailUrl: item.thumbnailUrl })}
      className="group/circle flex min-w-0 cursor-pointer flex-col items-center gap-2.5 text-center [contain:layout_style]"
    >
      <div className="artwork-stroke relative aspect-square w-full overflow-hidden rounded-full bg-[var(--genericJoeColor)]">
        {item.thumbnailUrl ? (
          <img
            src={sizedArtwork(item.thumbnailUrl, 280) ?? item.thumbnailUrl}
            alt={item.title}
            referrerPolicy="no-referrer"
            loading="lazy"
            decoding="async"
            className="size-full object-cover"
          />
        ) : (
          <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
            <User size={32} />
          </div>
        )}
      </div>
      <span className="max-w-full truncate text-center type-body text-[var(--systemPrimary)] group-hover/circle:underline">
        {item.title}
      </span>
    </button>
  );
}

/** Compact 55px Track Lockup Row for 4-row horizontal shelves matching upstream TrackLockup */
export function TrackLockupRow({
  track,
  onPlay,
}: {
  track: Track;
  onPlay: () => void;
}) {
  const { t } = useI18n();
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const status = usePlayerStore((s) => s.playback.status);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openAlbum = usePlayerStore((s) => s.openAlbum);

  const isCurrent = currentVideoId === track.videoId;
  const isPlaying = isCurrent && (status === 'playing' || status === 'buffering');

  const handlePlay = () => {
    if (isCurrent) {
      togglePlayPause();
    } else {
      onPlay();
    }
  };

  return (
    <div
      onClick={handlePlay}
      className="group/track grid h-[55px] cursor-pointer grid-cols-[40px_minmax(0,1fr)_auto] items-center gap-x-3 rounded-[6px] py-[7.5px] pr-2 pl-0 [contain:layout_style] hover:bg-[var(--tracklistHoverColor)]"
    >
      <div className="artwork-stroke relative size-10 shrink-0 overflow-hidden rounded-[var(--radius-artwork-small)] bg-[var(--genericJoeColor)]">
        {track.thumbnailUrl ? (
          <img
            src={sizedArtwork(track.thumbnailUrl, 60) ?? track.thumbnailUrl}
            alt={track.title}
            referrerPolicy="no-referrer"
            loading="lazy"
            decoding="async"
            className="size-full object-cover"
          />
        ) : (
          <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
            <Disc3 size={16} />
          </div>
        )}
        {isCurrent && (
          <PlayingIndicator
            playing={isPlaying}
            className="pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 group-hover/track:invisible"
          />
        )}
        <span className="absolute inset-0 grid place-items-center rounded-[inherit] bg-[var(--lockupHoverBGColor)] text-white opacity-0 transition-opacity duration-100 ease-in group-hover/track:opacity-100">
          {isPlaying ? <PauseIcon size={16} /> : <PlayIcon size={16} />}
        </span>
      </div>

      <div className="flex min-w-0 flex-col gap-px px-0.5">
        <div className="flex min-w-0 items-center type-body">
          <span
            className={`truncate ${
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

      <div className="flex items-center gap-0.5 opacity-0 transition-opacity duration-100 group-hover/track:opacity-100">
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
    </div>
  );
}

/** Titled horizontal Apple Music shelf with exact upstream gutter & responsive column counts. */
export function CatalogShelfView({
  shelf,
  onTitleClick,
}: {
  shelf: CatalogShelf;
  onTitleClick?: () => void;
}) {
  const { ref, edges, measure, scrollPage } = useShelfScroll<HTMLUListElement>();
  const playContextNow = usePlayerStore((s) => s.playContextNow);

  if (shelf.items.length === 0) return null;

  const isCircle = shelf.layout === 'circle' || shelf.items.every((i) => i.kind === 'artist');
  const isTracks = shelf.layout === 'tracks' && shelf.items.every((i) => i.kind === 'song');
  const isVideo = shelf.layout === 'video';

  const layoutVars = isCircle
    ? '[--rows:1] [--row-gap:24px] [--xs-width:118px] [--cols-s:6] [--cols-m:8] [--cols-l:10] [--cols-xl:10]'
    : isTracks
      ? '[--rows:4] [--row-gap:0px] [--xs-width:270px] [--cols-s:2] [--cols-m:3] [--cols-l:4] [--cols-xl:4]'
      : isVideo
        ? '[--rows:1] [--row-gap:24px] [--xs-width:240px] [--cols-s:3] [--cols-m:3] [--cols-l:4] [--cols-xl:5]'
        : '[--rows:1] [--row-gap:24px] [--xs-width:144px] [--cols-s:4] [--cols-m:5] [--cols-l:6] [--cols-xl:6]';

  const shelfTracks = isTracks || isVideo ? shelf.items.map(catalogItemToTrack) : [];

  return (
    <section
      className="pt-9 [content-visibility:auto] [contain-intrinsic-size:auto_280px]"
      aria-label={shelf.title}
    >
      <div className="mx-[var(--body-gutter)] mb-3.5 flex min-h-[22px] items-center">
        <h2 className="type-title-2-emphasized text-[var(--systemPrimary)]">
          {onTitleClick ? (
            <button
              type="button"
              onClick={onTitleClick}
              className="group/title inline-flex items-center gap-0.5 hover:opacity-90"
            >
              <span>{shelf.title}</span>
              <ChevronRight
                size={18}
                strokeWidth={2.6}
                className="text-[var(--systemSecondary)] group-hover/title:text-[var(--systemPrimary)]"
              />
            </button>
          ) : (
            shelf.title
          )}
        </h2>
      </div>

      <div className="group/shelf relative">
        <ul
          ref={ref}
          onScroll={measure}
          className={`no-scrollbar -my-[15px] grid grid-flow-col grid-rows-[repeat(var(--rows),max-content)] auto-cols-[var(--xs-width)] gap-x-2.5 gap-y-[var(--row-gap)] overflow-x-auto overflow-y-hidden overscroll-x-none px-[var(--body-gutter)] py-[15px] scroll-px-[var(--body-gutter)] snap-x snap-mandatory scroll-smooth *:min-w-0 *:snap-start [--gap:20px] [--n:var(--cols-s)] min-[1260px]:[--n:var(--cols-m)] min-[1580px]:[--n:var(--cols-l)] min-[1940px]:[--n:var(--cols-xl)] lg:auto-cols-[calc((100%-(var(--n)-1)*var(--gap))/var(--n))] lg:gap-x-[var(--gap)] ${layoutVars}`}
        >
          {shelf.items.map((item, idx) => (
            <li key={`${item.kind}-${item.id}-${idx}`} className="min-w-0">
              {isCircle ? (
                <CircleArtistCard item={item} />
              ) : isTracks ? (
                <TrackLockupRow
                  track={shelfTracks[idx]!}
                  onPlay={() => playContextNow(shelfTracks, idx, { sourceTitle: shelf.title })}
                />
              ) : isVideo ? (
                <VideoCatalogCard
                  item={item}
                  onPlay={() => playContextNow(shelfTracks, idx, { sourceTitle: shelf.title })}
                />
              ) : (
                <SquareCatalogCard item={item} />
              )}
            </li>
          ))}
        </ul>

        <ShelfArrows edges={edges} onPage={scrollPage} label={shelf.title} />
      </div>
    </section>
  );
}
