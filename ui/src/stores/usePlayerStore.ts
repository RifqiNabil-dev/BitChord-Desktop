import { create } from 'zustand';
import {
  FALLBACK_BACKDROP,
  clearUserQueue,
  enqueueEnd,
  enqueueNext,
  extractTrackPalette,
  getPlaybackState,
  getQueue,
  jumpToQueueIndex,
  playContext,
  playNextTrack,
  playPreviousTrack,
  playTrack,
  refreshAutoplayQueue,
  removeQueueItem,
  seekTo,
  setAutoplayEnabled,
  setCrossfadeSeconds,
  setMuted,
  setRepeatMode,
  setVolume,
  syncLocalFavorites,
  togglePlayback,
  toggleShuffle as toggleShuffleIpc,
  type AudioFormatInfo,
  type BackdropTrio,
  type PaletteColors,
  type PlaybackNoticePayload,
  type PlaybackState,
  type QueueTimeline,
  type RepeatMode,
  type Track,
} from '@/lib/tauri';

export type NavSection =
  | 'search'
  | 'home'
  | 'new'
  | 'library-recent'
  | 'library-artists'
  | 'library-albums'
  | 'library-songs'
  | 'library-local'
  | 'library-made-for-you'
  | 'library-playlists'
  | 'library-spotify'
  | 'playlist-favorites'
  | 'settings';

export type SidePanelTab = 'lyrics' | 'queue' | null;
export type ThemeMode = 'dark' | 'light' | 'system';

export type DetailRoute =
  | { kind: 'album'; browseId: string; title?: string; thumbnailUrl?: string | null }
  | { kind: 'artist'; browseId: string; name?: string; thumbnailUrl?: string | null }
  | { kind: 'playlist'; browseId: string; title?: string; thumbnailUrl?: string | null }
  | { kind: 'browse'; browseId: string; params?: string | null; title?: string };

export interface SavedAlbum {
  id: string;
  title: string;
  subtitle: string;
  thumbnailUrl: string | null;
}

export interface SavedArtist {
  id: string;
  name: string;
  thumbnailUrl: string | null;
}

const RECENT_KEY = 'bitchord-recent-tracks';
const FAVORITES_KEY = 'bitchord-favorite-tracks';
const FAVORITE_IDS_KEY = 'bitchord-favorites';
const MAX_RECENT = 40;

function readJson<T>(key: string, fallback: T): T {
  if (typeof window === 'undefined') return fallback;
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

function writeJson(key: string, value: unknown): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Ignore storage quota errors.
  }
}

function recordRecentTrack(list: Track[], track: Track): Track[] {
  const next = [track, ...list.filter((t) => t.videoId !== track.videoId)].slice(0, MAX_RECENT);
  writeJson(RECENT_KEY, next);
  return next;
}

/**
 * Non-reactive high-precision playback clock.
 * Updated on discrete Tauri IPC progress/state/seek events with zero React re-renders.
 * Progress bars and synced lyrics read `getLivePositionMs()` on demand via DOM refs.
 */
interface PlaybackClock {
  positionMs: number;
  anchorPositionMs: number;
  interpolatedMs: number;
  durationMs: number;
  anchorPerfTime: number;
  awaitingFirstProgress: boolean;
  status: PlaybackState['status'];
  isScrubbing: boolean;
  scrubPreviewMs: number;
}

const playbackClock: PlaybackClock = {
  positionMs: 0,
  anchorPositionMs: 0,
  interpolatedMs: 0,
  durationMs: 0,
  anchorPerfTime: typeof performance !== 'undefined' ? performance.now() : 0,
  awaitingFirstProgress: false,
  status: 'stopped',
  isScrubbing: false,
  scrubPreviewMs: 0,
};

const clockListeners = new Set<() => void>();

function notifyClockListeners(): void {
  clockListeners.forEach((fn) => fn());
}

/** Subscribe to discrete clock jumps (seek, track change, play/pause, backend progress anchor). */
export function subscribePlaybackClock(listener: () => void): () => void {
  clockListeners.add(listener);
  return () => {
    clockListeners.delete(listener);
  };
}

/**
 * Maximum wall-clock extrapolation beyond the last backend sample-clock anchor.
 * Backend emits `player://progress` every 100ms while audio is actually advancing;
 * capping extrapolation prevents the timeline from drifting forward when audio stalls on network.
 */
const MAX_CLOCK_EXTRAPOLATION_MS = 250;
const CLOCK_DRIFT_SNAP_THRESHOLD_MS = 80;

let clockRafId: number | null = null;

function stopClockInterpolation(): void {
  if (clockRafId !== null && typeof window !== 'undefined') {
    window.cancelAnimationFrame(clockRafId);
    clockRafId = null;
  }
}

function syncClockInterpolation(): void {
  if (typeof window === 'undefined') return;
  const shouldRun =
    playbackClock.status === 'playing' &&
    !playbackClock.isScrubbing &&
    !playbackClock.awaitingFirstProgress &&
    (typeof document === 'undefined' || !document.hidden);

  if (!shouldRun) {
    stopClockInterpolation();
    playbackClock.interpolatedMs = playbackClock.isScrubbing
      ? playbackClock.scrubPreviewMs
      : playbackClock.positionMs;
    return;
  }

  if (clockRafId !== null) return;

  const tick = (now: number) => {
    if (
      playbackClock.status !== 'playing' ||
      playbackClock.isScrubbing ||
      playbackClock.awaitingFirstProgress ||
      (typeof document !== 'undefined' && document.hidden)
    ) {
      clockRafId = null;
      return;
    }
    const elapsed = Math.min(
      Math.max(0, now - playbackClock.anchorPerfTime),
      MAX_CLOCK_EXTRAPOLATION_MS,
    );
    const raw = playbackClock.anchorPositionMs + elapsed;
    playbackClock.interpolatedMs =
      playbackClock.durationMs > 0 ? Math.min(raw, playbackClock.durationMs) : raw;
    clockRafId = window.requestAnimationFrame(tick);
  };

  clockRafId = window.requestAnimationFrame(tick);
}

if (typeof document !== 'undefined') {
  document.addEventListener('visibilitychange', () => {
    syncClockInterpolation();
  });
}

/** Returns the current steered playback position in milliseconds without triggering React state. */
export function getLivePositionMs(nowMs = performance.now()): number {
  if (playbackClock.isScrubbing) return playbackClock.scrubPreviewMs;
  if (playbackClock.status !== 'playing' || playbackClock.awaitingFirstProgress) {
    return playbackClock.positionMs;
  }
  const elapsed = Math.min(
    Math.max(0, nowMs - playbackClock.anchorPerfTime),
    MAX_CLOCK_EXTRAPOLATION_MS,
  );
  const raw = playbackClock.anchorPositionMs + elapsed;
  const clamped = playbackClock.durationMs > 0 ? Math.min(raw, playbackClock.durationMs) : raw;
  playbackClock.interpolatedMs = clamped;
  return clamped;
}

/** Returns the current effective track duration in milliseconds. */
export function getLiveDurationMs(): number {
  return playbackClock.durationMs;
}

const VOLUME_IPC_THROTTLE_MS = 45;
let pendingVolumeValue: number | null = null;
let volumeThrottleTimer: number | null = null;
let lastVolumeDispatchAt = 0;

const PLAYBACK_NOTICE_AUTO_DISMISS_MS = 6000;
let playbackNoticeTimer: number | null = null;
let playbackNoticeSeq = 0;

function clearPlaybackNoticeTimer(): void {
  if (playbackNoticeTimer !== null && typeof window !== 'undefined') {
    window.clearTimeout(playbackNoticeTimer);
    playbackNoticeTimer = null;
  }
}

function flushVolumeIpc(value: number): void {
  lastVolumeDispatchAt = typeof performance !== 'undefined' ? performance.now() : Date.now();
  void setVolume(value).catch(() => {
    // Non-fatal in non-Tauri browser preview.
  });
}

function scheduleVolumeIpc(value: number): void {
  pendingVolumeValue = value;
  if (typeof window === 'undefined') {
    pendingVolumeValue = null;
    flushVolumeIpc(value);
    return;
  }
  const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
  const elapsed = now - lastVolumeDispatchAt;

  if (elapsed >= VOLUME_IPC_THROTTLE_MS && volumeThrottleTimer === null) {
    pendingVolumeValue = null;
    flushVolumeIpc(value);
    return;
  }

  if (volumeThrottleTimer === null) {
    const delay = Math.max(0, VOLUME_IPC_THROTTLE_MS - elapsed);
    volumeThrottleTimer = window.setTimeout(() => {
      volumeThrottleTimer = null;
      if (pendingVolumeValue !== null) {
        const nextVal = pendingVolumeValue;
        pendingVolumeValue = null;
        flushVolumeIpc(nextVal);
      }
    }, delay);
  }
}

interface PlayerStore {
  /* Playback & Queue */
  playback: PlaybackState;
  volume: number;
  muted: boolean;
  queue: QueueTimeline;
  isShuffled: boolean;
  palette: PaletteColors | null;
  backdrop: BackdropTrio;
  prevPulse: number;
  nextPulse: number;

  /* Scrubbing Flag (UI visual state only; position itself stays in playbackClock) */
  isScrubbing: boolean;

  /* Navigation & Global Search (React state, no BrowserRouter) */
  activeSection: NavSection;
  lastNonSettingsSection: NavSection;
  detailStack: DetailRoute[];
  searchDraft: string;
  searchQuery: string;
  sidePanel: SidePanelTab;
  nowPlayingOpen: boolean;
  addonModalOpen: boolean;
  replayModalOpen: boolean;
  listenTogetherModalOpen: boolean;
  statsOpen: boolean;
  theme: ThemeMode;
  playbackError: string | null;
  playbackNotice: (PlaybackNoticePayload & { id: number }) | null;

  /* Local Library State */
  recentTracks: Track[];
  favoriteTracks: Track[];

  /* State Hydration & Event Reducers */
  hydrate: () => Promise<void>;
  applyStateChanged: (next: PlaybackState) => void;
  applyTrackChanged: (track: Track | null) => void;
  applyProgress: (positionMs: number, durationMs: number) => void;
  applyVolumeChanged: (volume: number, muted: boolean) => void;
  applyAudioFormatChanged: (format: AudioFormatInfo | null) => void;
  applyPaletteChanged: (palette: PaletteColors | null) => void;
  applyQueueChanged: (queue: QueueTimeline) => void;
  applyPlaybackNotice: (notice: PlaybackNoticePayload) => void;
  clearPlaybackNotice: () => void;
  setScrubbing: (scrubbing: boolean, previewMs?: number) => void;

  /* UI & Navigation Actions */
  setActiveSection: (section: NavSection) => void;
  toggleSettings: () => void;
  setSearchDraft: (draft: string) => void;
  submitSearch: (query: string) => void;
  clearSearch: () => void;
  openAlbum: (browseId: string, meta?: { title?: string; thumbnailUrl?: string | null }) => void;
  openArtist: (browseId: string, meta?: { name?: string; thumbnailUrl?: string | null }) => void;
  openPlaylist: (browseId: string, meta?: { title?: string; thumbnailUrl?: string | null }) => void;
  openBrowseCategory: (
    browseId: string,
    meta?: { params?: string | null; title?: string },
  ) => void;
  goBackDetail: () => void;
  clearDetailStack: () => void;
  toggleSidePanel: (tab: Exclude<SidePanelTab, null>) => void;
  setSidePanel: (tab: SidePanelTab) => void;
  setNowPlayingOpen: (open: boolean) => void;
  setAddonModalOpen: (open: boolean) => void;
  setReplayModalOpen: (open: boolean) => void;
  setListenTogetherModalOpen: (open: boolean) => void;
  setStatsOpen: (open: boolean) => void;
  setTheme: (theme: ThemeMode) => void;
  clearPlaybackError: () => void;
  setFavoriteTracks: (tracks: Track[]) => void;
  toggleFavoriteTrack: (track: Track) => void;

  /* Playback & Queue Commands */
  playTrackNow: (track: Track) => Promise<void>;
  playContextNow: (
    tracks: Track[],
    startIndex: number,
    options?: { shuffle?: boolean; sourceTitle?: string },
  ) => Promise<void>;
  togglePlayPause: () => Promise<void>;
  seek: (positionMs: number) => Promise<void>;
  changeVolume: (volume: number) => Promise<void>;
  toggleMute: () => Promise<void>;
  changeCrossfade: (seconds: number) => Promise<void>;
  nextTrack: () => Promise<void>;
  previousTrack: () => Promise<void>;
  jumpToQueue: (index: number) => Promise<void>;
  queueNext: (track: Track) => Promise<void>;
  queueEnd: (track: Track) => Promise<void>;
  removeFromQueue: (queueEntryId: string) => Promise<void>;
  clearManualQueue: () => Promise<void>;
  cycleRepeat: () => Promise<void>;
  toggleShuffle: () => Promise<void>;
  toggleQueueShuffle: () => Promise<void>;
  setAutoplay: (enabled: boolean) => Promise<void>;
  refreshAutoplay: () => Promise<void>;
}

const INITIAL_PLAYBACK: PlaybackState = {
  status: 'stopped',
  currentTrack: null,
  positionMs: 0,
  durationMs: 0,
  volume: 1,
  muted: false,
  crossfadeSeconds: 0,
  audioFormat: null,
};

const INITIAL_QUEUE: QueueTimeline = {
  tracks: [],
  currentIndex: null,
  repeatMode: 'off',
  shuffleEnabled: false,
  autoplayEnabled: true,
  playingFrom: null,
};

function readInitialTheme(): ThemeMode {
  if (typeof window === 'undefined') return 'dark';
  const saved = window.localStorage.getItem('bitchord-theme');
  if (saved === 'dark' || saved === 'light' || saved === 'system') return saved;
  return 'dark';
}

export function applyThemeToDocument(theme: ThemeMode): void {
  if (typeof document === 'undefined') return;
  const resolved =
    theme === 'system'
      ? window.matchMedia('(prefers-color-scheme: dark)').matches
        ? 'dark'
        : 'light'
      : theme;
  document.documentElement.setAttribute('data-theme', resolved);
}

export const usePlayerStore = create<PlayerStore>((set, get) => ({
  playback: INITIAL_PLAYBACK,
  volume: INITIAL_PLAYBACK.volume,
  muted: INITIAL_PLAYBACK.muted,
  queue: INITIAL_QUEUE,
  isShuffled: false,
  palette: null,
  backdrop: FALLBACK_BACKDROP,
  prevPulse: 0,
  nextPulse: 0,

  isScrubbing: false,

  activeSection: 'home',
  lastNonSettingsSection: 'home',
  detailStack: [],
  searchDraft: '',
  searchQuery: '',
  sidePanel: null,
  nowPlayingOpen: false,
  addonModalOpen: false,
  replayModalOpen: false,
  listenTogetherModalOpen: false,
  statsOpen: false,
  theme: readInitialTheme(),
  playbackError: null,
  playbackNotice: null,

  recentTracks: readJson<Track[]>(RECENT_KEY, []),
  favoriteTracks: readJson<Track[]>(FAVORITES_KEY, []),

  hydrate: async () => {
    try {
      const [playback, queue] = await Promise.all([getPlaybackState(), getQueue()]);
      playbackClock.positionMs = playback.positionMs;
      playbackClock.anchorPositionMs = playback.positionMs;
      playbackClock.interpolatedMs = playback.positionMs;
      playbackClock.durationMs = playback.durationMs || playback.currentTrack?.durationMs || 0;
      playbackClock.anchorPerfTime = performance.now();
      playbackClock.awaitingFirstProgress = false;
      playbackClock.status = playback.status;
      playbackClock.isScrubbing = false;
      syncClockInterpolation();
      set({
        playback,
        volume: playback.volume,
        muted: playback.muted,
        queue,
        isShuffled: Boolean(queue.shuffleEnabled),
      });
      notifyClockListeners();
      if (playback.currentTrack?.thumbnailUrl) {
        extractTrackPalette(playback.currentTrack.thumbnailUrl)
          .then((palette) => set({ palette, backdrop: palette.backdrop }))
          .catch(() => {});
      }
    } catch {
      // Ignore hydration errors in preview mode.
    }
  },

  applyStateChanged: (next) => {
    const stopped = next.status === 'stopped';
    playbackClock.positionMs = next.positionMs;
    playbackClock.anchorPositionMs = next.positionMs;
    playbackClock.interpolatedMs = next.positionMs;
    playbackClock.durationMs = next.durationMs || next.currentTrack?.durationMs || playbackClock.durationMs;
    playbackClock.anchorPerfTime = performance.now();
    playbackClock.awaitingFirstProgress = next.status === 'buffering';
    playbackClock.status = next.status;
    if (stopped) {
      playbackClock.isScrubbing = false;
    }
    syncClockInterpolation();
    set((state) => ({
      playback: next,
      volume: next.volume,
      muted: next.muted,
      isScrubbing: stopped ? false : state.isScrubbing,
    }));
    notifyClockListeners();
  },

  applyTrackChanged: (track) => {
    const now = performance.now();
    playbackClock.positionMs = 0;
    playbackClock.anchorPositionMs = 0;
    playbackClock.interpolatedMs = 0;
    playbackClock.durationMs = track?.durationMs ?? 0;
    playbackClock.anchorPerfTime = now;
    playbackClock.awaitingFirstProgress = Boolean(track);
    playbackClock.isScrubbing = false;
    stopClockInterpolation();
    set((state) => ({
      playback: {
        ...state.playback,
        currentTrack: track,
        positionMs: 0,
        durationMs: track?.durationMs ?? state.playback.durationMs,
      },
      recentTracks: track ? recordRecentTrack(state.recentTracks, track) : state.recentTracks,
      playbackError: null,
    }));
    notifyClockListeners();
    if (track?.thumbnailUrl) {
      extractTrackPalette(track.thumbnailUrl)
        .then((palette) => set({ palette, backdrop: palette.backdrop }))
        .catch(() => set({ backdrop: FALLBACK_BACKDROP }));
    } else {
      set({ palette: null, backdrop: FALLBACK_BACKDROP });
    }
  },

  applyProgress: (positionMs, durationMs) => {
    if (playbackClock.status === 'stopped' && positionMs > 0) return;
    const now = performance.now();
    const prevDuration = playbackClock.durationMs;
    const effectiveDuration = durationMs > 0 ? durationMs : prevDuration;
    playbackClock.durationMs = effectiveDuration;

    if (playbackClock.status === 'playing') {
      const wasAwaitingFirst = playbackClock.awaitingFirstProgress;
      playbackClock.awaitingFirstProgress = false;
      const localPos = wasAwaitingFirst ? positionMs : getLivePositionMs(now);
      const driftMs = Math.abs(positionMs - localPos);
      if (wasAwaitingFirst || driftMs > CLOCK_DRIFT_SNAP_THRESHOLD_MS) {
        // Immediate hard re-anchor on first progress of a new track or when drift > 80ms.
        playbackClock.positionMs = positionMs;
        playbackClock.anchorPositionMs = positionMs;
        playbackClock.interpolatedMs = positionMs;
        playbackClock.anchorPerfTime = now;
      } else {
        // Refresh anchor from backend sample clock so interpolation stays bounded and smooth.
        playbackClock.positionMs = positionMs;
        playbackClock.anchorPositionMs = positionMs;
        playbackClock.interpolatedMs = positionMs;
        playbackClock.anchorPerfTime = now;
      }
      syncClockInterpolation();
    } else {
      // Strictly halt interpolation when Buffering, Paused, or Stopped.
      playbackClock.positionMs = positionMs;
      playbackClock.anchorPositionMs = positionMs;
      playbackClock.interpolatedMs = positionMs;
      playbackClock.anchorPerfTime = now;
      stopClockInterpolation();
    }

    notifyClockListeners();
    // Only touch Zustand state if durationMs itself changed (e.g. first frame decoded)
    if (effectiveDuration !== prevDuration) {
      set((state) => ({
        playback: {
          ...state.playback,
          durationMs: effectiveDuration,
        },
      }));
    }
  },

  applyVolumeChanged: (volume, muted) => {
    // Ignore stale in-flight backend echoes while a throttled drag is still pending.
    if (volumeThrottleTimer !== null || pendingVolumeValue !== null) return;
    const clamped = Math.min(1, Math.max(0, volume));
    const current = get();
    if (current.volume === clamped && current.muted === muted) return;
    set({ volume: clamped, muted });
  },

  applyAudioFormatChanged: (format) => {
    if (format?.isLossless) {
      clearPlaybackNoticeTimer();
    }
    set((state) => ({
      playback: {
        ...state.playback,
        audioFormat: format,
      },
      playbackNotice: format?.isLossless ? null : state.playbackNotice,
    }));
  },

  applyPaletteChanged: (palette) => {
    set({
      palette,
      backdrop: palette?.backdrop ?? FALLBACK_BACKDROP,
    });
  },

  applyQueueChanged: (queue) => {
    set({ queue, isShuffled: Boolean(queue.shuffleEnabled) });
  },

  applyPlaybackNotice: (notice) => {
    clearPlaybackNoticeTimer();
    const id = ++playbackNoticeSeq;
    set({ playbackNotice: { ...notice, id } });
    if (typeof window !== 'undefined') {
      playbackNoticeTimer = window.setTimeout(() => {
        playbackNoticeTimer = null;
        if (get().playbackNotice?.id === id) {
          set({ playbackNotice: null });
        }
      }, PLAYBACK_NOTICE_AUTO_DISMISS_MS);
    }
  },

  clearPlaybackNotice: () => {
    clearPlaybackNoticeTimer();
    set({ playbackNotice: null });
  },

  setScrubbing: (scrubbing, previewMs) => {
    playbackClock.isScrubbing = scrubbing;
    if (previewMs !== undefined) {
      playbackClock.scrubPreviewMs = previewMs;
    }
    syncClockInterpolation();
    notifyClockListeners();
    if (get().isScrubbing !== scrubbing) {
      set({ isScrubbing: scrubbing });
    }
  },

  setActiveSection: (section) =>
    set((state) => ({
      activeSection: section,
      lastNonSettingsSection: section === 'settings' ? state.lastNonSettingsSection : section,
      detailStack: [],
    })),

  toggleSettings: () =>
    set((state) => {
      if (state.activeSection === 'settings' && state.detailStack.length === 0) {
        return { activeSection: state.lastNonSettingsSection, detailStack: [] };
      }
      return { activeSection: 'settings', detailStack: [] };
    }),

  setSearchDraft: (draft) => set({ searchDraft: draft }),

  submitSearch: (query) => {
    const trimmed = query.trim();
    set((state) => ({
      searchDraft: trimmed,
      searchQuery: trimmed,
      activeSection: 'search',
      lastNonSettingsSection: 'search',
      detailStack: [],
      nowPlayingOpen: false,
      playbackError: state.playbackError,
    }));
  },

  clearSearch: () => set({ searchDraft: '', searchQuery: '' }),

  openAlbum: (browseId, meta) => {
    const trimmed = browseId.trim();
    if (!trimmed) return;
    set((state) => {
      const top = state.detailStack[state.detailStack.length - 1];
      if (top?.kind === 'album' && top.browseId === trimmed) {
        return { nowPlayingOpen: false };
      }
      return {
        nowPlayingOpen: false,
        detailStack: [
          ...state.detailStack.slice(-19),
          {
            kind: 'album',
            browseId: trimmed,
            title: meta?.title,
            thumbnailUrl: meta?.thumbnailUrl ?? null,
          },
        ],
      };
    });
  },

  openArtist: (browseId, meta) => {
    const trimmed = browseId.trim();
    if (!trimmed) return;
    set((state) => {
      const top = state.detailStack[state.detailStack.length - 1];
      if (top?.kind === 'artist' && top.browseId === trimmed) {
        return { nowPlayingOpen: false };
      }
      return {
        nowPlayingOpen: false,
        detailStack: [
          ...state.detailStack.slice(-19),
          {
            kind: 'artist',
            browseId: trimmed,
            name: meta?.name,
            thumbnailUrl: meta?.thumbnailUrl ?? null,
          },
        ],
      };
    });
  },

  openPlaylist: (browseId, meta) => {
    const trimmed = browseId.trim();
    if (!trimmed) return;
    set((state) => {
      const top = state.detailStack[state.detailStack.length - 1];
      if (top?.kind === 'playlist' && top.browseId === trimmed) {
        return { nowPlayingOpen: false };
      }
      return {
        nowPlayingOpen: false,
        detailStack: [
          ...state.detailStack.slice(-19),
          {
            kind: 'playlist',
            browseId: trimmed,
            title: meta?.title,
            thumbnailUrl: meta?.thumbnailUrl ?? null,
          },
        ],
      };
    });
  },

  openBrowseCategory: (browseId, meta) => {
    const trimmed = browseId.trim();
    if (!trimmed) return;
    set((state) => ({
      nowPlayingOpen: false,
      detailStack: [
        ...state.detailStack.slice(-19),
        {
          kind: 'browse',
          browseId: trimmed,
          params: meta?.params ?? null,
          title: meta?.title,
        },
      ],
    }));
  },

  goBackDetail: () =>
    set((state) => ({
      detailStack: state.detailStack.slice(0, -1),
    })),

  clearDetailStack: () => set({ detailStack: [] }),

  toggleSidePanel: (tab) =>
    set((state) => ({
      sidePanel: state.sidePanel === tab ? null : tab,
    })),

  setSidePanel: (tab) => set({ sidePanel: tab }),

  setNowPlayingOpen: (open) => set({ nowPlayingOpen: open }),

  setAddonModalOpen: (open) => set({ addonModalOpen: open }),

  setReplayModalOpen: (open) => set({ replayModalOpen: open }),
  setListenTogetherModalOpen: (open) => set({ listenTogetherModalOpen: open }),

  setStatsOpen: (open) => set({ statsOpen: open }),

  setTheme: (theme) => {
    if (typeof window !== 'undefined') {
      window.localStorage.setItem('bitchord-theme', theme);
    }
    applyThemeToDocument(theme);
    set({ theme });
  },

  clearPlaybackError: () => set({ playbackError: null }),

  setFavoriteTracks: (tracks) => {
    writeJson(FAVORITES_KEY, tracks);
    writeJson(
      FAVORITE_IDS_KEY,
      tracks.map((t) => t.videoId),
    );
    set({ favoriteTracks: tracks });
  },

  toggleFavoriteTrack: (track) =>
    set((state) => {
      const exists = state.favoriteTracks.some((t) => t.videoId === track.videoId);
      const next = exists
        ? state.favoriteTracks.filter((t) => t.videoId !== track.videoId)
        : [track, ...state.favoriteTracks];
      writeJson(FAVORITES_KEY, next);
      writeJson(
        FAVORITE_IDS_KEY,
        next.map((t) => t.videoId),
      );
      void syncLocalFavorites(next, true).catch(() => {});
      return { favoriteTracks: next };
    }),

  playTrackNow: async (track) => {
    playbackClock.positionMs = 0;
    playbackClock.anchorPositionMs = 0;
    playbackClock.interpolatedMs = 0;
    playbackClock.durationMs = track.durationMs ?? 0;
    playbackClock.anchorPerfTime = performance.now();
    playbackClock.awaitingFirstProgress = true;
    playbackClock.status = 'buffering';
    playbackClock.isScrubbing = false;
    stopClockInterpolation();
    set((state) => ({
      playbackError: null,
      recentTracks: recordRecentTrack(state.recentTracks, track),
      playback: {
        ...state.playback,
        status: 'buffering',
        currentTrack: track,
        positionMs: 0,
        durationMs: track.durationMs ?? 0,
      },
    }));
    notifyClockListeners();
    if (track.thumbnailUrl) {
      extractTrackPalette(track.thumbnailUrl)
        .then((palette) => set({ palette, backdrop: palette.backdrop }))
        .catch(() => {});
    }
    try {
      const format = await playTrack(track, true);
      set((state) => ({
        playback: {
          ...state.playback,
          audioFormat: format,
        },
      }));
    } catch (err) {
      const message =
        err && typeof err === 'object' && 'message' in err
          ? String((err as { message: unknown }).message)
          : String(err);
      playbackClock.status = 'paused';
      stopClockInterpolation();
      set((state) => ({
        playbackError: message,
        playback: { ...state.playback, status: 'paused' },
      }));
    }
  },

  playContextNow: async (tracks, startIndex, options) => {
    if (tracks.length === 0) return;
    const shuffle = Boolean(options?.shuffle);
    const safeIdx = shuffle ? 0 : Math.min(Math.max(0, startIndex), tracks.length - 1);
    const previewTrack = tracks[safeIdx];
    playbackClock.positionMs = 0;
    playbackClock.anchorPositionMs = 0;
    playbackClock.interpolatedMs = 0;
    playbackClock.durationMs = previewTrack?.durationMs ?? 0;
    playbackClock.anchorPerfTime = performance.now();
    playbackClock.awaitingFirstProgress = true;
    playbackClock.status = 'buffering';
    playbackClock.isScrubbing = false;
    stopClockInterpolation();

    set((state) => ({
      playbackError: null,
      recentTracks: previewTrack
        ? recordRecentTrack(state.recentTracks, previewTrack)
        : state.recentTracks,
      playback: {
        ...state.playback,
        status: 'buffering',
        currentTrack: previewTrack ?? state.playback.currentTrack,
        positionMs: 0,
        durationMs: previewTrack?.durationMs ?? 0,
      },
    }));
    notifyClockListeners();

    if (previewTrack?.thumbnailUrl) {
      extractTrackPalette(previewTrack.thumbnailUrl)
        .then((palette) => set({ palette, backdrop: palette.backdrop }))
        .catch(() => {});
    }

    try {
      const format = await playContext(tracks, safeIdx, shuffle, options?.sourceTitle, true);
      if (format) {
        set((state) => ({
          playback: {
            ...state.playback,
            audioFormat: format,
          },
        }));
      }
    } catch (err) {
      const message =
        err && typeof err === 'object' && 'message' in err
          ? String((err as { message: unknown }).message)
          : String(err);
      playbackClock.status = 'paused';
      stopClockInterpolation();
      set((state) => ({
        playbackError: message,
        playback: { ...state.playback, status: 'paused' },
      }));
    }
  },

  togglePlayPause: async () => {
    const next = await togglePlayback();
    get().applyStateChanged(next);
  },

  seek: async (positionMs) => {
    const clamped = Math.max(0, Math.round(positionMs));
    playbackClock.positionMs = clamped;
    playbackClock.anchorPositionMs = clamped;
    playbackClock.interpolatedMs = clamped;
    playbackClock.anchorPerfTime = performance.now();
    playbackClock.awaitingFirstProgress = false;
    playbackClock.isScrubbing = false;
    syncClockInterpolation();
    set({ isScrubbing: false });
    notifyClockListeners();
    try {
      const next = await seekTo(clamped);
      get().applyStateChanged(next);
    } catch {
      // Non-fatal if stopped.
    }
  },

  changeVolume: async (volume) => {
    const clamped = Math.min(1, Math.max(0, volume));
    set({ volume: clamped, muted: clamped === 0 });
    scheduleVolumeIpc(clamped);
  },

  toggleMute: async () => {
    const nextMuted = !get().muted;
    set({ muted: nextMuted });
    try {
      await setMuted(nextMuted);
    } catch {
      // Non-fatal in non-Tauri browser preview.
    }
  },

  changeCrossfade: async (seconds) => {
    const clamped = Math.min(12, Math.max(0, seconds));
    set((state) => ({ playback: { ...state.playback, crossfadeSeconds: clamped } }));
    const next = await setCrossfadeSeconds(clamped);
    get().applyStateChanged(next);
  },

  nextTrack: async () => {
    const { queue } = get();
    let preview: Track | null = null;
    if (queue.currentIndex !== null && queue.tracks.length > 0) {
      if (queue.repeatMode === 'one') {
        preview = queue.tracks[queue.currentIndex] ?? null;
      } else if (queue.currentIndex + 1 < queue.tracks.length) {
        const candidate = queue.tracks[queue.currentIndex + 1] ?? null;
        if (
          candidate &&
          (candidate.queueTier !== 'AUTOPLAY' || queue.autoplayEnabled)
        ) {
          preview = candidate;
        }
      } else if (queue.repeatMode === 'all') {
        preview =
          queue.tracks.find((t) => t.queueTier !== 'USER_QUEUE') ?? queue.tracks[0] ?? null;
      }
    }

    if (preview) {
      playbackClock.positionMs = 0;
      playbackClock.anchorPositionMs = 0;
      playbackClock.interpolatedMs = 0;
      playbackClock.durationMs = preview.durationMs ?? 0;
      playbackClock.anchorPerfTime = performance.now();
      playbackClock.awaitingFirstProgress = true;
      playbackClock.status = 'buffering';
      playbackClock.isScrubbing = false;
      stopClockInterpolation();
      set((s) => ({
        nextPulse: s.nextPulse + 1,
        playbackError: null,
        playback: {
          ...s.playback,
          status: 'buffering',
          currentTrack: preview,
          positionMs: 0,
          durationMs: preview.durationMs ?? 0,
        },
      }));
      notifyClockListeners();
    } else {
      set((s) => ({ nextPulse: s.nextPulse + 1 }));
    }

    try {
      const format = await playNextTrack();
      if (format) {
        set((s) => ({
          playback: {
            ...s.playback,
            audioFormat: format,
          },
        }));
      } else {
        const latest = await getPlaybackState();
        get().applyStateChanged(latest);
      }
    } catch (err) {
      const message =
        err && typeof err === 'object' && 'message' in err
          ? String((err as { message: unknown }).message)
          : String(err);
      playbackClock.status = 'paused';
      stopClockInterpolation();
      set((s) => ({
        playbackError: message,
        playback: { ...s.playback, status: 'paused' },
      }));
    }
  },

  previousTrack: async () => {
    const { seek, queue } = get();
    if (getLivePositionMs() > 3000) {
      set((s) => ({ prevPulse: s.prevPulse + 1 }));
      await seek(0);
      return;
    }

    let preview: Track | null = null;
    if (queue.currentIndex !== null && queue.tracks.length > 0) {
      if (queue.currentIndex > 0) {
        preview = queue.tracks[queue.currentIndex - 1] ?? null;
      } else if (queue.repeatMode === 'all') {
        preview = queue.tracks[queue.tracks.length - 1] ?? null;
      } else {
        preview = queue.tracks[0] ?? null;
      }
    }

    if (preview) {
      playbackClock.positionMs = 0;
      playbackClock.anchorPositionMs = 0;
      playbackClock.interpolatedMs = 0;
      playbackClock.durationMs = preview.durationMs ?? 0;
      playbackClock.anchorPerfTime = performance.now();
      playbackClock.awaitingFirstProgress = true;
      playbackClock.status = 'buffering';
      playbackClock.isScrubbing = false;
      stopClockInterpolation();
      set((s) => ({
        prevPulse: s.prevPulse + 1,
        playbackError: null,
        playback: {
          ...s.playback,
          status: 'buffering',
          currentTrack: preview,
          positionMs: 0,
          durationMs: preview.durationMs ?? 0,
        },
      }));
      notifyClockListeners();
    } else {
      set((s) => ({ prevPulse: s.prevPulse + 1 }));
    }

    try {
      const format = await playPreviousTrack();
      if (format) {
        set((s) => ({
          playback: {
            ...s.playback,
            audioFormat: format,
          },
        }));
      } else {
        const latest = await getPlaybackState();
        get().applyStateChanged(latest);
      }
    } catch (err) {
      const message =
        err && typeof err === 'object' && 'message' in err
          ? String((err as { message: unknown }).message)
          : String(err);
      playbackClock.status = 'paused';
      stopClockInterpolation();
      set((s) => ({
        playbackError: message,
        playback: { ...s.playback, status: 'paused' },
      }));
    }
  },

  jumpToQueue: async (index) => {
    const target = get().queue.tracks[index] ?? null;
    if (target) {
      playbackClock.positionMs = 0;
      playbackClock.anchorPositionMs = 0;
      playbackClock.interpolatedMs = 0;
      playbackClock.durationMs = target.durationMs ?? 0;
      playbackClock.anchorPerfTime = performance.now();
      playbackClock.awaitingFirstProgress = true;
      playbackClock.status = 'buffering';
      playbackClock.isScrubbing = false;
      stopClockInterpolation();
      set((s) => ({
        playbackError: null,
        playback: {
          ...s.playback,
          status: 'buffering',
          currentTrack: target,
          positionMs: 0,
          durationMs: target.durationMs ?? 0,
        },
      }));
      notifyClockListeners();
    }
    try {
      const format = await jumpToQueueIndex(index);
      if (format) {
        set((s) => ({
          playback: {
            ...s.playback,
            audioFormat: format,
          },
        }));
      } else {
        const latest = await getPlaybackState();
        get().applyStateChanged(latest);
      }
    } catch (err) {
      const message =
        err && typeof err === 'object' && 'message' in err
          ? String((err as { message: unknown }).message)
          : String(err);
      playbackClock.status = 'paused';
      stopClockInterpolation();
      set((s) => ({
        playbackError: message,
        playback: { ...s.playback, status: 'paused' },
      }));
    }
  },

  queueNext: async (track) => {
    const q = await enqueueNext(track);
    set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
  },

  queueEnd: async (track) => {
    const q = await enqueueEnd(track);
    set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
  },

  removeFromQueue: async (queueEntryId) => {
    const q = await removeQueueItem(queueEntryId);
    set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
  },

  clearManualQueue: async () => {
    const q = await clearUserQueue();
    set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
  },

  cycleRepeat: async () => {
    const cur = get().queue.repeatMode;
    const nextMode: RepeatMode = cur === 'off' ? 'all' : cur === 'all' ? 'one' : 'off';
    const q = await setRepeatMode(nextMode);
    set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
  },

  toggleShuffle: async () => {
    try {
      const q = await toggleShuffleIpc();
      set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
    } catch {
      // Non-fatal in preview mode
    }
  },

  toggleQueueShuffle: async () => {
    await get().toggleShuffle();
  },

  setAutoplay: async (enabled) => {
    set((state) => ({
      queue: {
        ...state.queue,
        autoplayEnabled: enabled,
        tracks: enabled
          ? state.queue.tracks
          : state.queue.tracks.filter(
              (t, idx) => idx <= (state.queue.currentIndex ?? -1) || t.queueTier !== 'AUTOPLAY',
            ),
      },
    }));
    try {
      const q = await setAutoplayEnabled(enabled);
      set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
    } catch {
      // Revert to backend truth on error
      try {
        const q = await getQueue();
        set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
      } catch {
        // Ignore in preview mode
      }
    }
  },

  refreshAutoplay: async () => {
    try {
      const q = await refreshAutoplayQueue();
      set({ queue: q, isShuffled: Boolean(q.shuffleEnabled) });
    } catch {
      // Non-fatal
    }
  },
}));
