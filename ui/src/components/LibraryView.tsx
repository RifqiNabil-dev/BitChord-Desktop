import { useEffect, useMemo, useState } from 'react';
import {
  Check,
  Disc3,
  Download,
  ExternalLink,
  FolderOpen,
  Globe,
  HardDrive,
  Heart,
  ListEnd,
  ListMusic,
  ListStart,
  Loader2,
  LogIn,
  RefreshCw,
  Server,
  Settings,
  Shuffle,
} from 'lucide-react';
import {
  CatalogShelfView,
  CircleArtistCard,
  ClickableArtists,
  SquareCatalogCard,
} from '@/components/CatalogShelfView';
import { SpotifyIcon } from '@/components/icons/NavIcons';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import {
  useHomeFeedQuery,
  useLibraryAlbumsQuery,
  useLibraryArtistsQuery,
  useLikedSongsQuery,
  useLocalFoldersQuery,
  useLocalLibraryMutations,
  useLocalPlaylistsQuery,
  useLocalTracksQuery,
  useSpotifyAuthMutations,
  useSpotifyAuthQuery,
  useSpotifyPlaylistsQuery,
  useSyncSpotifyPlaylistMutation,
  useUserPlaylistsQuery,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n, type I18nKey } from '@/lib/i18n';
import {
  extractErrorMessage,
  formatTimeMs,
  listenSpotifySyncProgress,
  localTrackToTrack,
  type CatalogItem,
  type CatalogShelf,
  type HomeShelf,
  type LocalSourceKind,
  type SpotifyPlaylist,
  type SpotifySyncProgress,
  type SpotifySyncSummary,
  type Track,
} from '@/lib/tauri';
import { usePlayerStore, type NavSection } from '@/stores/usePlayerStore';

const TITLE_KEYS: Record<string, I18nKey> = {
  'library-recent': 'navRecentlyPlayed',
  'library-artists': 'navArtists',
  'library-albums': 'navAlbums',
  'library-songs': 'navSongs',
  'library-local': 'navLocalMusic',
  'library-made-for-you': 'navMadeForYou',
  'library-playlists': 'navAllPlaylists',
  'library-spotify': 'navSpotifyPlaylists',
  'playlist-favorites': 'navFavoriteSongs',
};

function homeShelfToCatalog(shelf: HomeShelf): CatalogShelf {
  if (shelf.items && shelf.items.length > 0) {
    return { title: shelf.title, layout: shelf.layout || 'square', items: shelf.items };
  }
  return {
    title: shelf.title,
    layout: shelf.layout || 'square',
    items: shelf.tracks.map((t) => ({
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

export function PlaylistTrackRows({
  tracks,
  sourceTitle,
}: {
  tracks: Track[];
  sourceTitle: string;
}) {
  const { t } = useI18n();
  const playContextNow = usePlayerStore((s) => s.playContextNow);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const status = usePlayerStore((s) => s.playback.status);
  const isPlaying = status === 'playing' || status === 'buffering';

  return (
    <div className="mx-[var(--body-gutter)] mt-6">
      <div className="mb-5 flex items-center gap-3">
        <button
          type="button"
          onClick={() => playContextNow(tracks, 0, { shuffle: true, sourceTitle })}
          aria-label={`Shuffle ${sourceTitle}`}
          className="grid size-9 place-items-center rounded-full border-[0.75px] border-[var(--systemQuaternary)] bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
        >
          <Shuffle size={17} strokeWidth={2.2} />
        </button>
        <button
          type="button"
          onClick={() => playContextNow(tracks, 0, { shuffle: false, sourceTitle })}
          className="inline-flex h-9 min-w-[140px] items-center justify-center gap-1.5 rounded-full bg-[var(--button-pill-background-color)] px-4 type-title-3-emphasized text-[var(--button-pill-color)] transition-opacity hover:opacity-90"
        >
          <PlayIcon size={17} />
          <span>{t('commonPlay')}</span>
        </button>
      </div>

      {/* Column Header matching upstream TrackList.tsx playlist variant */}
      <div className="grid h-8 grid-cols-[minmax(0,36.5fr)_minmax(0,25.25fr)_minmax(0,25.25fr)_minmax(0,13fr)] items-center type-callout-emphasized text-[var(--systemSecondary)] max-md:hidden">
        <div className="ps-2">{t('commonSong')}</div>
        <div className="pe-2.5">{t('commonArtist')}</div>
        <div className="pe-4">{t('commonAlbum')}</div>
        <div className="pe-4 text-right">{t('commonTime')}</div>
      </div>

      <div className="divide-y divide-[var(--labelDivider)]/60 border-t border-b border-[var(--labelDivider)]/60">
        {tracks.map((track, idx) => {
          const isCurrent = currentVideoId === track.videoId;
          const rowPlaying = isCurrent && isPlaying;
          return (
            <div
              key={`${track.videoId}-${idx}`}
              onClick={() =>
                isCurrent
                  ? togglePlayPause()
                  : playContextNow(tracks, idx, { shuffle: false, sourceTitle })
              }
              className={`group/row grid h-[54px] cursor-pointer grid-cols-[minmax(0,36.5fr)_minmax(0,25.25fr)_minmax(0,25.25fr)_minmax(0,13fr)] items-center rounded-[10px] transition-colors max-md:grid-cols-[minmax(0,1fr)_auto] ${
                isCurrent
                  ? 'bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)]'
                  : 'hover:bg-[var(--tracklistHoverColor)]'
              }`}
            >
              <div className="flex min-w-0 items-center gap-3 ps-2 pe-2">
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
              </div>

              <div className="truncate pe-2.5 type-body text-[var(--systemSecondary)] max-md:hidden">
                <ClickableArtists artists={track.artists} fallback={track.artist} />
              </div>

              <div className="truncate pe-4 type-body text-[var(--systemSecondary)] max-md:hidden">
                {track.albumName ? (
                  track.albumId ? (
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
                    track.albumName
                  )
                ) : (
                  '—'
                )}
              </div>

              <div className="flex items-center justify-end gap-1 pe-3">
                <div className="hidden items-center gap-0.5 group-hover/row:flex">
                  <button
                    type="button"
                    title={t('playerPlayNext')}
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
                    onClick={(e) => {
                      e.stopPropagation();
                      queueEnd(track);
                    }}
                    className="grid size-7 place-items-center rounded-full text-[var(--keyColor)] hover:bg-[var(--systemQuinary)]"
                  >
                    <ListEnd size={14} />
                  </button>
                </div>
                <span className="type-body tabular-nums text-[var(--systemSecondary)] group-hover/row:hidden">
                  {track.durationMs ? formatTimeMs(track.durationMs) : '—'}
                </span>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function SpotifyPlaylistsPanel({ embedded = false }: { embedded?: boolean }) {
  const { t } = useI18n();
  const openPlaylist = usePlayerStore((s) => s.openPlaylist);
  const { data: spotifyAuth } = useSpotifyAuthQuery();
  const { signIn: spotifySignIn } = useSpotifyAuthMutations();
  const spotifySignedIn = Boolean(spotifyAuth?.signedIn);
  const {
    data: spotifyPlaylists = [],
    isLoading,
    isFetching,
    isError,
    error,
    refetch,
  } = useSpotifyPlaylistsQuery(spotifySignedIn);
  const syncMutation = useSyncSpotifyPlaylistMutation();
  const [syncingId, setSyncingId] = useState<string | null>(null);
  const [liveProgress, setLiveProgress] = useState<SpotifySyncProgress | null>(null);
  const [notice, setNotice] = useState<{ kind: 'success' | 'error'; text: string; playlistId?: string; title?: string; thumbnailUrl?: string | null } | null>(null);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    listenSpotifySyncProgress((progress) => {
      if (active) {
        setLiveProgress(progress);
      }
    }).then((fn) => {
      if (active) {
        unlisten = fn;
      } else {
        fn();
      }
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const handleSync = async (pl: SpotifyPlaylist) => {
    setNotice(null);
    setSyncingId(pl.id);
    setLiveProgress({
      spotifyPlaylistId: pl.id,
      title: pl.name,
      completed: 0,
      total: pl.trackCount ?? 0,
      matched: 0,
    });
    try {
      const summary: SpotifySyncSummary = await syncMutation.mutateAsync({
        spotifyPlaylistId: pl.id,
        title: pl.name,
        description: pl.description,
        thumbnailUrl: pl.imageUrl,
      });
      setNotice({
        kind: 'success',
        text: t('spotifySyncComplete', {
          title: summary.title,
          matched: summary.matchedTracks,
          total: summary.totalTracks,
        }),
        playlistId: summary.playlistId,
        title: summary.title,
        thumbnailUrl: summary.thumbnailUrl,
      });
    } catch (err) {
      setNotice({
        kind: 'error',
        text: extractErrorMessage(err),
      });
    } finally {
      setSyncingId(null);
      setLiveProgress(null);
    }
  };

  if (!spotifySignedIn) {
    if (embedded) return null;
    return (
      <div className="mx-[var(--body-gutter)] mt-8 flex flex-col items-center justify-center rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-6 py-16 text-center">
        <div className="mb-3 grid size-12 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
          <SpotifyIcon size={26} />
        </div>
        <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
          {t('spotifySignInPromptTitle')}
        </div>
        <p className="mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
          {t('spotifySignInPromptDesc')}
        </p>
        <button
          type="button"
          onClick={() => spotifySignIn.mutate()}
          disabled={spotifySignIn.isPending}
          className="mt-5 inline-flex items-center gap-1.5 rounded-full bg-[#1db954] px-5 py-2 type-body-emphasized text-black transition-opacity hover:opacity-90 disabled:opacity-50"
        >
          <LogIn size={15} />
          <span>{t('accountSpotifySignIn')}</span>
        </button>
      </div>
    );
  }

  return (
    <section className={embedded ? 'mx-[var(--body-gutter)] mt-10' : 'mx-[var(--body-gutter)] mt-4'}>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <span className="grid size-7 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
            <SpotifyIcon size={16} />
          </span>
          <div>
            {embedded && (
              <h2 className="type-title-2-emphasized text-[var(--systemPrimary)]">
                {t('spotifyPlaylistsTitle')}
              </h2>
            )}
            <p className="text-[12.5px] text-[var(--systemSecondary)]">
              {t('spotifyPlaylistsSubtitle')}
            </p>
          </div>
        </div>

        <button
          type="button"
          onClick={() => refetch()}
          disabled={isFetching}
          className="inline-flex items-center gap-1.5 rounded-full border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3 py-1.5 text-[12px] font-semibold text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)] disabled:opacity-50"
        >
          <RefreshCw size={13} className={isFetching ? 'animate-spin' : ''} />
          <span>{t('commonRefresh')}</span>
        </button>
      </div>

      {syncingId && liveProgress && (
        <div className="mt-4 rounded-[12px] border border-[#1db954]/30 bg-[#1db954]/10 px-4 py-3">
          <div className="flex items-center justify-between gap-3 text-[12.5px] font-medium text-[var(--systemPrimary)]">
            <span className="flex min-w-0 items-center gap-2 truncate">
              <Loader2 size={14} className="shrink-0 animate-spin text-[#1db954]" />
              <span className="truncate">
                {liveProgress.total > 0
                  ? t('spotifySyncProgress', {
                      completed: liveProgress.completed,
                      total: liveProgress.total,
                      matched: liveProgress.matched,
                    })
                  : `${t('spotifySyncing')} ${liveProgress.title}`}
              </span>
            </span>
            {liveProgress.total > 0 && (
              <span className="shrink-0 tabular-nums text-[11.5px] text-[var(--systemSecondary)]">
                {Math.min(100, Math.round((liveProgress.completed / liveProgress.total) * 100))}%
              </span>
            )}
          </div>
          <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
            <div
              className="h-full rounded-full bg-[#1db954] transition-[width] duration-200"
              style={{
                width:
                  liveProgress.total > 0
                    ? `${Math.min(100, Math.round((liveProgress.completed / liveProgress.total) * 100))}%`
                    : '18%',
              }}
            />
          </div>
        </div>
      )}

      {notice && (
        <div
          className={`mt-4 flex flex-wrap items-center justify-between gap-3 rounded-[12px] border px-4 py-2.5 text-[12.5px] ${
            notice.kind === 'success'
              ? 'border-[#1db954]/35 bg-[#1db954]/10 text-[var(--systemPrimary)]'
              : 'border-[#ff6961]/35 bg-[#ff6961]/10 text-[#ff6961]'
          }`}
        >
          <span>{notice.text}</span>
          {notice.kind === 'success' && notice.playlistId && (
            <button
              type="button"
              onClick={() =>
                openPlaylist(notice.playlistId!, {
                  title: notice.title,
                  thumbnailUrl: notice.thumbnailUrl,
                })
              }
              className="inline-flex shrink-0 items-center gap-1 rounded-full bg-[#1db954] px-3 py-1 text-[11.5px] font-semibold text-black transition-opacity hover:opacity-90"
            >
              <ExternalLink size={12} />
              <span>{t('spotifyOpenSynced')}</span>
            </button>
          )}
        </div>
      )}

      {isLoading && spotifyPlaylists.length === 0 ? (
        <div className="mt-5 grid grid-cols-1 gap-3 md:grid-cols-2">
          {Array.from({ length: 6 }).map((_, idx) => (
            <div
              key={idx}
              className="h-[74px] w-full animate-pulse rounded-[12px] bg-[var(--skeleton-fill)]"
            />
          ))}
        </div>
      ) : isError ? (
        <div className="mt-5 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('spotifyUnableToLoad')}
          </div>
          <p className="mt-1 text-[12.5px] text-[var(--systemSecondary)]">
            {extractErrorMessage(error)}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-3 inline-flex items-center gap-1.5 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 text-[12px] font-semibold text-[var(--button-pill-color)]"
          >
            <RefreshCw size={13} />
            <span>{t('commonRetry')}</span>
          </button>
        </div>
      ) : spotifyPlaylists.length === 0 ? (
        <div className="mt-5 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-6 py-12 text-center">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('spotifyEmptyTitle')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">{t('spotifyEmptyDesc')}</p>
        </div>
      ) : (
        <ul className="mt-5 grid grid-cols-1 gap-3 md:grid-cols-2">
          {spotifyPlaylists.map((pl) => {
            const isSyncingThis = syncingId === pl.id;
            const isSynced = Boolean(pl.syncedLocalPlaylistId);
            return (
              <li
                key={pl.id}
                className="flex items-center gap-3.5 rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-3 transition-colors hover:bg-[var(--systemQuaternary)]/50"
              >
                <div className="artwork-stroke relative size-14 shrink-0 overflow-hidden rounded-[8px] bg-[var(--genericJoeColor)]">
                  {pl.imageUrl ? (
                    <img
                      src={pl.imageUrl}
                      alt={pl.name}
                      referrerPolicy="no-referrer"
                      loading="lazy"
                      className="size-full object-cover"
                    />
                  ) : pl.isLikedSongs ? (
                    <div className="grid size-full place-items-center bg-[linear-gradient(145deg,#4f46e5,#1db954)] text-white">
                      <Heart size={22} className="fill-white" />
                    </div>
                  ) : (
                    <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                      <ListMusic size={22} />
                    </div>
                  )}
                </div>

                <div className="min-w-0 flex-1">
                  <div className="truncate text-[14px] font-semibold text-[var(--systemPrimary)]">
                    {pl.name}
                  </div>
                  <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                    {pl.owner && <span className="truncate">{pl.owner}</span>}
                    {pl.trackCount != null && (
                      <span className="tabular-nums">
                        {t('librarySongCount', { count: pl.trackCount })}
                      </span>
                    )}
                    {isSynced && (
                      <span className="inline-flex items-center gap-1 rounded-full bg-[#1db954]/15 px-2 py-0.5 text-[10.5px] font-semibold text-[#1db954]">
                        <Check size={10} strokeWidth={2.5} />
                        <span>
                          {t('spotifySyncedBadge', { count: pl.syncedTrackCount ?? 0 })}
                        </span>
                      </span>
                    )}
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  {isSynced && pl.syncedLocalPlaylistId && (
                    <button
                      type="button"
                      onClick={() =>
                        openPlaylist(pl.syncedLocalPlaylistId!, {
                          title: pl.name,
                          thumbnailUrl: pl.imageUrl,
                        })
                      }
                      className="inline-flex items-center gap-1 rounded-full border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
                    >
                      <ExternalLink size={12} />
                      <span>{t('spotifyOpenSynced')}</span>
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={Boolean(syncingId)}
                    onClick={() => handleSync(pl)}
                    className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[11.5px] font-semibold transition-all disabled:opacity-50 ${
                      isSynced
                        ? 'border border-[#1db954]/40 bg-[#1db954]/15 text-[#1db954] hover:bg-[#1db954]/25'
                        : 'bg-[#1db954] text-black hover:opacity-90'
                    }`}
                  >
                    {isSyncingThis ? (
                      <Loader2 size={12} className="animate-spin" />
                    ) : isSynced ? (
                      <RefreshCw size={12} />
                    ) : (
                      <Download size={12} />
                    )}
                    <span>
                      {isSyncingThis
                        ? t('spotifySyncing')
                        : isSynced
                          ? t('spotifyResyncBtn')
                          : t('spotifySyncBtn')}
                    </span>
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

export function LibraryView({ section }: { section: NavSection }) {
  const { t } = useI18n();
  const recentTracks = usePlayerStore((s) => s.recentTracks);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const openPlaylist = usePlayerStore((s) => s.openPlaylist);
  const { data: homeFeed } = useHomeFeedQuery();
  const homeShelves = useMemo(
    () => homeFeed?.pages.flatMap((page) => page.shelves) ?? [],
    [homeFeed],
  );
  const { data: authStatus } = useYouTubeAuthQuery();
  const { signIn } = useYouTubeAuthMutations();
  const signedIn = Boolean(authStatus?.signedIn);

  const { data: remoteLikedSongs = [], isLoading: loadingLiked } = useLikedSongsQuery(signedIn);
  const { data: remotePlaylists = [], isLoading: loadingPlaylists } = useUserPlaylistsQuery(signedIn);
  const { data: remoteAlbums = [], isLoading: loadingAlbums } = useLibraryAlbumsQuery(signedIn);
  const { data: remoteArtists = [], isLoading: loadingArtists } = useLibraryArtistsQuery(signedIn);
  const { data: localTracksRaw = [], isLoading: loadingLocal } = useLocalTracksQuery();
  const { data: localFolders = [] } = useLocalFoldersQuery();
  const { data: localPlaylists = [] } = useLocalPlaylistsQuery();
  const localMutations = useLocalLibraryMutations();
  const [localSourceFilter, setLocalSourceFilter] = useState<'all' | LocalSourceKind>('all');

  const filteredLocalTracks = useMemo<Track[]>(() => {
    const matching =
      localSourceFilter === 'all'
        ? localTracksRaw
        : localTracksRaw.filter((t) => t.sourceKind === localSourceFilter);
    return matching.map(localTrackToTrack);
  }, [localTracksRaw, localSourceFilter]);

  const title =
    section === 'playlist-favorites' && signedIn
      ? t('navLikedMusic')
      : TITLE_KEYS[section]
        ? t(TITLE_KEYS[section])
        : t('navLibrary');

  const effectiveSongs = useMemo<Track[]>(() => {
    if (!signedIn) return favoriteTracks;
    if (remoteLikedSongs.length > 0) return remoteLikedSongs;
    return favoriteTracks;
  }, [signedIn, remoteLikedSongs, favoriteTracks]);

  const derivedArtists = useMemo<CatalogItem[]>(() => {
    const map = new Map<string, CatalogItem>();
    for (const track of [...favoriteTracks, ...recentTracks]) {
      for (const a of track.artists) {
        if (!a.browseId || map.has(a.browseId)) continue;
        map.set(a.browseId, {
          kind: 'artist',
          id: a.browseId,
          title: a.name,
          subtitle: 'Artist',
          artists: [],
          albumId: null,
          albumName: null,
          thumbnailUrl: track.thumbnailUrl,
          durationMs: null,
          isExplicit: false,
        });
      }
    }
    return [...map.values()];
  }, [favoriteTracks, recentTracks]);

  const derivedAlbums = useMemo<CatalogItem[]>(() => {
    const map = new Map<string, CatalogItem>();
    for (const track of [...favoriteTracks, ...recentTracks]) {
      if (!track.albumId || !track.albumName || map.has(track.albumId)) continue;
      map.set(track.albumId, {
        kind: 'album',
        id: track.albumId,
        title: track.albumName,
        subtitle: track.artist,
        artists: track.artists,
        albumId: track.albumId,
        albumName: track.albumName,
        thumbnailUrl: track.thumbnailUrl,
        durationMs: null,
        isExplicit: Boolean(track.isExplicit),
      });
    }
    return [...map.values()];
  }, [favoriteTracks, recentTracks]);

  const effectiveArtists = signedIn && remoteArtists.length > 0 ? remoteArtists : derivedArtists;
  const effectiveAlbums = signedIn && remoteAlbums.length > 0 ? remoteAlbums : derivedAlbums;
  const userPlaylists = useMemo(
    () => remotePlaylists.filter((pl) => pl.id !== 'VLLM'),
    [remotePlaylists],
  );

  const trackListSkeleton = (
    <div className="mx-[var(--body-gutter)] mt-6 space-y-2.5">
      {Array.from({ length: 8 }).map((_, idx) => (
        <div
          key={idx}
          className="h-[54px] w-full animate-pulse rounded-[10px] bg-[var(--skeleton-fill)]"
        />
      ))}
    </div>
  );

  const cardGridSkeleton = (circle = false) => (
    <ul className="mx-[var(--body-gutter)] mt-6 grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-5">
      {Array.from({ length: 10 }).map((_, idx) => (
        <li key={idx} className="space-y-2">
          <div
            className={`aspect-square w-full animate-pulse bg-[var(--skeleton-fill)] ${
              circle ? 'rounded-full' : 'rounded-[var(--radius-artwork-medium)]'
            }`}
          />
          <div className="h-3.5 w-3/4 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
        </li>
      ))}
    </ul>
  );

  const emptyBlock = (heading: string, detail: string) => (
    <div className="mx-[var(--body-gutter)] mt-8 flex flex-col items-center justify-center rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-6 py-16 text-center">
      <div className="type-title-2-emphasized text-[var(--systemPrimary)]">{heading}</div>
      <p className="mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">{detail}</p>
      <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
        {!signedIn && (
          <button
            type="button"
            onClick={() => signIn.mutate()}
            disabled={signIn.isPending}
            className="inline-flex items-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-5 py-2 type-body-emphasized text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25"
          >
            <LogIn size={15} />
            <span>{t('navSignInYtm')}</span>
          </button>
        )}
        <button
          type="button"
          onClick={() => setActiveSection('search')}
          className="rounded-full bg-[var(--button-pill-background-color)] px-5 py-2 type-body-emphasized text-[var(--button-pill-color)] transition-opacity hover:opacity-90"
        >
          {t('libraryDiscoverMusic')}
        </button>
      </div>
    </div>
  );

  return (
    <div>
      <div className="mx-[var(--body-gutter)] pt-4">
        <h1 className="type-header-emphasized text-[var(--systemPrimary)]">{title}</h1>
      </div>

      {section === 'library-recent' &&
        (recentTracks.length > 0 ? (
          <PlaylistTrackRows tracks={recentTracks} sourceTitle={t('navRecentlyPlayed')} />
        ) : (
          emptyBlock(t('libraryNoHistoryTitle'), t('libraryNoHistoryDesc'))
        ))}

      {(section === 'library-songs' || section === 'playlist-favorites') &&
        (signedIn && loadingLiked && effectiveSongs.length === 0 ? (
          trackListSkeleton
        ) : effectiveSongs.length > 0 ? (
          <PlaylistTrackRows
            tracks={effectiveSongs}
            sourceTitle={signedIn ? t('navLikedMusic') : t('navFavoriteSongs')}
          />
        ) : (
          emptyBlock(
            signedIn ? t('libraryNoLikedTitle') : t('libraryNoFavoritesTitle'),
            signedIn ? t('libraryNoLikedDesc') : t('libraryNoFavoritesDesc'),
          )
        ))}

      {section === 'library-local' && (
        <div>
          <div className="mx-[var(--body-gutter)] mt-3 flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-1.5">
              {(
                [
                  { id: 'all', label: `${t('commonAll')} (${localTracksRaw.length})`, Icon: HardDrive },
                  {
                    id: 'local',
                    label: `${t('commonLocal')} (${localTracksRaw.filter((t) => t.sourceKind === 'local').length})`,
                    Icon: FolderOpen,
                  },
                  {
                    id: 'smb',
                    label: `SMB (${localTracksRaw.filter((t) => t.sourceKind === 'smb').length})`,
                    Icon: Server,
                  },
                  {
                    id: 'webDav',
                    label: `WebDAV (${localTracksRaw.filter((t) => t.sourceKind === 'webDav').length})`,
                    Icon: Globe,
                  },
                ] as const
              ).map(({ id, label, Icon }) => {
                const active = localSourceFilter === id;
                return (
                  <button
                    key={id}
                    type="button"
                    onClick={() => setLocalSourceFilter(id)}
                    className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-[12px] font-semibold transition-colors ${
                      active
                        ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/15 text-[var(--systemPrimary)]'
                        : 'border-[var(--labelDivider)] bg-[var(--systemQuinary)] text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    <Icon size={13} />
                    <span className="tabular-nums">{label}</span>
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={localMutations.scan.isPending || localFolders.length === 0}
                onClick={() => localMutations.scan.mutate(null)}
                className="inline-flex items-center gap-1.5 rounded-full border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3 py-1.5 text-[12px] font-semibold text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)] disabled:opacity-45"
              >
                <RefreshCw
                  size={13}
                  className={localMutations.scan.isPending ? 'animate-spin' : ''}
                />
                <span>
                  {localMutations.scan.isPending ? t('libraryScanning') : t('libraryRescan')}
                </span>
              </button>
              <button
                type="button"
                onClick={() => setActiveSection('settings')}
                className="inline-flex items-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-3 py-1.5 text-[12px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25"
              >
                <Settings size={13} />
                <span>{t('libraryManageSources')}</span>
              </button>
            </div>
          </div>

          {loadingLocal && filteredLocalTracks.length === 0 ? (
            trackListSkeleton
          ) : filteredLocalTracks.length > 0 ? (
            <PlaylistTrackRows tracks={filteredLocalTracks} sourceTitle={t('navLocalMusic')} />
          ) : (
            <div className="mx-[var(--body-gutter)] mt-8 flex flex-col items-center justify-center rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-6 py-16 text-center">
              <HardDrive size={36} className="mb-3 text-[var(--systemTertiary)]" />
              <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
                {localFolders.length === 0
                  ? t('libraryNoLocalSourcesTitle')
                  : t('libraryNoLocalMatchesTitle')}
              </div>
              <p className="mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
                {localFolders.length === 0
                  ? t('libraryNoLocalSourcesDesc')
                  : t('libraryNoLocalMatchesDesc')}
              </p>
              <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
                {localFolders.length > 0 && (
                  <button
                    type="button"
                    disabled={localMutations.scan.isPending}
                    onClick={() => localMutations.scan.mutate(null)}
                    className="inline-flex items-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-5 py-2 type-body-emphasized text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25 disabled:opacity-50"
                  >
                    <RefreshCw
                      size={15}
                      className={localMutations.scan.isPending ? 'animate-spin' : ''}
                    />
                    <span>{t('libraryScanLibrary')}</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setActiveSection('settings')}
                  className="rounded-full bg-[var(--button-pill-background-color)] px-5 py-2 type-body-emphasized text-[var(--button-pill-color)] transition-opacity hover:opacity-90"
                >
                  {t('libraryOpenSettings')}
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {section === 'library-artists' &&
        (signedIn && loadingArtists && effectiveArtists.length === 0 ? (
          cardGridSkeleton(true)
        ) : effectiveArtists.length > 0 ? (
          <ul className="mx-[var(--body-gutter)] mt-6 grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-5 gap-y-6">
            {effectiveArtists.map((artist) => (
              <li key={artist.id}>
                <CircleArtistCard item={artist} />
              </li>
            ))}
          </ul>
        ) : (
          emptyBlock(t('libraryNoArtistsTitle'), t('libraryNoArtistsDesc'))
        ))}

      {section === 'library-albums' &&
        (signedIn && loadingAlbums && effectiveAlbums.length === 0 ? (
          cardGridSkeleton(false)
        ) : effectiveAlbums.length > 0 ? (
          <ul className="mx-[var(--body-gutter)] mt-6 grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-5 min-[1580px]:grid-cols-6">
            {effectiveAlbums.map((album) => (
              <li key={album.id}>
                <SquareCatalogCard item={album} />
              </li>
            ))}
          </ul>
        ) : (
          emptyBlock(t('libraryNoAlbumsTitle'), t('libraryNoAlbumsDesc'))
        ))}

      {section === 'library-made-for-you' &&
        (homeShelves.length > 0 ? (
          <div>
            {homeShelves.slice(0, 4).map((shelf, idx) => (
              <CatalogShelfView
                key={`mfy-${shelf.title}-${idx}`}
                shelf={homeShelfToCatalog(shelf)}
              />
            ))}
          </div>
        ) : (
          emptyBlock(t('libraryPersonalizedMixesTitle'), t('libraryPersonalizedMixesDesc'))
        ))}

      {section === 'library-spotify' && <SpotifyPlaylistsPanel embedded={false} />}

      {section === 'library-playlists' && (
        <>
          <ul className="mx-[var(--body-gutter)] mt-6 grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-5">
            <li>
              <button
                type="button"
                onClick={() => setActiveSection('playlist-favorites')}
                className="group flex w-full flex-col text-left"
              >
                <div className="artwork-stroke relative grid aspect-square w-full place-items-center overflow-hidden rounded-[var(--radius-artwork-medium)] bg-[linear-gradient(145deg,#fa233b,#8b1130)] text-white shadow-[0_8px_24px_rgba(0,0,0,0.28)]">
                  <Heart size={46} className="fill-white/90 text-white" />
                </div>
                <span className="mt-2 truncate type-callout-emphasized text-[var(--systemPrimary)] group-hover:underline">
                  {signedIn ? t('navLikedMusic') : t('navFavoriteSongs')}
                </span>
                <span className="truncate type-callout text-[var(--systemSecondary)]">
                  {t('librarySongCount', { count: effectiveSongs.length })}
                </span>
              </button>
            </li>

            <li>
              <button
                type="button"
                onClick={() => setActiveSection('library-recent')}
                className="group flex w-full flex-col text-left"
              >
                <div className="artwork-stroke relative grid aspect-square w-full place-items-center overflow-hidden rounded-[var(--radius-artwork-medium)] bg-[linear-gradient(145deg,#3b82f6,#1e293b)] text-white shadow-[0_8px_24px_rgba(0,0,0,0.28)]">
                  <ListMusic size={46} />
                </div>
                <span className="mt-2 truncate type-callout-emphasized text-[var(--systemPrimary)] group-hover:underline">
                  {t('navRecentlyPlayed')}
                </span>
                <span className="truncate type-callout text-[var(--systemSecondary)]">
                  {t('librarySongCount', { count: recentTracks.length })}
                </span>
              </button>
            </li>

            <li>
              <button
                type="button"
                onClick={() => setActiveSection('library-local')}
                className="group flex w-full flex-col text-left"
              >
                <div className="artwork-stroke relative grid aspect-square w-full place-items-center overflow-hidden rounded-[var(--radius-artwork-medium)] bg-[linear-gradient(145deg,#10b981,#064e3b)] text-white shadow-[0_8px_24px_rgba(0,0,0,0.28)]">
                  <HardDrive size={46} />
                </div>
                <span className="mt-2 truncate type-callout-emphasized text-[var(--systemPrimary)] group-hover:underline">
                  {t('navLocalMusic')}
                </span>
                <span className="truncate type-callout text-[var(--systemSecondary)]">
                  {t('librarySongCount', { count: localTracksRaw.length })}
                </span>
              </button>
            </li>

            {localPlaylists.map((playlist) => {
              const isSpotifySynced = Boolean(playlist.remoteBrowseId?.startsWith('spotify:'));
              return (
                <li key={playlist.id}>
                  <button
                    type="button"
                    onClick={() =>
                      openPlaylist(playlist.id, {
                        title: playlist.title,
                        thumbnailUrl: playlist.thumbnailUrl,
                      })
                    }
                    className="group flex w-full flex-col text-left"
                  >
                    <div className="artwork-stroke relative aspect-square w-full overflow-hidden rounded-[var(--radius-artwork-medium)] bg-[var(--genericJoeColor)] shadow-[0_8px_24px_rgba(0,0,0,0.22)]">
                      {playlist.thumbnailUrl ? (
                        <img
                          src={sizedArtwork(playlist.thumbnailUrl, 360) ?? playlist.thumbnailUrl}
                          alt={playlist.title}
                          referrerPolicy="no-referrer"
                          loading="lazy"
                          className="size-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
                        />
                      ) : (
                        <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                          <ListMusic size={42} />
                        </div>
                      )}
                      {isSpotifySynced && (
                        <span className="absolute top-2 right-2 inline-flex items-center gap-1 rounded-full bg-black/65 px-2 py-0.5 text-[10px] font-semibold text-[#1db954] backdrop-blur-md">
                          <SpotifyIcon size={11} />
                          <span>{t('localPlaylistSourceSpotify')}</span>
                        </span>
                      )}
                    </div>
                    <span className="mt-2 truncate type-callout-emphasized text-[var(--systemPrimary)] group-hover:underline">
                      {playlist.title}
                    </span>
                    <span className="truncate type-callout text-[var(--systemSecondary)]">
                      {t('librarySongCount', { count: playlist.trackCount })}
                    </span>
                  </button>
                </li>
              );
            })}

            {signedIn &&
              userPlaylists.map((playlist) => (
                <li key={playlist.id}>
                  <button
                    type="button"
                    onClick={() =>
                      openPlaylist(playlist.id, {
                        title: playlist.title,
                        thumbnailUrl: playlist.thumbnailUrl,
                      })
                    }
                    className="group flex w-full flex-col text-left"
                  >
                    <div className="artwork-stroke relative aspect-square w-full overflow-hidden rounded-[var(--radius-artwork-medium)] bg-[var(--genericJoeColor)] shadow-[0_8px_24px_rgba(0,0,0,0.22)]">
                      {playlist.thumbnailUrl ? (
                        <img
                          src={sizedArtwork(playlist.thumbnailUrl, 360) ?? playlist.thumbnailUrl}
                          alt={playlist.title}
                          referrerPolicy="no-referrer"
                          loading="lazy"
                          className="size-full object-cover transition-transform duration-200 group-hover:scale-[1.03]"
                        />
                      ) : (
                        <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                          <ListMusic size={42} />
                        </div>
                      )}
                    </div>
                    <span className="mt-2 truncate type-callout-emphasized text-[var(--systemPrimary)] group-hover:underline">
                      {playlist.title}
                    </span>
                    <span className="truncate type-callout text-[var(--systemSecondary)]">
                      {playlist.subtitle || t('commonPlaylist')}
                    </span>
                  </button>
                </li>
              ))}

            {signedIn &&
              loadingPlaylists &&
              userPlaylists.length === 0 &&
              Array.from({ length: 3 }).map((_, idx) => (
                <li key={`pl-skel-${idx}`} className="space-y-2">
                  <div className="aspect-square w-full animate-pulse rounded-[var(--radius-artwork-medium)] bg-[var(--skeleton-fill)]" />
                  <div className="h-3.5 w-3/4 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
                </li>
              ))}
          </ul>

          <SpotifyPlaylistsPanel embedded />
        </>
      )}
    </div>
  );
}
