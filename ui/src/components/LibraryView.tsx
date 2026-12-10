import { useMemo, useState } from 'react';
import {
  Disc3,
  FolderOpen,
  Globe,
  HardDrive,
  Heart,
  ListEnd,
  ListMusic,
  ListStart,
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
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import {
  useHomeFeedQuery,
  useLibraryAlbumsQuery,
  useLibraryArtistsQuery,
  useLikedSongsQuery,
  useLocalFoldersQuery,
  useLocalLibraryMutations,
  useLocalTracksQuery,
  useUserPlaylistsQuery,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import {
  formatTimeMs,
  localTrackToTrack,
  type CatalogItem,
  type CatalogShelf,
  type HomeShelf,
  type LocalSourceKind,
  type Track,
} from '@/lib/tauri';
import { usePlayerStore, type NavSection } from '@/stores/usePlayerStore';

const TITLES: Record<string, string> = {
  'library-recent': 'Recently Played',
  'library-artists': 'Artists',
  'library-albums': 'Albums',
  'library-songs': 'Songs',
  'library-local': 'Local Music',
  'library-made-for-you': 'Made for You',
  'library-playlists': 'All Playlists',
  'playlist-favorites': 'Favorite Songs',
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
          <span>Play</span>
        </button>
      </div>

      {/* Column Header matching upstream TrackList.tsx playlist variant */}
      <div className="grid h-8 grid-cols-[minmax(0,36.5fr)_minmax(0,25.25fr)_minmax(0,25.25fr)_minmax(0,13fr)] items-center type-callout-emphasized text-[var(--systemSecondary)] max-md:hidden">
        <div className="ps-2">Song</div>
        <div className="pe-2.5">Artist</div>
        <div className="pe-4">Album</div>
        <div className="pe-4 text-right">Time</div>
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
                    title="Play Next"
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
                    title="Add to Queue"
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

export function LibraryView({ section }: { section: NavSection }) {
  const recentTracks = usePlayerStore((s) => s.recentTracks);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const openPlaylist = usePlayerStore((s) => s.openPlaylist);
  const { data: homeFeed } = useHomeFeedQuery();
  const { data: authStatus } = useYouTubeAuthQuery();
  const { signIn } = useYouTubeAuthMutations();
  const signedIn = Boolean(authStatus?.signedIn);

  const { data: remoteLikedSongs = [], isLoading: loadingLiked } = useLikedSongsQuery(signedIn);
  const { data: remotePlaylists = [], isLoading: loadingPlaylists } = useUserPlaylistsQuery(signedIn);
  const { data: remoteAlbums = [], isLoading: loadingAlbums } = useLibraryAlbumsQuery(signedIn);
  const { data: remoteArtists = [], isLoading: loadingArtists } = useLibraryArtistsQuery(signedIn);
  const { data: localTracksRaw = [], isLoading: loadingLocal } = useLocalTracksQuery();
  const { data: localFolders = [] } = useLocalFoldersQuery();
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
    section === 'playlist-favorites' && signedIn ? 'Liked Music' : (TITLES[section] ?? 'Library');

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
            <span>Sign in with YouTube Music</span>
          </button>
        )}
        <button
          type="button"
          onClick={() => setActiveSection('search')}
          className="rounded-full bg-[var(--button-pill-background-color)] px-5 py-2 type-body-emphasized text-[var(--button-pill-color)] transition-opacity hover:opacity-90"
        >
          Discover Music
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
          <PlaylistTrackRows tracks={recentTracks} sourceTitle="Recently Played" />
        ) : (
          emptyBlock(
            'No listening history yet',
            'Songs you play in BitChord appear here immediately for quick replay.',
          )
        ))}

      {(section === 'library-songs' || section === 'playlist-favorites') &&
        (signedIn && loadingLiked && effectiveSongs.length === 0 ? (
          trackListSkeleton
        ) : effectiveSongs.length > 0 ? (
          <PlaylistTrackRows
            tracks={effectiveSongs}
            sourceTitle={signedIn ? 'Liked Music' : 'Favorite Songs'}
          />
        ) : (
          emptyBlock(
            signedIn ? 'No Liked Music yet' : 'No Favorite Songs yet',
            signedIn
              ? 'Songs you like on YouTube Music will appear here automatically.'
              : 'Sign in with YouTube Music or tap the star icon in the player bar to save your favorite tracks.',
          )
        ))}

      {section === 'library-local' && (
        <div>
          <div className="mx-[var(--body-gutter)] mt-3 flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-1.5">
              {(
                [
                  { id: 'all', label: `All (${localTracksRaw.length})`, Icon: HardDrive },
                  {
                    id: 'local',
                    label: `Local (${localTracksRaw.filter((t) => t.sourceKind === 'local').length})`,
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
                <span>{localMutations.scan.isPending ? 'Scanning...' : 'Rescan'}</span>
              </button>
              <button
                type="button"
                onClick={() => setActiveSection('settings')}
                className="inline-flex items-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-3 py-1.5 text-[12px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25"
              >
                <Settings size={13} />
                <span>Manage Sources</span>
              </button>
            </div>
          </div>

          {loadingLocal && filteredLocalTracks.length === 0 ? (
            trackListSkeleton
          ) : filteredLocalTracks.length > 0 ? (
            <PlaylistTrackRows tracks={filteredLocalTracks} sourceTitle="Local Music" />
          ) : (
            <div className="mx-[var(--body-gutter)] mt-8 flex flex-col items-center justify-center rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-6 py-16 text-center">
              <HardDrive size={36} className="mb-3 text-[var(--systemTertiary)]" />
              <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
                {localFolders.length === 0
                  ? 'No local or network music sources yet'
                  : 'No matching audio tracks found'}
              </div>
              <p className="mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
                {localFolders.length === 0
                  ? 'Add Windows music folders, SMB shares (\\\\server\\share), or WebDAV servers in Settings to index and play FLAC, WAV, ALAC, MP3, M4A, Opus, and OGG files.'
                  : 'Run a library scan or check your source filter / 30-second non-music filter in Settings.'}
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
                    <span>Scan Library</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setActiveSection('settings')}
                  className="rounded-full bg-[var(--button-pill-background-color)] px-5 py-2 type-body-emphasized text-[var(--button-pill-color)] transition-opacity hover:opacity-90"
                >
                  Open Settings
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
          emptyBlock(
            'No Artists yet',
            'Sign in with YouTube Music or play songs to see your library artists here.',
          )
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
          emptyBlock(
            'No Albums yet',
            'Sign in with YouTube Music or save albums to see your collection here.',
          )
        ))}

      {section === 'library-made-for-you' &&
        (homeFeed && homeFeed.shelves.length > 0 ? (
          <div>
            {homeFeed.shelves.slice(0, 4).map((shelf, idx) => (
              <CatalogShelfView
                key={`mfy-${shelf.title}-${idx}`}
                shelf={homeShelfToCatalog(shelf)}
              />
            ))}
          </div>
        ) : (
          emptyBlock(
            'Personalized mixes',
            'Explore and play songs from Home or New to build your Made for You mixes.',
          )
        ))}

      {section === 'library-playlists' && (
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
                {signedIn ? 'Liked Music' : 'Favorite Songs'}
              </span>
              <span className="truncate type-callout text-[var(--systemSecondary)]">
                {effectiveSongs.length} {effectiveSongs.length === 1 ? 'song' : 'songs'}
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
                Recently Played
              </span>
              <span className="truncate type-callout text-[var(--systemSecondary)]">
                {recentTracks.length} {recentTracks.length === 1 ? 'song' : 'songs'}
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
                Local Music
              </span>
              <span className="truncate type-callout text-[var(--systemSecondary)]">
                {localTracksRaw.length} {localTracksRaw.length === 1 ? 'song' : 'songs'}
              </span>
            </button>
          </li>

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
                    {playlist.subtitle || 'Playlist'}
                  </span>
                </button>
              </li>
            ))}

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
                Local Music
              </span>
              <span className="truncate type-callout text-[var(--systemSecondary)]">
                {localTracksRaw.length} {localTracksRaw.length === 1 ? 'song' : 'songs'}
              </span>
            </button>
          </li>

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
      )}
    </div>
  );
}
