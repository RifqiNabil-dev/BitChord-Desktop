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
  playNextTrack,
  playPreviousTrack,
  playTrack,
  removeQueueItem,
  seekTo,
  setCrossfadeSeconds,
  setMuted,
  setRepeatMode,
  setVolume,
  togglePlayback,
  toggleShuffle,
  type AudioFormatInfo,
  type BackdropTrio,
  type PaletteColors,
  type PlaybackState,
  type QueueTimeline,
  type RepeatMode,
  type Track,
} from '@/lib/tauri';

export type NavSection = 'home' | 'search' | 'library' | 'playlists' | 'settings';
export type SidePanelTab = 'lyrics' | 'queue' | null;
export type ThemeMode = 'dark' | 'light' | 'system';

interface PlayerStore {
  /* Playback & Queue */
  playback: PlaybackState;
  queue: QueueTimeline;
  palette: PaletteColors | null;
  backdrop: BackdropTrio;

  /* Smooth Local Progress Steering */
  displayPositionMs: number;
  lastProgressAnchorMs: number;
  lastProgressAnchorAt: number;
  isScrubbing: boolean;

  /* Navigation & Overlays */
  activeSection: NavSection;
  sidePanel: SidePanelTab;
  nowPlayingOpen: boolean;
  addonModalOpen: boolean;
  statsOpen: boolean;
  theme: ThemeMode;
  playbackError: string | null;

  /* State Hydration & Event Reducers */
  hydrate: () => Promise<void>;
  applyStateChanged: (next: PlaybackState) => void;
  applyTrackChanged: (track: Track | null) => void;
  applyProgress: (positionMs: number, durationMs: number) => void;
  applyAudioFormatChanged: (format: AudioFormatInfo | null) => void;
  applyPaletteChanged: (palette: PaletteColors | null) => void;
  applyQueueChanged: (queue: QueueTimeline) => void;
  tickSteeredProgress: (nowMs: number) => void;
  setScrubbing: (scrubbing: boolean, previewMs?: number) => void;

  /* UI Actions */
  setActiveSection: (section: NavSection) => void;
  toggleSidePanel: (tab: Exclude<SidePanelTab, null>) => void;
  setSidePanel: (tab: SidePanelTab) => void;
  setNowPlayingOpen: (open: boolean) => void;
  setAddonModalOpen: (open: boolean) => void;
  setStatsOpen: (open: boolean) => void;
  setTheme: (theme: ThemeMode) => void;
  clearPlaybackError: () => void;

  /* Playback & Queue Commands */
  playTrackNow: (track: Track) => Promise<void>;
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
  toggleQueueShuffle: () => Promise<void>;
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
  queue: INITIAL_QUEUE,
  palette: null,
  backdrop: FALLBACK_BACKDROP,

  displayPositionMs: 0,
  lastProgressAnchorMs: 0,
  lastProgressAnchorAt: performance.now(),
  isScrubbing: false,

  activeSection: 'home',
  sidePanel: null,
  nowPlayingOpen: false,
  addonModalOpen: false,
  statsOpen: false,
  theme: readInitialTheme(),
  playbackError: null,

  hydrate: async () => {
    try {
      const [playback, queue] = await Promise.all([getPlaybackState(), getQueue()]);
      const now = performance.now();
      set({
        playback,
        queue,
        displayPositionMs: playback.positionMs,
        lastProgressAnchorMs: playback.positionMs,
        lastProgressAnchorAt: now,
      });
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
    const now = performance.now();
    set((state) => {
      const stopped = next.status === 'stopped';
      const pos = stopped ? 0 : next.positionMs;
      return {
        playback: next,
        isScrubbing: stopped ? false : state.isScrubbing,
        displayPositionMs: !stopped && state.isScrubbing ? state.displayPositionMs : pos,
        lastProgressAnchorMs: pos,
        lastProgressAnchorAt: now,
      };
    });
  },

  applyTrackChanged: (track) => {
    const now = performance.now();
    set((state) => ({
      playback: {
        ...state.playback,
        currentTrack: track,
        positionMs: 0,
        durationMs: track?.durationMs ?? state.playback.durationMs,
      },
      displayPositionMs: 0,
      lastProgressAnchorMs: 0,
      lastProgressAnchorAt: now,
      playbackError: null,
    }));
    if (track?.thumbnailUrl) {
      extractTrackPalette(track.thumbnailUrl)
        .then((palette) => set({ palette, backdrop: palette.backdrop }))
        .catch(() => set({ backdrop: FALLBACK_BACKDROP }));
    } else {
      set({ palette: null, backdrop: FALLBACK_BACKDROP });
    }
  },

  applyProgress: (positionMs, durationMs) => {
    const now = performance.now();
    set((state) => {
      if (state.playback.status === 'stopped' && positionMs > 0) {
        return state;
      }
      const effectiveDuration = durationMs > 0 ? durationMs : state.playback.durationMs;
      return {
        playback: {
          ...state.playback,
          positionMs,
          durationMs: effectiveDuration,
        },
        lastProgressAnchorMs: positionMs,
        lastProgressAnchorAt: now,
        displayPositionMs: state.isScrubbing ? state.displayPositionMs : positionMs,
      };
    });
  },

  applyAudioFormatChanged: (format) => {
    set((state) => ({
      playback: {
        ...state.playback,
        audioFormat: format,
      },
    }));
  },

  applyPaletteChanged: (palette) => {
    set({
      palette,
      backdrop: palette?.backdrop ?? FALLBACK_BACKDROP,
    });
  },

  applyQueueChanged: (queue) => {
    set({ queue });
  },

  tickSteeredProgress: (nowMs) => {
    const { playback, isScrubbing, lastProgressAnchorMs, lastProgressAnchorAt } = get();
    if (isScrubbing || playback.status !== 'playing') return;
    const elapsed = Math.max(0, nowMs - lastProgressAnchorAt);
    const duration = playback.durationMs || playback.currentTrack?.durationMs || 0;
    const raw = lastProgressAnchorMs + elapsed;
    const clamped = duration > 0 ? Math.min(raw, duration) : raw;
    set({ displayPositionMs: clamped });
  },

  setScrubbing: (scrubbing, previewMs) => {
    set((state) => ({
      isScrubbing: scrubbing,
      displayPositionMs: previewMs !== undefined ? previewMs : state.displayPositionMs,
    }));
  },

  setActiveSection: (section) => set({ activeSection: section }),

  toggleSidePanel: (tab) =>
    set((state) => ({
      sidePanel: state.sidePanel === tab ? null : tab,
    })),

  setSidePanel: (tab) => set({ sidePanel: tab }),

  setNowPlayingOpen: (open) => set({ nowPlayingOpen: open }),

  setAddonModalOpen: (open) => set({ addonModalOpen: open }),

  setStatsOpen: (open) => set({ statsOpen: open }),

  setTheme: (theme) => {
    if (typeof window !== 'undefined') {
      window.localStorage.setItem('bitchord-theme', theme);
    }
    applyThemeToDocument(theme);
    set({ theme });
  },

  clearPlaybackError: () => set({ playbackError: null }),

  playTrackNow: async (track) => {
    const now = performance.now();
    set((state) => ({
      playbackError: null,
      playback: {
        ...state.playback,
        status: 'buffering',
        currentTrack: track,
        positionMs: 0,
        durationMs: track.durationMs ?? 0,
      },
      displayPositionMs: 0,
      lastProgressAnchorMs: 0,
      lastProgressAnchorAt: now,
    }));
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
    const now = performance.now();
    set({
      displayPositionMs: clamped,
      lastProgressAnchorMs: clamped,
      lastProgressAnchorAt: now,
      isScrubbing: false,
    });
    try {
      const next = await seekTo(clamped);
      get().applyStateChanged(next);
    } catch {
      // Non-fatal if stopped.
    }
  },

  changeVolume: async (volume) => {
    const clamped = Math.min(1, Math.max(0, volume));
    set((state) => ({ playback: { ...state.playback, volume: clamped, muted: clamped === 0 } }));
    const next = await setVolume(clamped);
    get().applyStateChanged(next);
  },

  toggleMute: async () => {
    const muted = !get().playback.muted;
    set((state) => ({ playback: { ...state.playback, muted } }));
    const next = await setMuted(muted);
    get().applyStateChanged(next);
  },

  changeCrossfade: async (seconds) => {
    const clamped = Math.min(12, Math.max(0, seconds));
    set((state) => ({ playback: { ...state.playback, crossfadeSeconds: clamped } }));
    const next = await setCrossfadeSeconds(clamped);
    get().applyStateChanged(next);
  },

  nextTrack: async () => {
    try {
      await playNextTrack();
    } catch {
      // Ignore empty queue.
    }
  },

  previousTrack: async () => {
    const { displayPositionMs, seek } = get();
    if (displayPositionMs > 3000) {
      await seek(0);
      return;
    }
    try {
      await playPreviousTrack();
    } catch {
      // Ignore empty queue.
    }
  },

  jumpToQueue: async (index) => {
    try {
      await jumpToQueueIndex(index);
    } catch {
      // Ignore invalid index.
    }
  },

  queueNext: async (track) => {
    const q = await enqueueNext(track);
    set({ queue: q });
  },

  queueEnd: async (track) => {
    const q = await enqueueEnd(track);
    set({ queue: q });
  },

  removeFromQueue: async (queueEntryId) => {
    const q = await removeQueueItem(queueEntryId);
    set({ queue: q });
  },

  clearManualQueue: async () => {
    const q = await clearUserQueue();
    set({ queue: q });
  },

  cycleRepeat: async () => {
    const cur = get().queue.repeatMode;
    const nextMode: RepeatMode = cur === 'off' ? 'all' : cur === 'all' ? 'one' : 'off';
    const q = await setRepeatMode(nextMode);
    set({ queue: q });
  },

  toggleQueueShuffle: async () => {
    const q = await toggleShuffle();
    set({ queue: q });
  },
}));
