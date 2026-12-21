import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import { usePlayerStore } from '@/stores/usePlayerStore';
import {
  addLocalFolder,
  addTrackToLocalPlaylist,
  addTrackToYouTubePlaylist,
  configureNetworkShare,
  createListenTogetherRoom,
  getAppleAlbumArtwork,
  getAppleArtistArt,
  getListenTogetherRelayConfig,
  getListenTogetherState,
  joinListenTogetherRoom,
  leaveListenTogetherRoom,
  listenListenTogetherChanged,
  updateListenTogetherRelayUrl,
  createLocalPlaylist,
  createYouTubePlaylist,
  deleteLocalPlaylist,
  exportBackupData,
  fetchLyrics,
  getAddonResolutionMode,
  getAlbumDetail,
  getAppInfo,
  getArtistDetail,
  getBrowseCategory,
  getDiscordRpcSettings,
  getDiscordRpcStatus,
  getDspSettings,
  getExploreFeed,
  getHomeFeed,
  getHomeFeedContinuation,
  getLibraryAlbums,
  getLibraryArtists,
  getLikedSongs,
  getLocalLibrarySettings,
  getLocalTracks,
  getLyricsSourcesConfig,
  getMoodsAndGenres,
  getPlaylistTracks,
  getReplayStats,
  getSearchSuggestions,
  getSpotifyAuthStatus,
  getUiContentPreferences,
  getUserPlaylists,
  getYouTubeAuthStatus,
  importBackupData,
  installAddon,
  listAddons,
  listAudioOutputDevices,
  listLocalFolders,
  listLocalPlaylists,
  listSpotifyPlaylists,
  listYouTubeAccounts,
  logoutSpotify,
  logoutYouTube,
  openSpotifyLogin,
  openYouTubeLogin,
  removeAddon,
  removeLocalFolder,
  removeYouTubeAccount,
  reorderAddons,
  scanLocalLibrary,
  searchCatalog,
  searchTracks,
  setAddonQuality,
  setAddonResolutionMode,
  setAudioOutputDevice,
  setLocalFilterNonMusic,
  setTrackLiked,
  setUiZoomLevel,
  switchYouTubeAccount,
  syncSpotifyPlaylist,
  toggleAddon,
  updateDiscordRpcSettings,
  updateDspSettings,
  updateLyricsSourcesConfig,
  updateUiContentPreferences,
  type AddonResolutionMode,
  type DiscordRpcSettings,
  type DspSettings,
  type LyricsSourcesConfig,
  type NetworkShareConfig,
  type SearchFilter,
  type Track,
  type UiContentPreferences,
} from '@/lib/tauri';

const GC_SHORT_MS = 2 * 60_000;
const GC_MEDIUM_MS = 5 * 60_000;
const GC_BROWSE_MS = 10 * 60_000;
const MAX_HOME_FEED_PAGES = 8;

export function useAppInfoQuery() {
  return useQuery({
    queryKey: ['app-info'],
    queryFn: getAppInfo,
    staleTime: 60_000,
    gcTime: GC_MEDIUM_MS,
  });
}

export function useHomeFeedQuery() {
  return useInfiniteQuery({
    queryKey: ['home-feed'],
    initialPageParam: null as string | null,
    queryFn: ({ pageParam }) =>
      pageParam ? getHomeFeedContinuation(pageParam) : getHomeFeed(),
    getNextPageParam: (lastPage, allPages) =>
      allPages.length < MAX_HOME_FEED_PAGES &&
      lastPage.continuation &&
      lastPage.continuation.trim().length > 0
        ? lastPage.continuation
        : undefined,
    staleTime: 5 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function useMoodsAndGenresQuery() {
  return useQuery({
    queryKey: ['moods-and-genres'],
    queryFn: getMoodsAndGenres,
    staleTime: 10 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function useExploreFeedQuery() {
  return useQuery({
    queryKey: ['explore-feed'],
    queryFn: getExploreFeed,
    staleTime: 10 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function useBrowseCategoryQuery(
  browseId: string | null,
  params?: string | null,
  title?: string | null,
) {
  return useQuery({
    queryKey: ['browse-category', browseId, params ?? ''],
    queryFn: () => getBrowseCategory(browseId!, params, title),
    enabled: Boolean(browseId && browseId.trim().length > 0),
    staleTime: 5 * 60_000,
    gcTime: GC_MEDIUM_MS,
    retry: 1,
  });
}

export function useSearchSuggestionsQuery(query: string) {
  const trimmed = query.trim();
  return useQuery({
    queryKey: ['search-suggestions', trimmed],
    queryFn: () => getSearchSuggestions(trimmed),
    enabled: trimmed.length > 0,
    staleTime: 60_000,
    gcTime: GC_SHORT_MS,
    retry: false,
  });
}

export function useSearchTracksQuery(query: string, filter: SearchFilter) {
  const trimmed = query.trim();
  return useQuery({
    queryKey: ['search-tracks', trimmed, filter],
    queryFn: () => searchTracks(trimmed, filter),
    enabled: trimmed.length > 0,
    staleTime: 2 * 60_000,
    gcTime: GC_MEDIUM_MS,
    retry: 1,
  });
}

export function useSearchCatalogQuery(query: string, filter: SearchFilter) {
  const trimmed = query.trim();
  return useQuery({
    queryKey: ['search-catalog', trimmed, filter],
    queryFn: () => searchCatalog(trimmed, filter),
    enabled: trimmed.length > 0,
    staleTime: 2 * 60_000,
    gcTime: GC_MEDIUM_MS,
    retry: 1,
  });
}

export function useAlbumDetailQuery(browseId: string | null) {
  return useQuery({
    queryKey: ['album-detail', browseId],
    queryFn: () => getAlbumDetail(browseId!),
    enabled: Boolean(browseId && browseId.trim().length > 0),
    staleTime: 5 * 60_000,
    gcTime: GC_MEDIUM_MS,
    retry: 1,
  });
}

export function useArtistDetailQuery(browseId: string | null) {
  return useQuery({
    queryKey: ['artist-detail', browseId],
    queryFn: () => getArtistDetail(browseId!),
    enabled: Boolean(browseId && browseId.trim().length > 0),
    staleTime: 5 * 60_000,
    gcTime: GC_MEDIUM_MS,
    retry: 1,
  });
}

export function useTrackLyricsQuery(
  videoId: string | null | undefined,
  title: string,
  artist: string,
  album?: string | null,
  trackDurationMs?: number | null,
) {
  const playbackDurationMs = usePlayerStore((s) => s.playback.durationMs);
  const effectiveDurationMs =
    (playbackDurationMs > 0 ? playbackDurationMs : null) ?? trackDurationMs ?? null;
  const durationSecs = effectiveDurationMs ? Math.round(effectiveDurationMs / 1000) : 0;

  return useQuery({
    queryKey: ['lyrics', videoId ?? null, title, artist, durationSecs],
    queryFn: () =>
      fetchLyrics({
        title,
        artist,
        album: album ?? null,
        durationMs: effectiveDurationMs,
        videoId: videoId ?? null,
      }),
    enabled: Boolean(videoId && title.trim().length > 0),
    staleTime: 10 * 60_000,
    gcTime: GC_MEDIUM_MS,
    retry: 1,
  });
}

export function useAddonsQuery() {
  return useQuery({
    queryKey: ['addons'],
    queryFn: listAddons,
    staleTime: 30_000,
  });
}

export function useAddonMutations() {
  const qc = useQueryClient();
  const invalidate = () => {
    qc.invalidateQueries({ queryKey: ['addons'] });
    qc.invalidateQueries({ queryKey: ['app-info'] });
  };

  const install = useMutation({
    mutationFn: (manifestUrl: string) => installAddon(manifestUrl),
    onSuccess: invalidate,
  });

  const toggle = useMutation({
    mutationFn: ({ addonId, enabled }: { addonId: string; enabled: boolean }) =>
      toggleAddon(addonId, enabled),
    onSuccess: invalidate,
  });

  const reorder = useMutation({
    mutationFn: (orderedIds: string[]) => reorderAddons(orderedIds),
    onSuccess: invalidate,
  });

  const remove = useMutation({
    mutationFn: (addonId: string) => removeAddon(addonId),
    onSuccess: invalidate,
  });

  const setQuality = useMutation({
    mutationFn: ({ addonId, quality }: { addonId: string; quality: string | null }) =>
      setAddonQuality(addonId, quality),
    onSuccess: invalidate,
  });

  return { install, toggle, reorder, remove, setQuality };
}

export function useAddonResolutionModeQuery() {
  return useQuery({
    queryKey: ['addon-resolution-mode'],
    queryFn: getAddonResolutionMode,
    staleTime: 60_000,
  });
}

export function useSetAddonResolutionModeMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (mode: AddonResolutionMode) => setAddonResolutionMode(mode),
    onSuccess: (savedMode) => {
      qc.setQueryData(['addon-resolution-mode'], savedMode);
    },
  });
}

export function useYouTubeAuthQuery() {
  return useQuery({
    queryKey: ['youtube-auth'],
    queryFn: getYouTubeAuthStatus,
    staleTime: 5 * 60_000,
    retry: 1,
  });
}

export function useYouTubeAccountsQuery() {
  return useQuery({
    queryKey: ['youtube-accounts'],
    queryFn: listYouTubeAccounts,
    staleTime: 60_000,
    retry: 1,
  });
}

export function useYouTubeAuthMutations() {
  const qc = useQueryClient();

  const invalidateAccountCaches = (status?: Awaited<ReturnType<typeof getYouTubeAuthStatus>>) => {
    if (status) {
      qc.setQueryData(['youtube-auth'], status);
    } else {
      qc.invalidateQueries({ queryKey: ['youtube-auth'] });
    }
    qc.invalidateQueries({ queryKey: ['youtube-accounts'] });
    qc.invalidateQueries({ queryKey: ['home-feed'] });
    qc.invalidateQueries({ queryKey: ['user-playlists'] });
    qc.invalidateQueries({ queryKey: ['liked-songs'] });
    qc.invalidateQueries({ queryKey: ['library-albums'] });
    qc.invalidateQueries({ queryKey: ['library-artists'] });
    qc.invalidateQueries({ queryKey: ['playlist-tracks'] });
  };

  const signIn = useMutation({
    mutationFn: (addAccount?: boolean) => openYouTubeLogin(Boolean(addAccount)),
  });

  const switchAccount = useMutation({
    mutationFn: (accountId: string) => switchYouTubeAccount(accountId),
    onSuccess: (status) => invalidateAccountCaches(status),
  });

  const removeAccount = useMutation({
    mutationFn: (accountId: string) => removeYouTubeAccount(accountId),
    onSuccess: (status) => invalidateAccountCaches(status),
  });

  const signOut = useMutation({
    mutationFn: logoutYouTube,
    onSuccess: (status) => invalidateAccountCaches(status),
  });

  return { signIn, switchAccount, removeAccount, signOut };
}

export function useSpotifyAuthQuery() {
  return useQuery({
    queryKey: ['spotify-auth'],
    queryFn: getSpotifyAuthStatus,
    staleTime: 5 * 60_000,
    retry: 1,
  });
}

export function useSpotifyAuthMutations() {
  const qc = useQueryClient();

  const signIn = useMutation({
    mutationFn: () => openSpotifyLogin(),
  });

  const signOut = useMutation({
    mutationFn: logoutSpotify,
    onSuccess: (status) => {
      qc.setQueryData(['spotify-auth'], status);
      qc.removeQueries({ queryKey: ['spotify-playlists'] });
    },
  });

  return { signIn, signOut };
}

export function useSpotifyPlaylistsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['spotify-playlists'],
    queryFn: listSpotifyPlaylists,
    enabled,
    staleTime: 5 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function useSyncSpotifyPlaylistMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (params: {
      spotifyPlaylistId: string;
      title?: string | null;
      description?: string | null;
      thumbnailUrl?: string | null;
    }) => syncSpotifyPlaylist(params),
    onSuccess: (summary) => {
      qc.invalidateQueries({ queryKey: ['local-playlists'] });
      qc.invalidateQueries({ queryKey: ['spotify-playlists'] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', summary.playlistId] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', summary.remoteBrowseId] });
    },
  });
}

export function useLocalPlaylistsQuery() {
  return useQuery({
    queryKey: ['local-playlists'],
    queryFn: listLocalPlaylists,
    staleTime: 30_000,
  });
}

export function useDeleteLocalPlaylistMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (playlistId: string) => deleteLocalPlaylist(playlistId),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['local-playlists'] });
      qc.invalidateQueries({ queryKey: ['spotify-playlists'] });
    },
  });
}

export function useCreateLocalPlaylistMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (params: {
      title: string;
      description?: string | null;
      initialTracks?: Track[];
    }) => createLocalPlaylist(params),
    onSuccess: (created) => {
      qc.invalidateQueries({ queryKey: ['local-playlists'] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', created.id] });
    },
  });
}

export function useAddTrackToLocalPlaylistMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ playlistId, track }: { playlistId: string; track: Track }) =>
      addTrackToLocalPlaylist(playlistId, track),
    onSuccess: (updated) => {
      qc.invalidateQueries({ queryKey: ['local-playlists'] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', updated.id] });
      if (updated.remoteBrowseId) {
        qc.invalidateQueries({ queryKey: ['playlist-tracks', updated.remoteBrowseId] });
      }
    },
  });
}

export function useAddTrackToYouTubePlaylistMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ playlistId, videoId }: { playlistId: string; videoId: string }) =>
      addTrackToYouTubePlaylist(playlistId, videoId),
    onSuccess: (_data, vars) => {
      qc.invalidateQueries({ queryKey: ['user-playlists'] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', vars.playlistId] });
      const stripped = vars.playlistId.startsWith('VL')
        ? vars.playlistId.slice(2)
        : vars.playlistId;
      qc.invalidateQueries({ queryKey: ['playlist-tracks', stripped] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', `VL${stripped}`] });
    },
  });
}

export function useCreateYouTubePlaylistMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (params: {
      title: string;
      description?: string | null;
      privacyStatus?: string | null;
      videoIds?: string[];
    }) => createYouTubePlaylist(params),
    onSuccess: (playlistId) => {
      qc.invalidateQueries({ queryKey: ['user-playlists'] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', playlistId] });
      qc.invalidateQueries({ queryKey: ['playlist-tracks', `VL${playlistId}`] });
    },
  });
}

export function useUserPlaylistsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['user-playlists'],
    queryFn: getUserPlaylists,
    enabled,
    staleTime: 5 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function useLikedSongsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['liked-songs'],
    queryFn: getLikedSongs,
    enabled,
    staleTime: 5 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function useLibraryAlbumsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['library-albums'],
    queryFn: getLibraryAlbums,
    enabled,
    staleTime: 5 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function useLibraryArtistsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['library-artists'],
    queryFn: getLibraryArtists,
    enabled,
    staleTime: 5 * 60_000,
    gcTime: GC_BROWSE_MS,
    retry: 1,
  });
}

export function usePlaylistTracksQuery(browseId: string | null) {
  return useQuery({
    queryKey: ['playlist-tracks', browseId],
    queryFn: () => getPlaylistTracks(browseId!),
    enabled: Boolean(browseId && browseId.trim().length > 0),
    staleTime: 5 * 60_000,
    gcTime: GC_MEDIUM_MS,
    retry: 1,
  });
}

export function useToggleLikedTrackMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({
      track,
      nextLiked,
      signedIn,
    }: {
      track: Track;
      nextLiked: boolean;
      signedIn: boolean;
    }) => {
      if (!signedIn) {
        usePlayerStore.getState().toggleFavoriteTrack(track);
        return;
      }
      await setTrackLiked(track.videoId, nextLiked);
    },
    onMutate: async ({ track, nextLiked, signedIn }) => {
      if (!signedIn) return { prev: undefined as Track[] | undefined };
      await qc.cancelQueries({ queryKey: ['liked-songs'] });
      const prev = qc.getQueryData<Track[]>(['liked-songs']);
      qc.setQueryData<Track[]>(['liked-songs'], (current = []) => {
        const filtered = current.filter((t) => t.videoId !== track.videoId);
        return nextLiked ? [track, ...filtered] : filtered;
      });
      return { prev };
    },
    onError: (_err, vars, ctx) => {
      if (vars.signedIn && ctx?.prev !== undefined) {
        qc.setQueryData(['liked-songs'], ctx.prev);
      }
    },
    onSettled: (_data, _err, vars) => {
      if (vars.signedIn) {
        qc.invalidateQueries({ queryKey: ['liked-songs'] });
      }
    },
  });
}

export function useDiscordRpcSettingsQuery() {
  return useQuery({
    queryKey: ['discord-rpc-settings'],
    queryFn: getDiscordRpcSettings,
    staleTime: 60_000,
  });
}

export function useDiscordRpcStatusQuery() {
  return useQuery({
    queryKey: ['discord-rpc-status'],
    queryFn: getDiscordRpcStatus,
    staleTime: 10_000,
  });
}

export function useUpdateDiscordRpcSettingsMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (settings: DiscordRpcSettings) => updateDiscordRpcSettings(settings),
    onSuccess: (saved) => {
      qc.setQueryData(['discord-rpc-settings'], saved);
      if (!saved.enabled) {
        qc.setQueryData(['discord-rpc-status'], 'disabled');
      } else {
        qc.invalidateQueries({ queryKey: ['discord-rpc-status'] });
      }
    },
  });
}

export function useReplayStatsQuery(year?: number | null, enabled = true) {
  return useQuery({
    queryKey: ['replay-stats', year ?? 'current'],
    queryFn: () => getReplayStats(year),
    enabled,
    staleTime: 30_000,
  });
}

export function useExportBackupMutation() {
  return useMutation({
    mutationFn: (includeAddons?: boolean) => exportBackupData(includeAddons ?? false),
  });
}

export function useImportBackupMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (jsonStr: string) => importBackupData(jsonStr),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ['replay-stats'] });
      qc.invalidateQueries({ queryKey: ['addons'] });
      qc.invalidateQueries({ queryKey: ['app-info'] });
      qc.invalidateQueries({ queryKey: ['addon-resolution-mode'] });
      qc.invalidateQueries({ queryKey: ['discord-rpc-settings'] });
      qc.invalidateQueries({ queryKey: ['discord-rpc-status'] });
      qc.invalidateQueries({ queryKey: ['dsp-settings'] });
      qc.invalidateQueries({ queryKey: ['audio-output-devices'] });
      qc.invalidateQueries({ queryKey: ['ui-content-preferences'] });
      qc.invalidateQueries({ queryKey: ['lyrics-sources-config'] });
      qc.invalidateQueries({ queryKey: ['lyrics'] });
      qc.invalidateQueries({ queryKey: ['local-playlists'] });
      qc.invalidateQueries({ queryKey: ['spotify-playlists'] });
    },
  });
}

export function useAudioOutputDevicesQuery() {
  return useQuery({
    queryKey: ['audio-output-devices'],
    queryFn: listAudioOutputDevices,
    staleTime: 15_000,
  });
}

export function useSetAudioOutputDeviceMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (deviceName: string | null) => setAudioOutputDevice(deviceName),
    onSuccess: (savedDeviceName) => {
      qc.setQueryData<DspSettings | undefined>(['dsp-settings'], (prev) =>
        prev ? { ...prev, outputDeviceName: savedDeviceName } : prev,
      );
      qc.invalidateQueries({ queryKey: ['audio-output-devices'] });
    },
  });
}

export function useDspSettingsQuery() {
  return useQuery({
    queryKey: ['dsp-settings'],
    queryFn: getDspSettings,
    staleTime: 60_000,
  });
}

export function useUpdateDspSettingsMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (settings: DspSettings) => updateDspSettings(settings),
    onSuccess: (saved) => {
      qc.setQueryData(['dsp-settings'], saved);
    },
  });
}

export function useLocalFoldersQuery() {
  return useQuery({
    queryKey: ['local-folders'],
    queryFn: listLocalFolders,
    staleTime: 30_000,
  });
}

export function useLocalTracksQuery(filterNonMusic?: boolean) {
  return useQuery({
    queryKey: ['local-tracks', filterNonMusic ?? 'default'],
    queryFn: () => getLocalTracks(filterNonMusic),
    staleTime: 30_000,
    gcTime: GC_MEDIUM_MS,
  });
}

export function useLocalLibrarySettingsQuery() {
  return useQuery({
    queryKey: ['local-library-settings'],
    queryFn: getLocalLibrarySettings,
    staleTime: 60_000,
  });
}

export function useLocalLibraryMutations() {
  const qc = useQueryClient();
  const invalidateAll = () => {
    qc.invalidateQueries({ queryKey: ['local-folders'] });
    qc.invalidateQueries({ queryKey: ['local-tracks'] });
  };

  const addFolder = useMutation({
    mutationFn: ({ path, name }: { path: string; name?: string | null }) =>
      addLocalFolder(path, name),
    onSuccess: invalidateAll,
  });

  const removeFolder = useMutation({
    mutationFn: (folderId: string) => removeLocalFolder(folderId),
    onSuccess: invalidateAll,
  });

  const configureShare = useMutation({
    mutationFn: (config: NetworkShareConfig) => configureNetworkShare(config),
    onSuccess: invalidateAll,
  });

  const scan = useMutation({
    mutationFn: (folderId?: string | null) => scanLocalLibrary(folderId),
    onSuccess: invalidateAll,
  });

  const setFilterNonMusic = useMutation({
    mutationFn: (enabled: boolean) => setLocalFilterNonMusic(enabled),
    onSuccess: (saved) => {
      qc.setQueryData(['local-library-settings'], saved);
      qc.invalidateQueries({ queryKey: ['local-tracks'] });
    },
  });

  return { addFolder, removeFolder, configureShare, scan, setFilterNonMusic };
}

export function useUiContentPreferencesQuery() {
  return useQuery({
    queryKey: ['ui-content-preferences'],
    queryFn: getUiContentPreferences,
    staleTime: 60_000,
  });
}

export function useUpdateUiContentPreferencesMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (preferences: UiContentPreferences) => updateUiContentPreferences(preferences),
    onMutate: async (nextPrefs) => {
      await qc.cancelQueries({ queryKey: ['ui-content-preferences'] });
      const prev = qc.getQueryData<UiContentPreferences>(['ui-content-preferences']);
      qc.setQueryData(['ui-content-preferences'], nextPrefs);
      return { prev };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) {
        qc.setQueryData(['ui-content-preferences'], ctx.prev);
      }
    },
    onSuccess: (saved) => {
      qc.setQueryData(['ui-content-preferences'], saved);
    },
  });
}

export function useSetUiZoomLevelMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (zoomPercent: number) => setUiZoomLevel(zoomPercent),
    onMutate: async (zoomPercent) => {
      await qc.cancelQueries({ queryKey: ['ui-content-preferences'] });
      const prev = qc.getQueryData<UiContentPreferences>(['ui-content-preferences']);
      if (prev) {
        qc.setQueryData<UiContentPreferences>(['ui-content-preferences'], {
          ...prev,
          uiZoomPercent: zoomPercent,
        });
      }
      return { prev };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) {
        qc.setQueryData(['ui-content-preferences'], ctx.prev);
      }
    },
    onSuccess: (savedZoom) => {
      qc.setQueryData<UiContentPreferences | undefined>(['ui-content-preferences'], (prev) =>
        prev ? { ...prev, uiZoomPercent: savedZoom } : prev,
      );
    },
  });
}

export function useLyricsSourcesConfigQuery() {
  return useQuery({
    queryKey: ['lyrics-sources-config'],
    queryFn: getLyricsSourcesConfig,
    staleTime: 60_000,
  });
}

export function useUpdateLyricsSourcesConfigMutation() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (config: LyricsSourcesConfig) => updateLyricsSourcesConfig(config),
    onMutate: async (nextConfig) => {
      await qc.cancelQueries({ queryKey: ['lyrics-sources-config'] });
      const prev = qc.getQueryData<LyricsSourcesConfig>(['lyrics-sources-config']);
      qc.setQueryData(['lyrics-sources-config'], nextConfig);
      return { prev };
    },
    onError: (_err, _vars, ctx) => {
      if (ctx?.prev) {
        qc.setQueryData(['lyrics-sources-config'], ctx.prev);
      }
    },
    onSuccess: (saved) => {
      qc.setQueryData(['lyrics-sources-config'], saved);
      qc.invalidateQueries({ queryKey: ['lyrics'] });
    },
  });
}

/* ── Apple Music artwork & Listen Together ───────────────────────────────── */

const APPLE_CACHE_MS = GC_BROWSE_MS;

export function useAppleArtistArtQuery(artistName: string | null | undefined, enabled: boolean) {
  return useQuery({
    queryKey: ['apple-artist-art', artistName?.trim().toLowerCase() ?? ''],
    queryFn: () => getAppleArtistArt(artistName as string),
    enabled: enabled && Boolean(artistName?.trim()),
    staleTime: APPLE_CACHE_MS,
    gcTime: APPLE_CACHE_MS,
    retry: false,
  });
}

export function useAppleAlbumArtworkQuery(
  albumTitle: string | null | undefined,
  artistName: string | null | undefined,
  enabled: boolean,
) {
  return useQuery({
    queryKey: [
      'apple-album-artwork',
      albumTitle?.trim().toLowerCase() ?? '',
      artistName?.trim().toLowerCase() ?? '',
    ],
    queryFn: () => getAppleAlbumArtwork(albumTitle as string, artistName ?? ''),
    enabled: enabled && Boolean(albumTitle?.trim()),
    staleTime: APPLE_CACHE_MS,
    gcTime: APPLE_CACHE_MS,
    retry: false,
  });
}

export function useListenTogetherState() {
  const qc = useQueryClient();
  const query = useQuery({
    queryKey: ['listen-together-state'],
    queryFn: getListenTogetherState,
    staleTime: Infinity,
  });
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void listenListenTogetherChanged((state) => {
      qc.setQueryData(['listen-together-state'], state);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [qc]);
  return query;
}

export function useListenTogetherRelayConfigQuery() {
  return useQuery({
    queryKey: ['listen-together-relay-config'],
    queryFn: getListenTogetherRelayConfig,
    staleTime: Infinity,
  });
}

export function useListenTogetherMutations() {
  const qc = useQueryClient();
  const setState = (state: unknown) => qc.setQueryData(['listen-together-state'], state);
  const create = useMutation({ mutationFn: () => createListenTogetherRoom(), onSuccess: setState });
  const join = useMutation({
    mutationFn: (roomCode: string) => joinListenTogetherRoom(roomCode),
    onSuccess: setState,
  });
  const leave = useMutation({ mutationFn: leaveListenTogetherRoom, onSuccess: setState });
  const updateRelay = useMutation({
    mutationFn: (relayUrl: string | null) => updateListenTogetherRelayUrl(relayUrl),
    onSuccess: (cfg) => qc.setQueryData(['listen-together-relay-config'], cfg),
  });
  return { create, join, leave, updateRelay };
}
