import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { usePlayerStore } from '@/stores/usePlayerStore';
import {
  fetchLyrics,
  getAddonResolutionMode,
  getAlbumDetail,
  getAppInfo,
  getArtistDetail,
  getBrowseCategory,
  getExploreFeed,
  getHomeFeed,
  getMoodsAndGenres,
  getSearchSuggestions,
  installAddon,
  listAddons,
  removeAddon,
  reorderAddons,
  searchCatalog,
  searchTracks,
  setAddonQuality,
  setAddonResolutionMode,
  toggleAddon,
  type AddonResolutionMode,
  type SearchFilter,
  type Track,
} from '@/lib/tauri';

export function useAppInfoQuery() {
  return useQuery({
    queryKey: ['app-info'],
    queryFn: getAppInfo,
    staleTime: 60_000,
  });
}

export function useHomeFeedQuery() {
  return useQuery({
    queryKey: ['home-feed'],
    queryFn: getHomeFeed,
    staleTime: 5 * 60_000,
    retry: 1,
  });
}

export function useMoodsAndGenresQuery() {
  return useQuery({
    queryKey: ['moods-and-genres'],
    queryFn: getMoodsAndGenres,
    staleTime: 15 * 60_000,
    retry: 1,
  });
}

export function useExploreFeedQuery() {
  return useQuery({
    queryKey: ['explore-feed'],
    queryFn: getExploreFeed,
    staleTime: 10 * 60_000,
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
    staleTime: 10 * 60_000,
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
    retry: 1,
  });
}

export function useAlbumDetailQuery(browseId: string | null) {
  return useQuery({
    queryKey: ['album-detail', browseId],
    queryFn: () => getAlbumDetail(browseId!),
    enabled: Boolean(browseId && browseId.trim().length > 0),
    staleTime: 10 * 60_000,
    retry: 1,
  });
}

export function useArtistDetailQuery(browseId: string | null) {
  return useQuery({
    queryKey: ['artist-detail', browseId],
    queryFn: () => getArtistDetail(browseId!),
    enabled: Boolean(browseId && browseId.trim().length > 0),
    staleTime: 10 * 60_000,
    retry: 1,
  });
}

export function useTrackLyricsQuery(track: Track | null) {
  const playbackDurationMs = usePlayerStore((s) => s.playback.durationMs);
  const effectiveDurationMs =
    (playbackDurationMs > 0 ? playbackDurationMs : null) ?? track?.durationMs ?? null;
  const durationSecs = effectiveDurationMs ? Math.round(effectiveDurationMs / 1000) : 0;

  return useQuery({
    queryKey: ['lyrics', track?.videoId, track?.title, track?.artist, durationSecs],
    queryFn: () =>
      fetchLyrics({
        title: track!.title,
        artist: track!.artist,
        album: track!.albumName,
        durationMs: effectiveDurationMs,
        videoId: track!.videoId,
      }),
    enabled: Boolean(track && track.title.trim().length > 0),
    staleTime: 10 * 60_000,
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
