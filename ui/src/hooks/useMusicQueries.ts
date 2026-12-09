import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { usePlayerStore } from '@/stores/usePlayerStore';
import {
  fetchLyrics,
  getAppInfo,
  getHomeFeed,
  getMoodsAndGenres,
  installAddon,
  listAddons,
  removeAddon,
  reorderAddons,
  searchTracks,
  setAddonQuality,
  toggleAddon,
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
