This file is a merged representation of a subset of the codebase, containing specifically included files and files not matching ignore patterns, combined into a single document by Repomix.

<file_summary>
This section contains a summary of this file.

<purpose>
This file contains a packed representation of a subset of the repository's contents that is considered the most important context.
It is designed to be easily consumable by AI systems for analysis, code review,
or other automated processes.
</purpose>

<file_format>
The content is organized as follows:
1. This summary section
2. Repository information
3. Directory structure
4. Repository files (if enabled)
5. Multiple file entries, each consisting of:
  - File path as an attribute
  - Full contents of the file
</file_format>

<usage_guidelines>
- This file should be treated as read-only. Any changes should be made to the
  original repository files, not this packed version.
- When processing this file, use the file path to distinguish
  between different files in the repository.
- Be aware that this file may contain sensitive information. Handle it with
  the same level of security as you would the original repository.
</usage_guidelines>

<notes>
- Some files may have been excluded based on .gitignore rules and Repomix's configuration
- Binary files are not included in this packed representation. Please refer to the Repository Structure section for a complete list of file paths, including binary files
- Only files matching these patterns are included: ui/**
- Files matching these patterns are excluded: .env, .env.*, **/.env, **/.env.*, target/**, **/target/**, reference/**, Cargo.lock, **/Cargo.lock, LICENSE, *.db, *.db-wal, *.db-shm, bitchord-snapshot.md, snapshot-*.md, ui/node_modules/**, ui/dist/**, ui/.vite/**, ui/package-lock.json, ui/src/components/icons/**
- Files matching patterns in .gitignore are excluded
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
ui/
  public/
    favicon.png
    theme-init.css
    theme-init.js
  src/
    assets/
      logo.png
    components/
      AddonManagerModal.tsx
      AlbumView.tsx
      ArtistView.tsx
      BrowseCategoryView.tsx
      CatalogShelfView.tsx
      HomeView.tsx
      LibraryView.tsx
      ListenTogetherModal.tsx
      LyricsView.tsx
      MotionArtwork.tsx
      NewView.tsx
      NowPlayingView.tsx
      PlayerBar.tsx
      PlayingIndicator.tsx
      PlaylistView.tsx
      ReplayModal.tsx
      RightSidePanel.tsx
      SearchView.tsx
      SettingsView.tsx
      Sidebar.tsx
      StatsForNerdsPopover.tsx
      TitleBar.tsx
      TopSearchBar.tsx
      TrackActionMenu.tsx
    hooks/
      useMusicQueries.ts
      useProgressRefs.ts
    lib/
      artwork.ts
      i18n.ts
      tauri.ts
    stores/
      usePlayerStore.ts
      useUpdaterStore.ts
    styles/
      global.css
      tokens.css
    App.tsx
    main.tsx
    vite-env.d.ts
  index.html
  package.json
  tsconfig.json
  tsconfig.node.json
  vite.config.ts
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path="ui/public/theme-init.css">
html,
body,
#root {
  background-color: #1f1f1f;
  margin: 0;
  height: 100%;
  overflow: hidden;
}

html[data-theme='light'],
html[data-theme='light'] body,
html[data-theme='light'] #root {
  background-color: #ffffff;
}
</file>

<file path="ui/public/theme-init.js">
(function () {
  try {
    var saved = localStorage.getItem('bitchord-theme');
    var theme =
      saved === 'light' || saved === 'dark'
        ? saved
        : saved === 'system'
          ? window.matchMedia('(prefers-color-scheme: dark)').matches
            ? 'dark'
            : 'light'
          : 'dark';
    document.documentElement.setAttribute('data-theme', theme);
  } catch (e) {}
})();
</file>

<file path="ui/src/components/MotionArtwork.tsx">
import { useEffect, useRef, useState } from 'react';

/** Tracks `prefers-reduced-motion: reduce` live. */
function useReducedMotion(): boolean {
  const [reduced, setReduced] = useState(
    () => typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  );
  useEffect(() => {
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    const onChange = () => setReduced(mq.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);
  return reduced;
}

/** `true` while the window/tab is visible (video is unmounted while minimized to tray). */
function usePageVisible(): boolean {
  const [visible, setVisible] = useState(() => !document.hidden);
  useEffect(() => {
    const onChange = () => setVisible(!document.hidden);
    document.addEventListener('visibilitychange', onChange);
    return () => document.removeEventListener('visibilitychange', onChange);
  }, []);
  return visible;
}

interface MotionArtworkProps {
  /** MP4 or HLS (.m3u8) animated cover URL. */
  src: string | null | undefined;
  poster?: string | null;
  /** Enable only while the surface is open AND audio is playing. */
  active: boolean;
  className?: string;
}

/**
 * Apple Music animated artwork. The `<video>` element is only mounted while `active`,
 * motion is allowed and the window is visible; on unmount the source is released so
 * RAM/GPU return to baseline immediately.
 */
export function MotionArtwork({ src, poster, active, className }: MotionArtworkProps) {
  const reducedMotion = useReducedMotion();
  const pageVisible = usePageVisible();
  const shouldPlay = Boolean(src) && active && !reducedMotion && pageVisible;
  if (!shouldPlay || !src) return null;
  return <MotionVideo key={src} src={src} poster={poster} className={className} />;
}

function MotionVideo({
  src,
  poster,
  className,
}: {
  src: string;
  poster?: string | null;
  className?: string;
}) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    let cancelled = false;
    let hls: { destroy: () => void } | null = null;
    const isHls = /\.m3u8(\?|$)/i.test(src);

    const start = () => {
      void video.play().catch(() => undefined);
    };

    if (!isHls || video.canPlayType('application/vnd.apple.mpegurl')) {
      video.src = src;
      start();
    } else {
      void import('hls.js')
        .then(({ default: Hls }) => {
          if (cancelled || !Hls.isSupported()) return;
          const instance = new Hls({
            capLevelToPlayerSize: true,
            maxBufferLength: 8,
            maxMaxBufferLength: 12,
            backBufferLength: 0,
            enableWorker: true,
          });
          hls = instance;
          instance.loadSource(src);
          instance.attachMedia(video);
          instance.on(Hls.Events.MANIFEST_PARSED, start);
        })
        .catch(() => undefined);
    }

    return () => {
      cancelled = true;
      hls?.destroy();
      video.pause();
      video.removeAttribute('src');
      video.load();
    };
  }, [src]);

  return (
    <video
      ref={videoRef}
      autoPlay
      loop
      muted
      playsInline
      disablePictureInPicture
      preload="auto"
      poster={poster ?? undefined}
      onPlaying={() => setReady(true)}
      aria-hidden="true"
      className={`${className ?? ''} transition-opacity duration-500 ${ready ? 'opacity-100' : 'opacity-0'}`}
    />
  );
}
</file>

<file path="ui/src/components/PlayingIndicator.tsx">
import { useEffect, useRef, useState } from 'react';
import { usePlayerStore } from '@/stores/usePlayerStore';

const BAR_MINIMUMS = [0.38, 0.78, 0.52] as const;
const FRAME_GAP_MS = 33; // ~30 FPS cap for WebView2 efficiency

function barHeight(index: number, minimum: number, ms: number): number {
  const duration = 520 + index * 130;
  const peak = 260 + index * 50;
  let t = Math.floor(ms) % (2 * duration);
  if (t < 0) t += 2 * duration;
  if (t > duration) t = 2 * duration - t;
  return t <= peak
    ? minimum + ((1 - minimum) * t) / peak
    : 1 - ((1 - minimum) * (t - peak)) / (duration - peak);
}

/**
 * 3-bar now-playing waveform matching BitChord's Apple Music / Android indicator.
 * Automatically halts its rAF loop when paused, covered by Full-Screen Now Playing,
 * hidden, or when reduced-motion is preferred.
 */
export function PlayingIndicator({
  playing = true,
  plate = true,
  className = '',
}: {
  playing?: boolean;
  plate?: boolean;
  className?: string;
}) {
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const [visible, setVisible] = useState(() =>
    typeof document === 'undefined' ? true : !document.hidden,
  );
  const barRefs = useRef<(HTMLSpanElement | null)[]>([]);
  const elapsedRef = useRef(0);

  useEffect(() => {
    const onVis = () => setVisible(!document.hidden);
    document.addEventListener('visibilitychange', onVis);
    return () => document.removeEventListener('visibilitychange', onVis);
  }, []);

  const reducedMotion =
    typeof window !== 'undefined' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const running = playing && !nowPlayingOpen && visible && !reducedMotion;

  useEffect(() => {
    const apply = (ms: number) => {
      BAR_MINIMUMS.forEach((min, i) => {
        const el = barRefs.current[i];
        if (!el) return;
        const h = running || elapsedRef.current > 0 ? barHeight(i, min, ms) : min;
        el.style.transform = `scaleY(${h.toFixed(3)})`;
      });
    };

    apply(elapsedRef.current);
    if (!running) return;

    let rafId = 0;
    let lastTs: number | null = null;
    let lastPaint = 0;

    const tick = (now: number) => {
      if (lastTs !== null) {
        elapsedRef.current += Math.max(0, now - lastTs);
      }
      lastTs = now;
      if (now - lastPaint >= FRAME_GAP_MS) {
        lastPaint = now;
        apply(elapsedRef.current);
      }
      rafId = window.requestAnimationFrame(tick);
    };

    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [running]);

  const bars = (
    <span className="inline-flex h-[14px] w-[13px] items-end gap-[2px]" aria-hidden="true">
      {BAR_MINIMUMS.map((min, i) => (
        <span
          key={i}
          ref={(el) => {
            barRefs.current[i] = el;
          }}
          className="h-full w-[3px] origin-bottom rounded-[1.5px] bg-current will-change-transform"
          style={{ transform: `scaleY(${min})` }}
        />
      ))}
    </span>
  );

  if (!plate) {
    return (
      <span
        className={`inline-grid size-6 place-items-center ${className}`}
        role="img"
        aria-label="Now playing"
      >
        {bars}
      </span>
    );
  }

  return (
    <span
      className={`inline-grid size-6 place-items-center rounded-[6px] bg-black/55 text-white ${className}`}
      role="img"
      aria-label="Now playing"
    >
      {bars}
    </span>
  );
}
</file>

<file path="ui/src/components/TrackActionMenu.tsx">
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type PointerEvent as ReactPointerEvent,
} from 'react';
import { createPortal } from 'react-dom';
import {
  Activity,
  ChevronLeft,
  ChevronRight,
  Cloud,
  Disc3,
  HardDrive,
  Heart,
  ListEnd,
  ListMusic,
  ListPlus,
  ListStart,
  Loader2,
  MoreHorizontal,
  Plus,
  User,
} from 'lucide-react';
import {
  useAddTrackToLocalPlaylistMutation,
  useAddTrackToYouTubePlaylistMutation,
  useCreateLocalPlaylistMutation,
  useCreateYouTubePlaylistMutation,
  useLikedSongsQuery,
  useLocalPlaylistsQuery,
  useToggleLikedTrackMutation,
  useUserPlaylistsQuery,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { extractErrorMessage, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const MENU_OPEN_EVENT = 'bitchord:track-action-menu-open';
const VIEWPORT_PADDING = 12;
const TRIGGER_GAP = 8;

export interface TrackActionMenuProps {
  track: Track;
  /** Always display "Stats for Nerds" (used in PlayerBar). Otherwise shown only for active track. */
  alwaysShowStats?: boolean;
  /** Preferred vertical direction when opening; flips automatically if constrained by viewport. */
  preferredVertical?: 'down' | 'up';
  /** Optional controlled open state (e.g. PlayerBar closing menu when volume opens). */
  open?: boolean;
  /** Fired whenever open state changes so parent rows/cards can preserve hover styling. */
  onOpenChange?: (open: boolean) => void;
  /** Fired when an action finishes and closes the menu (e.g. closing TopSearchBar dropdown). */
  onActionComplete?: () => void;
  /** Styling classes for the circular three-dots trigger button. */
  triggerClassName?: string;
  /** Icon size for MoreHorizontal (defaults to 16). */
  iconSize?: number;
  /** Optional aria-label override. */
  ariaLabel?: string;
  /** Optional title tooltip override. */
  title?: string;
}

interface PopoverCoords {
  top: number;
  left: number;
  ready: boolean;
}

interface TrackActionMenuPopoverProps {
  track: Track;
  anchorEl: HTMLElement | null;
  alwaysShowStats: boolean;
  preferredVertical: 'down' | 'up';
  onClose: () => void;
  onActionComplete?: () => void;
}

type MenuView = 'main' | 'playlists';
type PlaylistDestination = 'youtube' | 'local';

function TrackActionMenuPopover({
  track,
  anchorEl,
  alwaysShowStats,
  preferredVertical,
  onClose,
  onActionComplete,
}: TrackActionMenuPopoverProps) {
  const { t } = useI18n();
  const portalRef = useRef<HTMLDivElement>(null);
  const newNameInputRef = useRef<HTMLInputElement>(null);

  const currentTrackVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openArtist = usePlayerStore((s) => s.openArtist);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);

  const { data: authStatus } = useYouTubeAuthQuery();
  const signedIn = Boolean(authStatus?.signedIn);
  const isLocalTrack = track.videoId.startsWith('local:');
  const canUseYouTubeCloud = signedIn && !isLocalTrack;

  const { data: remoteLikedSongs = [] } = useLikedSongsQuery(signedIn);
  const { data: remotePlaylists = [], isLoading: loadingRemotePlaylists } =
    useUserPlaylistsQuery(canUseYouTubeCloud);
  const { data: localPlaylists = [], isLoading: loadingLocalPlaylists } = useLocalPlaylistsQuery();

  const toggleLikedMutation = useToggleLikedTrackMutation();
  const addToYouTubeMutation = useAddTrackToYouTubePlaylistMutation();
  const createYouTubeMutation = useCreateYouTubePlaylistMutation();
  const addToLocalMutation = useAddTrackToLocalPlaylistMutation();
  const createLocalMutation = useCreateLocalPlaylistMutation();

  const [view, setView] = useState<MenuView>('main');
  const [showNewForm, setShowNewForm] = useState(false);
  const [newTitle, setNewTitle] = useState('');
  const [destination, setDestination] = useState<PlaylistDestination>(
    canUseYouTubeCloud ? 'youtube' : 'local',
  );
  const [busyPlaylistId, setBusyPlaylistId] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [coords, setCoords] = useState<PopoverCoords>({ top: -9999, left: -9999, ready: false });

  useEffect(() => {
    if (!canUseYouTubeCloud && destination === 'youtube') {
      setDestination('local');
    }
  }, [canUseYouTubeCloud, destination]);

  useEffect(() => {
    if (showNewForm) {
      const id = window.requestAnimationFrame(() => {
        newNameInputRef.current?.focus();
      });
      return () => window.cancelAnimationFrame(id);
    }
  }, [showNewForm]);

  const userYouTubePlaylists = useMemo(
    () => remotePlaylists.filter((pl) => pl.id !== 'VLLM'),
    [remotePlaylists],
  );

  const isLiked = useMemo(
    () =>
      signedIn
        ? remoteLikedSongs.some((item) => item.videoId === track.videoId)
        : favoriteTracks.some((item) => item.videoId === track.videoId),
    [signedIn, remoteLikedSongs, favoriteTracks, track.videoId],
  );

  const firstNavigableArtist = useMemo(
    () => track.artists.find((a) => Boolean(a.browseId)) ?? null,
    [track.artists],
  );
  const hasNavigationGroup = Boolean(firstNavigableArtist || track.albumId);
  const showStats = alwaysShowStats || currentTrackVideoId === track.videoId;

  const updatePosition = useCallback(() => {
    const trigger = anchorEl;
    const menu = portalRef.current;
    if (!trigger || !menu) return;

    const triggerRect = trigger.getBoundingClientRect();
    const menuRect = menu.getBoundingClientRect();
    const menuWidth = menuRect.width || (view === 'playlists' ? 268 : 224);
    const menuHeight = menuRect.height || 260;

    // Horizontal: prefer aligning right edge with trigger; flip left if overflowing left edge.
    let left = triggerRect.right - menuWidth;
    if (left < VIEWPORT_PADDING) {
      left = triggerRect.left;
    }
    left = Math.max(
      VIEWPORT_PADDING,
      Math.min(left, window.innerWidth - menuWidth - VIEWPORT_PADDING),
    );

    // Vertical: open in preferred direction if enough room, otherwise flip to whichever side fits better.
    const spaceBelow = window.innerHeight - triggerRect.bottom - TRIGGER_GAP - VIEWPORT_PADDING;
    const spaceAbove = triggerRect.top - TRIGGER_GAP - VIEWPORT_PADDING;

    let openUp: boolean;
    if (preferredVertical === 'up') {
      openUp = spaceAbove >= menuHeight || spaceAbove >= spaceBelow;
    } else {
      openUp = !(spaceBelow >= menuHeight || spaceBelow >= spaceAbove);
    }

    let top = openUp
      ? triggerRect.top - menuHeight - TRIGGER_GAP
      : triggerRect.bottom + TRIGGER_GAP;

    top = Math.max(
      VIEWPORT_PADDING,
      Math.min(top, Math.max(VIEWPORT_PADDING, window.innerHeight - menuHeight - VIEWPORT_PADDING)),
    );

    setCoords({ top: Math.round(top), left: Math.round(left), ready: true });
  }, [anchorEl, preferredVertical, view]);

  useLayoutEffect(() => {
    updatePosition();
  }, [
    updatePosition,
    view,
    showNewForm,
    errorText,
    userYouTubePlaylists.length,
    localPlaylists.length,
  ]);

  useEffect(() => {
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (portalRef.current?.contains(target)) return;
      if (anchorEl?.contains(target)) return;
      onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        if (showNewForm) {
          setShowNewForm(false);
          setErrorText(null);
        } else if (view === 'playlists') {
          setView('main');
          setErrorText(null);
        } else {
          onClose();
        }
      }
    };
    const onResize = () => onClose();
    const onScroll = (e: Event) => {
      const target = e.target as Node | null;
      if (target && portalRef.current?.contains(target)) return;
      onClose();
    };

    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('resize', onResize);
    window.addEventListener('scroll', onScroll, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('resize', onResize);
      window.removeEventListener('scroll', onScroll, true);
    };
  }, [anchorEl, onClose, showNewForm, view]);

  const finishAction = () => {
    onClose();
    onActionComplete?.();
  };

  const handleToggleLike = () => {
    toggleLikedMutation.mutate({ track, nextLiked: !isLiked, signedIn });
    finishAction();
  };

  const handleAddToYouTubePlaylist = async (playlistId: string) => {
    if (busyPlaylistId) return;
    setErrorText(null);
    setBusyPlaylistId(playlistId);
    try {
      await addToYouTubeMutation.mutateAsync({ playlistId, videoId: track.videoId });
      finishAction();
    } catch (err) {
      setErrorText(extractErrorMessage(err));
      setBusyPlaylistId(null);
    }
  };

  const handleAddToLocalPlaylist = async (playlistId: string) => {
    if (busyPlaylistId) return;
    setErrorText(null);
    setBusyPlaylistId(playlistId);
    try {
      await addToLocalMutation.mutateAsync({ playlistId, track });
      finishAction();
    } catch (err) {
      setErrorText(extractErrorMessage(err));
      setBusyPlaylistId(null);
    }
  };

  const isCreating = createYouTubeMutation.isPending || createLocalMutation.isPending;

  const handleCreatePlaylist = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newTitle.trim();
    if (!trimmed || isCreating) return;
    setErrorText(null);
    try {
      const effectiveDest: PlaylistDestination =
        canUseYouTubeCloud && destination === 'youtube' ? 'youtube' : 'local';
      if (effectiveDest === 'youtube') {
        await createYouTubeMutation.mutateAsync({
          title: trimmed,
          description: '',
          privacyStatus: 'PRIVATE',
          videoIds: [track.videoId],
        });
      } else {
        await createLocalMutation.mutateAsync({
          title: trimmed,
          description: '',
          initialTracks: [track],
        });
      }
      finishAction();
    } catch (err) {
      setErrorText(extractErrorMessage(err));
    }
  };

  const hasAnyPlaylist =
    (canUseYouTubeCloud && userYouTubePlaylists.length > 0) || localPlaylists.length > 0;
  const loadingPlaylists =
    (canUseYouTubeCloud && loadingRemotePlaylists) || loadingLocalPlaylists;

  return createPortal(
    <div
      ref={portalRef}
      role="menu"
      data-track-action-menu="true"
      onClick={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onPointerDown={(e) => e.stopPropagation()}
      style={{
        top: `${coords.top}px`,
        left: `${coords.left}px`,
        opacity: coords.ready ? 1 : 0,
      }}
      className={`glass-pill animate-menu-in fixed z-[80] rounded-[14px] p-1.5 text-[13px] text-[var(--systemPrimary)] shadow-[0_14px_40px_rgba(0,0,0,0.48)] ${
        view === 'playlists' ? 'w-[268px]' : 'w-[224px]'
      }`}
    >
      {view === 'main' ? (
        <>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              void queueNext(track);
              finishAction();
            }}
            className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <ListStart className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
            <span className="truncate">{t('playerPlayNext')}</span>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              void queueEnd(track);
              finishAction();
            }}
            className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <ListEnd className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
            <span className="truncate">{t('playerAddToQueue')}</span>
          </button>

          <div className="my-1 border-t border-[var(--labelDivider)]" />

          {firstNavigableArtist?.browseId && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                openArtist(firstNavigableArtist.browseId!, {
                  name: firstNavigableArtist.name,
                });
                finishAction();
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <User className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerGoToArtist')}</span>
            </button>
          )}

          {track.albumId && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                openAlbum(track.albumId!, {
                  title: track.albumName ?? undefined,
                  thumbnailUrl: track.thumbnailUrl,
                });
                finishAction();
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <Disc3 className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerGoToAlbum')}</span>
            </button>
          )}

          {hasNavigationGroup && (
            <div className="my-1 border-t border-[var(--labelDivider)]" />
          )}

          <button
            type="button"
            role="menuitem"
            onClick={handleToggleLike}
            className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <Heart
              className={`h-4 w-4 shrink-0 ${
                isLiked
                  ? 'fill-[var(--keyColor)] text-[var(--keyColor)]'
                  : 'text-[var(--systemSecondary)]'
              }`}
            />
            <span className="truncate">
              {isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}
            </span>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setErrorText(null);
              setDestination(canUseYouTubeCloud ? 'youtube' : 'local');
              setView('playlists');
            }}
            className="flex w-full items-center justify-between gap-2 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <span className="flex min-w-0 items-center gap-2.5">
              <ListPlus className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerAddToPlaylist')}</span>
            </span>
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--systemTertiary)]" />
          </button>

          {showStats && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setStatsOpen(true);
                finishAction();
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <Activity className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerStatsForNerds')}</span>
            </button>
          )}
        </>
      ) : (
        /* In-place Add to Playlist Submenu */
        <div className="flex flex-col">
          <div className="flex items-center gap-1.5 px-1 pb-1.5">
            <button
              type="button"
              onClick={() => {
                setView('main');
                setShowNewForm(false);
                setErrorText(null);
              }}
              className="inline-flex items-center gap-0.5 rounded-[7px] px-1.5 py-1 text-[12px] font-medium text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
              <span>{t('commonBack')}</span>
            </button>
            <span className="min-w-0 flex-1 truncate text-right pr-1 text-[12px] font-semibold text-[var(--systemPrimary)]">
              {t('playerAddToPlaylist')}
            </span>
          </div>

          <div className="mb-1 border-t border-[var(--labelDivider)]" />

          {/* + New Playlist trigger / inline form */}
          {!showNewForm ? (
            <button
              type="button"
              onClick={() => {
                setErrorText(null);
                setShowNewForm(true);
              }}
              className="flex w-full items-center gap-2 rounded-[9px] px-2.5 py-2 text-left font-medium text-[var(--keyColor)] transition-colors hover:bg-white/10"
            >
              <Plus className="h-4 w-4 shrink-0" />
              <span className="truncate">{t('playlistNewPlaylist')}</span>
            </button>
          ) : (
            <form
              onSubmit={handleCreatePlaylist}
              className="mb-1 space-y-2 rounded-[10px] border border-[var(--labelDivider)] bg-black/20 p-2"
            >
              <input
                ref={newNameInputRef}
                type="text"
                value={newTitle}
                onChange={(e) => setNewTitle(e.target.value)}
                placeholder={t('playlistNamePlaceholder')}
                disabled={isCreating}
                className="h-8 w-full rounded-[7px] border border-[var(--labelDivider)] bg-black/25 px-2.5 text-[12.5px] text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)]"
              />

              {canUseYouTubeCloud ? (
                <div className="grid grid-cols-2 gap-1 rounded-[8px] bg-black/25 p-0.5 text-[11px]">
                  <button
                    type="button"
                    disabled={isCreating}
                    onClick={() => setDestination('youtube')}
                    className={`flex items-center justify-center gap-1 rounded-[6px] px-1.5 py-1 font-medium transition-colors ${
                      destination === 'youtube'
                        ? 'bg-[var(--keyColor)] text-white'
                        : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    <Cloud className="h-3 w-3 shrink-0" />
                    <span className="truncate">{t('playlistDestYoutube')}</span>
                  </button>
                  <button
                    type="button"
                    disabled={isCreating}
                    onClick={() => setDestination('local')}
                    className={`flex items-center justify-center gap-1 rounded-[6px] px-1.5 py-1 font-medium transition-colors ${
                      destination === 'local'
                        ? 'bg-[var(--keyColor)] text-white'
                        : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    <HardDrive className="h-3 w-3 shrink-0" />
                    <span className="truncate">{t('playlistDestLocalShort')}</span>
                  </button>
                </div>
              ) : (
                <div className="flex items-center gap-1.5 px-0.5 text-[11px] text-[var(--systemSecondary)]">
                  <HardDrive className="h-3 w-3 shrink-0 text-[var(--systemTertiary)]" />
                  <span>{t('playlistDestLocal')}</span>
                </div>
              )}

              <div className="flex items-center justify-end gap-1.5">
                <button
                  type="button"
                  disabled={isCreating}
                  onClick={() => {
                    setShowNewForm(false);
                    setNewTitle('');
                    setErrorText(null);
                  }}
                  className="rounded-[7px] px-2.5 py-1 text-[11.5px] font-medium text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
                >
                  {t('commonCancel')}
                </button>
                <button
                  type="submit"
                  disabled={!newTitle.trim() || isCreating}
                  className="inline-flex items-center gap-1 rounded-[7px] bg-[var(--keyColor)] px-2.5 py-1 text-[11.5px] font-semibold text-white transition-opacity hover:opacity-90 disabled:opacity-45"
                >
                  {isCreating && <Loader2 className="h-3 w-3 animate-spin" />}
                  <span>{isCreating ? t('playlistCreating') : t('playlistCreateBtn')}</span>
                </button>
              </div>
            </form>
          )}

          {errorText && (
            <div className="mx-1 mb-1 rounded-[8px] border border-[#ff6961]/35 bg-[#ff6961]/15 px-2 py-1.5 text-[11.5px] leading-snug text-[#ff8a80]">
              {errorText}
            </div>
          )}

          <div className="my-1 border-t border-[var(--labelDivider)]" />

          {/* Scrollable list of existing playlists */}
          <div className="max-h-60 overflow-y-auto pr-0.5">
            {loadingPlaylists && !hasAnyPlaylist ? (
              <div className="flex items-center justify-center gap-2 py-5 text-[12px] text-[var(--systemSecondary)]">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                <span>{t('commonLoading')}</span>
              </div>
            ) : !hasAnyPlaylist ? (
              <div className="px-2.5 py-4 text-center text-[12px] text-[var(--systemSecondary)]">
                {t('playlistNoneYet')}
              </div>
            ) : (
              <div className="space-y-0.5">
                {canUseYouTubeCloud &&
                  userYouTubePlaylists.map((pl) => {
                    const isBusy = busyPlaylistId === pl.id;
                    return (
                      <button
                        key={`yt-${pl.id}`}
                        type="button"
                        role="menuitem"
                        disabled={Boolean(busyPlaylistId)}
                        onClick={() => void handleAddToYouTubePlaylist(pl.id)}
                        className="flex w-full items-center gap-2 rounded-[9px] px-2 py-1.5 text-left transition-colors hover:bg-white/10 disabled:opacity-55"
                      >
                        <div className="relative size-6 shrink-0 overflow-hidden rounded-[5px] bg-[var(--genericJoeColor)]">
                          {pl.thumbnailUrl ? (
                            <img
                              src={sizedArtwork(pl.thumbnailUrl, 48) ?? pl.thumbnailUrl}
                              alt=""
                              referrerPolicy="no-referrer"
                              className="size-full object-cover"
                            />
                          ) : (
                            <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                              <ListMusic size={12} />
                            </div>
                          )}
                        </div>
                        <span className="min-w-0 flex-1 truncate text-[12.5px] text-[var(--systemPrimary)]">
                          {pl.title}
                        </span>
                        {isBusy ? (
                          <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--keyColor)]" />
                        ) : (
                          <span
                            title={t('playlistDestYoutube')}
                            className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-white/8 px-1.5 py-0.5 text-[9.5px] font-medium text-[var(--systemSecondary)]"
                          >
                            <Cloud className="h-2.5 w-2.5" />
                            <span>YT</span>
                          </span>
                        )}
                      </button>
                    );
                  })}

                {localPlaylists.map((pl) => {
                  const isBusy = busyPlaylistId === pl.id;
                  return (
                    <button
                      key={`local-${pl.id}`}
                      type="button"
                      role="menuitem"
                      disabled={Boolean(busyPlaylistId)}
                      onClick={() => void handleAddToLocalPlaylist(pl.id)}
                      className="flex w-full items-center gap-2 rounded-[9px] px-2 py-1.5 text-left transition-colors hover:bg-white/10 disabled:opacity-55"
                    >
                      <div className="relative size-6 shrink-0 overflow-hidden rounded-[5px] bg-[var(--genericJoeColor)]">
                        {pl.thumbnailUrl ? (
                          <img
                            src={sizedArtwork(pl.thumbnailUrl, 48) ?? pl.thumbnailUrl}
                            alt=""
                            referrerPolicy="no-referrer"
                            className="size-full object-cover"
                          />
                        ) : (
                          <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                            <ListMusic size={12} />
                          </div>
                        )}
                      </div>
                      <span className="min-w-0 flex-1 truncate text-[12.5px] text-[var(--systemPrimary)]">
                        {pl.title}
                      </span>
                      {isBusy ? (
                        <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--keyColor)]" />
                      ) : (
                        <span
                          title={t('playlistDestLocal')}
                          className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-white/8 px-1.5 py-0.5 text-[9.5px] font-medium text-[var(--systemSecondary)]"
                        >
                          <HardDrive className="h-2.5 w-2.5" />
                          <span>{t('playlistDestLocalShort')}</span>
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      )}
    </div>,
    document.body,
  );
}

export function TrackActionMenu({
  track,
  alwaysShowStats = false,
  preferredVertical = 'down',
  open: controlledOpen,
  onOpenChange,
  onActionComplete,
  triggerClassName = 'grid size-7 place-items-center rounded-full text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]',
  iconSize = 16,
  ariaLabel,
  title,
}: TrackActionMenuProps) {
  const { t } = useI18n();
  const instanceId = useId();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const [uncontrolledOpen, setUncontrolledOpen] = useState(false);

  const isControlled = controlledOpen !== undefined;
  const isOpen = isControlled ? controlledOpen : uncontrolledOpen;

  const setOpen = useCallback(
    (next: boolean) => {
      if (!isControlled) {
        setUncontrolledOpen(next);
      }
      onOpenChange?.(next);
    },
    [isControlled, onOpenChange],
  );

  // Ensure only one track action menu is open at a time across the entire window.
  useEffect(() => {
    if (!isOpen) return;
    const onOtherMenuOpen = (e: Event) => {
      const detail = (e as CustomEvent<string>).detail;
      if (detail !== instanceId) {
        setOpen(false);
      }
    };
    window.addEventListener(MENU_OPEN_EVENT, onOtherMenuOpen);
    return () => window.removeEventListener(MENU_OPEN_EVENT, onOtherMenuOpen);
  }, [instanceId, isOpen, setOpen]);

  const handleClick = (e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    const next = !isOpen;
    if (next) {
      window.dispatchEvent(new CustomEvent(MENU_OPEN_EVENT, { detail: instanceId }));
    }
    setOpen(next);
  };

  const handlePointerDown = (e: ReactPointerEvent<HTMLButtonElement>) => {
    e.stopPropagation();
  };

  const label = ariaLabel ?? `${t('playerMoreActions')} — ${track.title}`;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        onPointerDown={handlePointerDown}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={handleClick}
        aria-label={label}
        title={title ?? t('playerMoreActions')}
        aria-haspopup="menu"
        aria-expanded={isOpen}
        data-menu-open={isOpen || undefined}
        className={triggerClassName}
      >
        <MoreHorizontal size={iconSize} />
      </button>

      {isOpen && (
        <TrackActionMenuPopover
          track={track}
          anchorEl={triggerRef.current}
          alwaysShowStats={alwaysShowStats}
          preferredVertical={preferredVertical}
          onClose={() => setOpen(false)}
          onActionComplete={onActionComplete}
        />
      )}
    </>
  );
}
</file>

<file path="ui/src/hooks/useProgressRefs.ts">
import { useEffect, useRef } from 'react';
import { formatTimeMs } from '@/lib/tauri';
import {
  getLiveDurationMs,
  getLivePositionMs,
  subscribePlaybackClock,
} from '@/stores/usePlayerStore';

/**
 * Drives a progress bar (`scaleX`) and elapsed/remaining time labels directly via
 * DOM refs without calling React `setState` per frame.
 * - Bar transform updates smoothly via rAF only while `playing && enabled && !document.hidden`.
 * - Time strings update only when `Math.floor(ms / 1000)` changes.
 * - Immediately syncs on discrete clock events (seek, track change, pause, scrub).
 */
export function useProgressRefs({
  playing,
  enabled = true,
  fallbackDurationMs = 0,
}: {
  playing: boolean;
  enabled?: boolean;
  fallbackDurationMs?: number;
}) {
  const barRef = useRef<HTMLDivElement>(null);
  const elapsedRef = useRef<HTMLSpanElement>(null);
  const remainingRef = useRef<HTMLSpanElement>(null);
  const lastElapsedSecRef = useRef<number>(-1);
  const lastRemainingSecRef = useRef<number>(-1);

  useEffect(() => {
    lastElapsedSecRef.current = -1;
    lastRemainingSecRef.current = -1;

    const paint = (nowMs?: number) => {
      const posMs = getLivePositionMs(nowMs);
      const durMs = getLiveDurationMs() || fallbackDurationMs;
      const ratio = durMs > 0 ? Math.min(1, Math.max(0, posMs / durMs)) : 0;

      if (barRef.current) {
        barRef.current.style.transform = `scaleX(${ratio})`;
      }

      const elapsedSec = Math.floor(posMs / 1000);
      if (elapsedRef.current && elapsedSec !== lastElapsedSecRef.current) {
        lastElapsedSecRef.current = elapsedSec;
        elapsedRef.current.textContent = formatTimeMs(elapsedSec * 1000);
      }

      const remMs = Math.max(0, durMs - posMs);
      const remSec = Math.floor(remMs / 1000);
      if (remainingRef.current && remSec !== lastRemainingSecRef.current) {
        lastRemainingSecRef.current = remSec;
        remainingRef.current.textContent = `-${formatTimeMs(remSec * 1000)}`;
      }
    };

    paint();

    const unsubscribe = subscribePlaybackClock(() => paint());

    let rafId = 0;
    const stopLoop = () => {
      if (rafId) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };

    const startLoop = () => {
      if (rafId || !playing || !enabled || document.hidden) return;
      const step = (now: number) => {
        if (document.hidden) {
          rafId = 0;
          return;
        }
        paint(now);
        rafId = window.requestAnimationFrame(step);
      };
      rafId = window.requestAnimationFrame(step);
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        stopLoop();
      } else {
        paint();
        startLoop();
      }
    };

    document.addEventListener('visibilitychange', onVisibilityChange);
    startLoop();

    return () => {
      stopLoop();
      unsubscribe();
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [playing, enabled, fallbackDurationMs]);

  return { barRef, elapsedRef, remainingRef };
}
</file>

<file path="ui/src/lib/artwork.ts">
/**
 * Standard square sizes cached by YouTube Music's `googleusercontent.com` CDN.
 * Snapping to these sizes avoids HTTP 429 throttling on uncached custom dimensions.
 */
const SQUARE_SIZES = [60, 120, 226, 544, 1200];
export const HIGHEST_SQUARE_SIZE = 1200;

const RESIZABLE_CDN = /googleusercontent\.com|ggpht\.com/;

/** Rewrites a Google CDN thumbnail URL to an exact square pixel size. */
export function artworkAtPixels(url: string, px: number): string {
  if (!RESIZABLE_CDN.test(url)) return url;
  return `${url.replace(/=[^/=]*$/, '')}=w${px}-h${px}-l90-rj`;
}

/** Picks the smallest standard cached YouTube Music CDN size >= cssPx * devicePixelRatio. */
export function sizedArtwork(url: string | null | undefined, cssPx: number): string | null {
  if (!url) return null;
  if (!RESIZABLE_CDN.test(url)) return url;
  const dpr = Math.min(typeof window === 'undefined' ? 2 : window.devicePixelRatio || 1, 3);
  const needed = cssPx * dpr;
  const size = SQUARE_SIZES.find((s) => s >= needed) ?? HIGHEST_SQUARE_SIZE;
  return artworkAtPixels(url, size);
}

/** Requests the crisp 1200x1200 variant for Full-Screen Now Playing. */
export function highestArtwork(url: string | null | undefined): string | null {
  if (!url) return null;
  return artworkAtPixels(url, HIGHEST_SQUARE_SIZE);
}
</file>

<file path="ui/src/vite-env.d.ts">
/// <reference types="vite/client" />
</file>

<file path="ui/tsconfig.node.json">
{
  "compilerOptions": {
    "target": "ES2022",
    "lib": ["ES2023"],
    "module": "ESNext",
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowSyntheticDefaultImports": true,
    "strict": true,
    "noEmit": true
  },
  "include": ["vite.config.ts"]
}
</file>

<file path="ui/src/components/NewView.tsx">
import { RefreshCw } from 'lucide-react';
import { CatalogShelfView } from '@/components/CatalogShelfView';
import { useExploreFeedQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';

/**
 * New / Explore view ported from upstream NewPage.tsx, backed by InnerTube
 * `FEmusic_explore` (New albums & singles, Trending, Charts).
 */
export function NewView() {
  const { t } = useI18n();
  const { data: shelves = [], isLoading, isError, error, refetch, isFetching } =
    useExploreFeedQuery();

  return (
    <div>
      <div className="mx-[var(--body-gutter)] flex items-center justify-between pt-4">
        <h1 className="type-header-emphasized text-[var(--systemPrimary)]">{t('newTitle')}</h1>
        <button
          type="button"
          onClick={() => refetch()}
          disabled={isFetching}
          className="inline-flex items-center gap-1.5 rounded-full bg-[var(--systemQuinary)] px-3 py-1.5 type-callout-emphasized text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)] hover:text-[var(--systemPrimary)] disabled:opacity-50"
        >
          <RefreshCw size={13} className={isFetching ? 'animate-spin' : ''} />
          <span>{t('commonRefresh')}</span>
        </button>
      </div>

      {isLoading ? (
        <div className="space-y-9 pt-9">
          {[0, 1].map((row) => (
            <div key={row} className="space-y-3.5 px-[var(--body-gutter)]">
              <div className="h-[22px] w-48 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
              <div className="grid grid-cols-4 gap-5 lg:grid-cols-5 xl:grid-cols-6">
                {Array.from({ length: 6 }).map((_, card) => (
                  <div key={card} className="space-y-2">
                    <div className="aspect-square w-full animate-pulse rounded-[7px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-3/4 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-1/2 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      ) : isError ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('newUnableToLoad')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : t('commonCheckConnection')}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            {t('commonTryAgain')}
          </button>
        </div>
      ) : shelves.length === 0 ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-8 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('newEmptyTitle')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {t('newEmptyDesc')}
          </p>
        </div>
      ) : (
        <div>
          {shelves.map((shelf, idx) => (
            <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}
        </div>
      )}
    </div>
  );
}
</file>

<file path="ui/src/components/PlaylistView.tsx">
import { ChevronLeft, ListMusic, RefreshCw } from 'lucide-react';
import { PlaylistTrackRows } from '@/components/LibraryView';
import { usePlaylistTracksQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { extractErrorMessage } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface PlaylistViewProps {
  browseId: string;
  initialTitle?: string;
  initialThumbnail?: string | null;
}

export function PlaylistView({
  browseId,
  initialTitle,
  initialThumbnail,
}: PlaylistViewProps) {
  const { t } = useI18n();
  const goBackDetail = usePlayerStore((s) => s.goBackDetail);
  const { data: tracks = [], isLoading, isError, error, refetch } = usePlaylistTracksQuery(browseId);

  const title = initialTitle || t('commonPlaylist');
  const coverUrl = initialThumbnail || tracks[0]?.thumbnailUrl || null;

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
        <span className="type-callout-emphasized text-[var(--systemSecondary)]">
          {t('commonPlaylist')}
        </span>
      </div>

      <div className="mx-[var(--body-gutter)] mt-5 flex flex-col gap-6 sm:flex-row sm:items-end">
        <div className="artwork-stroke relative size-44 shrink-0 overflow-hidden rounded-[var(--radius-artwork-large)] bg-[var(--genericJoeColor)] shadow-[0_12px_32px_rgba(0,0,0,0.3)]">
          {coverUrl ? (
            <img
              src={sizedArtwork(coverUrl, 480) ?? coverUrl}
              alt={title}
              referrerPolicy="no-referrer"
              className="size-full object-cover"
            />
          ) : (
            <div className="grid size-full place-items-center bg-[linear-gradient(145deg,#fa233b,#8b1130)] text-white">
              <ListMusic size={56} />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1 space-y-1.5">
          <h1 className="truncate type-header-emphasized text-[var(--systemPrimary)]">{title}</h1>
          <p className="type-body text-[var(--systemSecondary)]">
            {isLoading && tracks.length === 0
              ? t('playlistLoadingTracks')
              : t('librarySongCount', { count: tracks.length })}
          </p>
        </div>
      </div>

      {isLoading && tracks.length === 0 ? (
        <div className="mx-[var(--body-gutter)] mt-8 space-y-2.5">
          {Array.from({ length: 8 }).map((_, idx) => (
            <div
              key={idx}
              className="h-[54px] w-full animate-pulse rounded-[10px] bg-[var(--skeleton-fill)]"
            />
          ))}
        </div>
      ) : isError ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('playlistUnableToLoad', { title })}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {extractErrorMessage(error)}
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
      ) : tracks.length > 0 ? (
        <PlaylistTrackRows tracks={tracks} sourceTitle={title} />
      ) : (
        <div className="mx-[var(--body-gutter)] mt-8 flex flex-col items-center justify-center rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-6 py-16 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('playlistEmptyTitle')}
          </div>
          <p className="mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
            {t('playlistEmptyDesc')}
          </p>
        </div>
      )}
    </div>
  );
}
</file>

<file path="ui/src/stores/useUpdaterStore.ts">
import { create } from 'zustand';
import {
  checkForUpdate,
  downloadAndInstallUpdate,
  listenUpdaterProgress,
  type UpdateCheckResult,
  type UpdateProgressPayload,
} from '@/lib/tauri';

export type UpdaterStatus =
  | 'idle'
  | 'checking'
  | 'available'
  | 'downloading'
  | 'verifying'
  | 'installing'
  | 'upToDate'
  | 'error';

interface UpdaterState {
  status: UpdaterStatus;
  updateInfo: UpdateCheckResult | null;
  progress: UpdateProgressPayload | null;
  error: string | null;
  check: (silent?: boolean) => Promise<void>;
  installUpdate: () => Promise<void>;
}

function errorMessage(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e && typeof e === 'object' && 'message' in e) return String((e as { message: unknown }).message);
  return 'Unknown error';
}

export const useUpdaterStore = create<UpdaterState>((set, get) => ({
  status: 'idle',
  updateInfo: null,
  progress: null,
  error: null,

  check: async (silent = false) => {
    const { status } = get();
    if (status === 'checking' || status === 'downloading' || status === 'verifying' || status === 'installing') {
      return;
    }
    set({ status: 'checking', error: null });
    try {
      const info = await checkForUpdate();
      set({ updateInfo: info, status: info.updateAvailable ? 'available' : 'upToDate' });
    } catch (e) {
      if (silent) {
        set({ status: 'idle', error: null });
      } else {
        set({ status: 'error', error: errorMessage(e) });
      }
    }
  },

  installUpdate: async () => {
    const { updateInfo, status } = get();
    if (status === 'downloading' || status === 'verifying' || status === 'installing') return;
    if (!updateInfo?.installerUrl || !updateInfo.installerName) {
      set({ status: 'error', error: 'NO_INSTALLER' });
      return;
    }
    set({ status: 'downloading', error: null, progress: null });
    const unlisten = await listenUpdaterProgress((p) => {
      set({ progress: p, status: p.phase });
    });
    try {
      await downloadAndInstallUpdate();
    } catch (e) {
      set({ status: 'available', progress: null, error: errorMessage(e) });
    } finally {
      unlisten();
    }
  },
}));
</file>

<file path="ui/src/main.tsx">
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import '@fontsource-variable/dm-sans';
import { App } from '@/App';
import '@/styles/global.css';

const queryClient = new QueryClient();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
);
</file>

<file path="ui/tsconfig.json">
{
  "compilerOptions": {
    "target": "ES2022",
    "useDefineForClassFields": true,
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "module": "ESNext",
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "resolveJsonModule": true,
    "isolatedModules": true,
    "noEmit": true,
    "jsx": "react-jsx",
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true,
    "paths": {
      "@/*": ["./src/*"]
    }
  },
  "include": ["src"]
}
</file>

<file path="ui/src/components/AddonManagerModal.tsx">
import { useState } from 'react';
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Download,
  Loader2,
  Plus,
  Puzzle,
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import { useAddonMutations, useAddonsQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import {
  extractErrorMessage,
  parseAddonQualityOptions,
  type AddonConfig,
} from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

export function AddonManagerModal() {
  const { t } = useI18n();
  const open = usePlayerStore((s) => s.addonModalOpen);
  const setOpen = usePlayerStore((s) => s.setAddonModalOpen);

  const { data: addons = [], isLoading } = useAddonsQuery();
  const { install, toggle, reorder, remove, setQuality } = useAddonMutations();

  const [manifestUrl, setManifestUrl] = useState('');
  const [installError, setInstallError] = useState<string | null>(null);
  const [confirmRemoveId, setConfirmRemoveId] = useState<string | null>(null);

  if (!open) return null;

  const handleInstall = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = manifestUrl.trim();
    if (!trimmed) return;
    setInstallError(null);

    const normalizedCandidate = trimmed.replace(/\/+$/, '').replace(/\/[^/]+\.json$/i, '');
    if (addons.some((a) => a.baseUrl === normalizedCandidate)) {
      setInstallError(t('addonAlreadyInstalled'));
      return;
    }

    try {
      await install.mutateAsync(trimmed);
      setManifestUrl('');
    } catch (err) {
      setInstallError(extractErrorMessage(err));
    }
  };

  const handleMove = (index: number, direction: -1 | 1) => {
    const target = index + direction;
    if (target < 0 || target >= addons.length) return;
    const ids = addons.map((a) => a.id);
    const [moved] = ids.splice(index, 1);
    ids.splice(target, 0, moved);
    reorder.mutate(ids);
  };

  const handleConfirmRemove = async (addonId: string) => {
    await remove.mutateAsync(addonId);
    setConfirmRemoveId(null);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--modalScrimColor)] p-4"
      onClick={() => setOpen(false)}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="External Add-on Manager"
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass flex max-h-[82vh] w-full max-w-[640px] flex-col overflow-hidden rounded-[14px] text-[var(--systemPrimary)]"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-[var(--labelDivider)] px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-[9px] bg-[var(--keyColor)]/15 text-[var(--keyColor)]">
              <Puzzle className="h-4 w-4" />
            </div>
            <div>
              <h2 className="text-[16px] leading-[20px] font-bold">{t('addonManagerTitle')}</h2>
              <p className="text-[12px] text-[var(--systemSecondary)]">
                {t('addonManagerSubtitle')}
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={() => setOpen(false)}
            aria-label={t('addonManagerClose')}
            className="rounded-full p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Paste manifest.json URL Bar */}
        <form onSubmit={handleInstall} className="border-b border-[var(--labelDivider)] px-5 py-4">
          <label
            htmlFor="addon-manifest-url"
            className="block text-[11px] font-semibold tracking-wider text-[var(--systemTertiary)] uppercase"
          >
            {t('addonInstallLabel')}
          </label>
          <div className="mt-2 flex gap-2">
            <input
              id="addon-manifest-url"
              type="url"
              value={manifestUrl}
              onChange={(e) => {
                setManifestUrl(e.target.value);
                if (installError) setInstallError(null);
              }}
              placeholder="https://addon-host.example/manifest.json"
              className="h-9 flex-1 rounded-full border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3.5 text-[13px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none"
            />
            <button
              type="submit"
              disabled={install.isPending || !manifestUrl.trim()}
              className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full bg-[var(--keyColorBG)] px-4 text-[13px] font-semibold text-white transition-transform active:scale-95 disabled:opacity-50"
            >
              {install.isPending ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Plus className="h-4 w-4" />
              )}
              <span>{t('addonInstallBtn')}</span>
            </button>
          </div>
          {installError && (
            <div className="mt-2 flex items-center gap-1.5 text-[12px] text-[var(--systemRed)]">
              <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
              <span>{installError}</span>
            </div>
          )}
        </form>

        {/* Installed Add-ons List */}
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          {isLoading ? (
            <div className="py-10 text-center text-[13px] text-[var(--systemSecondary)]">
              {t('addonLoading')}
            </div>
          ) : addons.length === 0 ? (
            <div className="rounded-[12px] border border-dashed border-[var(--labelDivider)] py-10 text-center">
              <Puzzle className="mx-auto mb-2.5 h-7 w-7 text-[var(--systemTertiary)]" />
              <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                {t('addonEmptyTitle')}
              </div>
              <p className="mx-auto mt-1 max-w-sm text-[12px] text-[var(--systemSecondary)]">
                {t('addonEmptyDesc')}
              </p>
            </div>
          ) : (
            <div className="space-y-3">
              {addons.map((addon: AddonConfig, idx: number) => {
                const qualityOptions = parseAddonQualityOptions(addon.qualityOptionsJson);
                const statusColor = !addon.enabled
                  ? 'bg-[var(--systemTertiary)]'
                  : addon.capabilities.bitchordAuth
                    ? 'bg-[var(--systemRed)]'
                    : 'bg-[var(--systemGreen)]';
                const isConfirming = confirmRemoveId === addon.id;

                return (
                  <div
                    key={addon.id}
                    className="rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-3.5"
                  >
                    <div className="flex items-start justify-between gap-3">
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span
                            className={`h-2 w-2 shrink-0 rounded-full ${statusColor}`}
                            title={addon.enabled ? t('addonActiveHealthy') : t('addonDisabled')}
                          />
                          <span className="truncate text-[14px] font-bold text-[var(--systemPrimary)]">
                            {addon.name}
                          </span>
                          {addon.version && (
                            <span className="tabular-nums rounded bg-[var(--systemQuaternary)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--systemSecondary)]">
                              v{addon.version}
                            </span>
                          )}
                        </div>

                        <div className="mt-0.5 truncate text-[11px] text-[var(--systemTertiary)]">
                          {addon.baseUrl}
                        </div>

                        {addon.description && (
                          <p className="mt-1.5 text-[12px] leading-[16px] text-[var(--systemSecondary)]">
                            {addon.description}
                          </p>
                        )}

                        {/* Capability Badges */}
                        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                          {addon.capabilities.checkValidLossless && (
                            <span className="inline-flex items-center gap-1 rounded-full bg-[var(--keyColor)]/15 px-2 py-0.5 text-[10px] font-semibold text-[var(--keyColor)]">
                              <Sparkles className="h-3 w-3" />
                              <span>{t('addonLosslessVerified')}</span>
                            </span>
                          )}
                          {addon.capabilities.allowDownloads && (
                            <span className="inline-flex items-center gap-1 rounded-full bg-[var(--systemBlue)]/15 px-2 py-0.5 text-[10px] font-semibold text-[var(--systemBlue)]">
                              <Download className="h-3 w-3" />
                              <span>{t('addonDownloads')}</span>
                            </span>
                          )}
                          {addon.capabilities.bitchordAuth && (
                            <span className="inline-flex items-center gap-1 rounded-full bg-[var(--systemRed)]/15 px-2 py-0.5 text-[10px] font-semibold text-[var(--systemRed)]">
                              <ShieldCheck className="h-3 w-3" />
                              <span>{t('addonAuthRequired')}</span>
                            </span>
                          )}
                        </div>
                      </div>

                      {/* Controls: Priority ↑/↓, Toggle, Remove */}
                      <div className="flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          onClick={() => handleMove(idx, -1)}
                          disabled={idx === 0 || reorder.isPending}
                          title={t('addonMoveUp')}
                          aria-label={`${t('addonMoveUp')} ${addon.name}`}
                          className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)] disabled:opacity-30"
                        >
                          <ArrowUp className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => handleMove(idx, 1)}
                          disabled={idx === addons.length - 1 || reorder.isPending}
                          title={t('addonMoveDown')}
                          aria-label={`${t('addonMoveDown')} ${addon.name}`}
                          className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)] disabled:opacity-30"
                        >
                          <ArrowDown className="h-3.5 w-3.5" />
                        </button>

                        {/* Enable/Disable Switch */}
                        <button
                          type="button"
                          role="switch"
                          aria-checked={addon.enabled}
                          aria-label={`Toggle ${addon.name}`}
                          onClick={() =>
                            toggle.mutate({ addonId: addon.id, enabled: !addon.enabled })
                          }
                          className={`relative mx-1 inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
                            addon.enabled ? 'bg-[var(--systemGreen)]' : 'bg-[var(--systemQuaternary)]'
                          }`}
                        >
                          <span
                            className={`inline-block h-4 w-4 rounded-full bg-white shadow transition-transform ${
                              addon.enabled ? 'translate-x-[18px]' : 'translate-x-[2px]'
                            }`}
                          />
                        </button>

                        <button
                          type="button"
                          onClick={() =>
                            setConfirmRemoveId(isConfirming ? null : addon.id)
                          }
                          aria-label={`Remove ${addon.name}`}
                          className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-[var(--systemRed)]/15 hover:text-[var(--systemRed)]"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>

                    {/* Quality Dropdown from manifest.settings */}
                    {qualityOptions.length >= 2 && (
                      <div className="mt-3 flex items-center justify-between border-t border-[var(--labelDivider)] pt-2.5">
                        <span className="text-[11px] font-semibold text-[var(--systemSecondary)]">
                          {t('addonPreferredQuality')}
                        </span>
                        <select
                          value={addon.pickedQuality ?? qualityOptions[0].value}
                          onChange={(e) =>
                            setQuality.mutate({
                              addonId: addon.id,
                              quality: e.target.value,
                            })
                          }
                          aria-label={`Quality for ${addon.name}`}
                          className="rounded-md border border-[var(--labelDivider)] bg-[var(--systemStandardThickMaterialSover)] px-2.5 py-1 text-[12px] font-medium text-[var(--systemPrimary)] focus:border-[var(--keyColor)] focus:outline-none"
                        >
                          {qualityOptions.map((opt) => (
                            <option key={opt.value} value={opt.value} className="bg-[#1c1c1e] text-white">
                              {opt.label}
                            </option>
                          ))}
                        </select>
                      </div>
                    )}

                    {/* Remove Confirmation */}
                    {isConfirming && (
                      <div className="mt-3 flex items-center justify-between rounded-[8px] border border-[var(--systemRed)]/35 bg-[var(--systemRed)]/10 px-3 py-2 text-[12px]">
                        <span>{t('addonConfirmRemove', { name: addon.name })}</span>
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => setConfirmRemoveId(null)}
                            className="rounded-full px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]"
                          >
                            {t('commonCancel')}
                          </button>
                          <button
                            type="button"
                            onClick={() => handleConfirmRemove(addon.id)}
                            className="rounded-full bg-[var(--systemRed)] px-3 py-1 text-[11px] font-semibold text-white"
                          >
                            {t('commonRemove')}
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
</file>

<file path="ui/src/components/ArtistView.tsx">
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
</file>

<file path="ui/src/components/BrowseCategoryView.tsx">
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
</file>

<file path="ui/src/components/ListenTogetherModal.tsx">
import { useState } from 'react';
import { Check, ChevronDown, Copy, Loader2, LogOut, Users, X } from 'lucide-react';
import {
  useListenTogetherMutations,
  useListenTogetherRelayConfigQuery,
  useListenTogetherState,
} from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import { extractErrorMessage } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const ROOM_CODE_RE = /^(?:BC-?)?[A-Z0-9]{4}$/;

function normalizeCode(input: string): string {
  return input.toUpperCase().replace(/[^A-Z0-9]/g, '');
}

/** Shared Listen Together controls used by the Settings card and the quick-access modal. */
export function ListenTogetherPanel() {
  const { t } = useI18n();
  const { data: state } = useListenTogetherState();
  const { data: relay } = useListenTogetherRelayConfigQuery();
  const { create, join, leave, updateRelay } = useListenTogetherMutations();
  const [joinCode, setJoinCode] = useState('');
  const [copied, setCopied] = useState(false);
  const [relayDraft, setRelayDraft] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const current = state ?? { status: 'disconnected' as const };
  const busy = create.isPending || join.isPending || current.status === 'connecting';
  const shownError =
    error ?? (current.status === 'disconnected' ? (current.error ?? null) : null);

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
    } catch (err) {
      setError(extractErrorMessage(err));
    }
  };

  const handleJoin = () => {
    if (!ROOM_CODE_RE.test(normalizeCode(joinCode))) {
      setError(t('ltInvalidCode'));
      return;
    }
    void run(() => join.mutateAsync(joinCode));
  };

  const handleCopy = async (code: string) => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* clipboard unavailable */
    }
  };

  const pill =
    'inline-flex items-center gap-1.5 rounded-full px-4 py-1.5 text-[12.5px] font-semibold transition-colors disabled:opacity-45';

  return (
    <div className="space-y-4">
      <p className="text-[12px] text-[var(--systemSecondary)]">{t('ltDescription')}</p>

      {(current.status === 'hosting' || current.status === 'joined') && (
        <div className="space-y-3 rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-4">
          <div className="text-[11.5px] text-[var(--systemSecondary)]">
            {current.status === 'hosting'
              ? t('ltHosting', { n: current.participants })
              : t('ltJoined', { host: current.hostName, n: current.participants })}
          </div>
          <div className="flex items-center gap-2">
            <div className="min-w-0 flex-1">
              <div className="text-[10.5px] font-semibold tracking-[0.1em] text-[var(--systemTertiary)] uppercase">
                {t('ltRoomCode')}
              </div>
              <div className="font-mono text-[26px] leading-8 font-bold tracking-[0.12em] text-[var(--systemPrimary)] select-all">
                {current.roomCode}
              </div>
            </div>
            <button
              type="button"
              onClick={() => void handleCopy(current.roomCode)}
              className={`${pill} border border-[var(--labelDivider)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/60`}
            >
              {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
              <span>{copied ? t('ltCopied') : t('ltCopy')}</span>
            </button>
          </div>
          <button
            type="button"
            onClick={() => void run(() => leave.mutateAsync())}
            disabled={leave.isPending}
            className={`${pill} bg-[var(--systemQuaternary)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/70`}
          >
            <LogOut className="h-3.5 w-3.5" />
            <span>{current.status === 'hosting' ? t('ltStopHosting') : t('ltLeave')}</span>
          </button>
        </div>
      )}

      {(current.status === 'disconnected' || current.status === 'connecting') && (
        <div className="space-y-3">
          <button
            type="button"
            disabled={busy}
            onClick={() => void run(() => create.mutateAsync())}
            className={`${pill} bg-[var(--keyColorBG)] text-white hover:brightness-110`}
          >
            {create.isPending || current.status === 'connecting' ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Users className="h-3.5 w-3.5" />
            )}
            <span>{current.status === 'connecting' ? t('ltConnecting') : t('ltCreateRoom')}</span>
          </button>

          <div className="flex items-center gap-2">
            <input
              value={joinCode}
              onChange={(e) => setJoinCode(e.target.value.toUpperCase().slice(0, 7))}
              onKeyDown={(e) => {
                if (e.key === 'Enter') handleJoin();
              }}
              placeholder={t('ltJoinPlaceholder')}
              aria-label={t('ltJoinRoom')}
              spellCheck={false}
              autoComplete="off"
              className="h-9 w-36 rounded-[10px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3 font-mono text-[14px] tracking-[0.12em] text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)]"
            />
            <button
              type="button"
              disabled={busy || joinCode.trim().length === 0}
              onClick={handleJoin}
              className={`${pill} border border-[var(--labelDivider)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/60`}
            >
              {join.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{t('ltJoin')}</span>
            </button>
          </div>
        </div>
      )}

      {shownError && (
        <p role="alert" className="text-[12px] text-[var(--systemRed,#ff453a)]">
          {shownError}
        </p>
      )}

      <details className="group rounded-[10px] border border-[var(--labelDivider)] px-3 py-2">
        <summary className="flex cursor-pointer list-none items-center justify-between text-[12px] font-semibold text-[var(--systemSecondary)]">
          <span>{t('ltAdvanced')}</span>
          <ChevronDown className="h-3.5 w-3.5 transition-transform group-open:rotate-180" />
        </summary>
        <div className="mt-3 space-y-2">
          <label className="block text-[11.5px] font-semibold text-[var(--systemPrimary)]">
            {t('ltCustomRelay')}
            <input
              value={relayDraft ?? relay?.customUrl ?? ''}
              onChange={(e) => setRelayDraft(e.target.value)}
              placeholder="wss://example.com/ws"
              spellCheck={false}
              className="mt-1 h-9 w-full rounded-[10px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3 text-[12.5px] font-normal text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)]"
            />
          </label>
          <p className="text-[11px] text-[var(--systemTertiary)]">
            {t('ltCustomRelayHint')}
            {relay ? ` ${t('ltEffectiveRelay')}: ${relay.effectiveUrl}` : ''}
          </p>
          <button
            type="button"
            disabled={updateRelay.isPending || relayDraft === null}
            onClick={() =>
              void run(async () => {
                await updateRelay.mutateAsync(relayDraft?.trim() ? relayDraft.trim() : null);
                setRelayDraft(null);
              })
            }
            className={`${pill} border border-[var(--labelDivider)] text-[var(--systemPrimary)] hover:bg-[var(--systemQuaternary)]/60`}
          >
            <span>{t('ltSave')}</span>
          </button>
        </div>
      </details>
    </div>
  );
}

/** Quick-access drawer opened from the player bar. */
export function ListenTogetherModal() {
  const { t } = useI18n();
  const open = usePlayerStore((s) => s.listenTogetherModalOpen);
  const setOpen = usePlayerStore((s) => s.setListenTogetherModalOpen);
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--modalScrimColor)] p-4"
      onClick={() => setOpen(false)}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t('sectionListenTogether')}
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass relative flex max-h-[85vh] w-full max-w-[440px] flex-col overflow-hidden rounded-[20px] border border-white/15 text-[var(--systemPrimary)] shadow-[0_24px_80px_rgba(0,0,0,0.55)]"
      >
        <div className="flex items-center justify-between border-b border-[var(--labelDivider)] px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <Users className="h-4.5 w-4.5 text-[var(--keyColor)]" />
            <h2 className="text-[16px] font-bold tracking-[-0.01em]">{t('sectionListenTogether')}</h2>
          </div>
          <button
            type="button"
            onClick={() => setOpen(false)}
            aria-label={t('commonClose')}
            className="grid size-8 place-items-center rounded-full text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)]/60"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="overflow-y-auto px-5 py-4">
          <ListenTogetherPanel />
        </div>
      </div>
    </div>
  );
}
</file>

<file path="ui/src/components/ReplayModal.tsx">
import { Disc3, Headphones, Loader2, Music2, Play, RefreshCw, Sparkles, User, X } from 'lucide-react';
import { useReplayStatsQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import type { ReplaySongStat, Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function songStatToTrack(song: ReplaySongStat): Track {
  return {
    videoId: song.videoId,
    title: song.title,
    artist: song.artist,
    artists: song.artist ? [{ name: song.artist, browseId: null }] : [],
    albumId: null,
    albumName: song.album,
    durationMs: null,
    thumbnailUrl: song.thumbnailUrl,
    isVideo: false,
    isExplicit: null,
    queueTier: 'CONTEXT',
    queueEntryId: null,
    playbackSource: 'Replay',
  };
}

function formatMinutesLabel(minutes: number, durationMs: number, minShort: string): string {
  if (minutes > 0) {
    return `${minutes.toLocaleString()} ${minShort}`;
  }
  if (durationMs > 0) {
    return `< 1 ${minShort}`;
  }
  return `0 ${minShort}`;
}

export function ReplayModal() {
  const { t } = useI18n();
  const open = usePlayerStore((s) => s.replayModalOpen);
  const setOpen = usePlayerStore((s) => s.setReplayModalOpen);
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);

  const currentYear = new Date().getFullYear();
  const { data: stats, isLoading, isFetching, refetch } = useReplayStatsQuery(currentYear, open);

  if (!open) return null;

  const year = stats?.year ?? currentYear;
  const totalMinutes = stats?.totalMinutesListened ?? 0;
  const totalPlays = stats?.totalPlays ?? 0;
  const topArtists = stats?.topArtists ?? [];
  const topSongs = stats?.topSongs ?? [];
  const topAlbums = stats?.topAlbums ?? [];
  const hasHistory = Boolean(stats?.hasHistory);

  const handlePlaySong = (song: ReplaySongStat) => {
    void playTrackNow(songStatToTrack(song));
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--modalScrimColor)] p-4"
      onClick={() => setOpen(false)}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`BitChord Replay ${year}`}
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass relative flex max-h-[85vh] w-full max-w-[740px] flex-col overflow-hidden rounded-[20px] border border-white/15 text-[var(--systemPrimary)] shadow-[0_24px_80px_rgba(0,0,0,0.55)]"
      >
        {/* Subtle Apple Music Replay ambient header glow */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 top-0 h-56 opacity-40"
          style={{
            background:
              'radial-gradient(ellipse 85% 90% at 15% -10%, var(--keyColor), transparent 70%), radial-gradient(ellipse 65% 80% at 88% 0%, rgba(255, 107, 139, 0.45), transparent 70%)',
          }}
        />

        {/* Header */}
        <div className="relative flex items-center justify-between border-b border-[var(--labelDivider)] px-6 py-4">
          <div className="flex items-center gap-3">
            <div className="flex size-9 items-center justify-center rounded-[11px] bg-[var(--keyColor)]/20 text-[var(--keyColor)] shadow-inner">
              <Sparkles className="h-4.5 w-4.5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-[18px] leading-[22px] font-bold tracking-[-0.015em]">
                  Replay {year}
                </h2>
                {stats?.isDecemberSeason && (
                  <span className="rounded-full bg-[var(--keyColor)]/20 px-2.5 py-0.5 text-[10.5px] font-semibold text-[var(--keyColor)]">
                    {t('replayDecemberSeason')}
                  </span>
                )}
              </div>
              <p className="text-[12px] text-[var(--systemSecondary)]">{t('replaySubtitle')}</p>
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => refetch()}
              disabled={isFetching}
              aria-label={t('commonRefresh')}
              className="rounded-full p-2 text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)] disabled:opacity-50"
            >
              <RefreshCw className={`h-4 w-4 ${isFetching ? 'animate-spin' : ''}`} />
            </button>
            <button
              type="button"
              onClick={() => setOpen(false)}
              aria-label={t('commonClose')}
              className="rounded-full p-2 text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Scrollable Content */}
        <div className="relative min-h-0 flex-1 overflow-y-auto px-6 py-5">
          {isLoading ? (
            <div className="flex flex-col items-center justify-center gap-3 py-16 text-[var(--systemSecondary)]">
              <Loader2 className="h-6 w-6 animate-spin text-[var(--keyColor)]" />
              <span className="text-[13px]">{t('replayCalculating', { year })}</span>
            </div>
          ) : !hasHistory ? (
            <div className="rounded-[16px] border border-dashed border-[var(--labelDivider)] bg-[var(--systemQuinary)]/60 px-6 py-14 text-center">
              <Headphones className="mx-auto mb-3 h-9 w-9 text-[var(--systemTertiary)]" />
              <div className="text-[16px] font-bold text-[var(--systemPrimary)]">
                {t('replayNoHistoryTitle', { year })}
              </div>
              <p className="mx-auto mt-1.5 max-w-md text-[12.5px] leading-relaxed text-[var(--systemSecondary)]">
                {t('replayNoHistoryDesc', { year })}
              </p>
            </div>
          ) : (
            <div className="space-y-6">
              {/* Hero Summary Card: Minutes Listened */}
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div className="rounded-[16px] border border-white/12 bg-white/[0.06] p-5 sm:col-span-2">
                  <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemSecondary)] uppercase">
                    {t('replayMinutesListenedHeading')}
                  </div>
                  <div className="mt-1.5 flex items-baseline gap-2.5">
                    <span className="tabular-nums text-[44px] leading-none font-bold tracking-[-0.03em] text-[var(--systemPrimary)]">
                      {totalMinutes > 0
                        ? totalMinutes.toLocaleString()
                        : stats && stats.totalDurationMs > 0
                          ? '< 1'
                          : '0'}
                    </span>
                    <span className="text-[14px] font-medium text-[var(--systemSecondary)]">
                      {t('replayMinutesInYear', { year })}
                    </span>
                  </div>
                  <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-[12px] text-[var(--systemSecondary)]">
                    <span className="tabular-nums">
                      <strong className="font-semibold text-[var(--systemPrimary)]">
                        {totalPlays.toLocaleString()}
                      </strong>{' '}
                      {t('replayPlaysRecorded')}
                    </span>
                    <span className="tabular-nums">
                      <strong className="font-semibold text-[var(--systemPrimary)]">
                        {topArtists.length}
                      </strong>{' '}
                      {t('replayTopArtistsCount')}
                    </span>
                  </div>
                </div>

                {/* #1 Highlight Pill */}
                <div className="flex flex-col justify-between rounded-[16px] border border-white/12 bg-white/[0.06] p-5">
                  <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--keyColor)] uppercase">
                    {t('replayTopArtistBadge')}
                  </div>
                  <div className="mt-2">
                    <div className="truncate text-[17px] font-bold text-[var(--systemPrimary)]">
                      {topArtists[0]?.artist ?? '—'}
                    </div>
                    {topArtists[0] && (
                      <div className="tabular-nums mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                        {formatMinutesLabel(
                          topArtists[0].minutesListened,
                          topArtists[0].totalDurationMs,
                          t('replayMinShort'),
                        )}{' '}
                        · {topArtists[0].playCount}{' '}
                        {topArtists[0].playCount === 1
                          ? t('replayPlaySingular')
                          : t('replayPlayPlural')}
                      </div>
                    )}
                  </div>
                </div>
              </div>

              {/* Top Artists */}
              {topArtists.length > 0 && (
                <section className="space-y-2.5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-[13px] font-bold tracking-[0.04em] text-[var(--systemPrimary)] uppercase">
                      {t('replayTopArtistsHeading')}
                    </h3>
                    <span className="text-[11px] text-[var(--systemTertiary)]">
                      {t('replayByTimeListened')}
                    </span>
                  </div>
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    {topArtists.slice(0, 6).map((artist, idx) => (
                      <div
                        key={artist.artist}
                        className="flex items-center gap-3 rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]/80 px-3.5 py-2.5"
                      >
                        <span className="tabular-nums w-5 shrink-0 text-center text-[13px] font-bold text-[var(--systemTertiary)]">
                          {idx + 1}
                        </span>
                        {artist.thumbnailUrl ? (
                          <img
                            src={artist.thumbnailUrl}
                            alt={artist.artist}
                            referrerPolicy="no-referrer"
                            className="size-10 shrink-0 rounded-full object-cover"
                          />
                        ) : (
                          <div className="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/15 text-[var(--keyColor)]">
                            <User className="h-4.5 w-4.5" />
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                            {artist.artist}
                          </div>
                          <div className="tabular-nums truncate text-[11.5px] text-[var(--systemSecondary)]">
                            {formatMinutesLabel(
                              artist.minutesListened,
                              artist.totalDurationMs,
                              t('replayMinShort'),
                            )}{' '}
                            · {artist.playCount}{' '}
                            {artist.playCount === 1
                              ? t('replayPlaySingular')
                              : t('replayPlayPlural')}
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                </section>
              )}

              {/* Top Songs */}
              {topSongs.length > 0 && (
                <section className="space-y-2.5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-[13px] font-bold tracking-[0.04em] text-[var(--systemPrimary)] uppercase">
                      {t('replayTopSongsHeading')}
                    </h3>
                    <span className="text-[11px] text-[var(--systemTertiary)]">
                      {t('replayClickToPlay')}
                    </span>
                  </div>
                  <div className="divide-y divide-[var(--labelDivider)] overflow-hidden rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]/80">
                    {topSongs.slice(0, 10).map((song, idx) => (
                      <button
                        key={song.videoId}
                        type="button"
                        onClick={() => handlePlaySong(song)}
                        className="group flex w-full items-center gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-white/[0.06]"
                      >
                        <span className="tabular-nums w-5 shrink-0 text-center text-[13px] font-bold text-[var(--systemTertiary)]">
                          {idx + 1}
                        </span>
                        <div className="relative size-10 shrink-0 overflow-hidden rounded-[7px] bg-[var(--systemQuaternary)]">
                          {song.thumbnailUrl ? (
                            <img
                              src={song.thumbnailUrl}
                              alt={song.title}
                              referrerPolicy="no-referrer"
                              className="h-full w-full object-cover"
                            />
                          ) : (
                            <div className="grid h-full w-full place-items-center text-[var(--systemTertiary)]">
                              <Music2 className="h-4 w-4" />
                            </div>
                          )}
                          <div className="absolute inset-0 grid place-items-center bg-black/45 opacity-0 transition-opacity group-hover:opacity-100">
                            <Play className="h-4 w-4 fill-white text-white" />
                          </div>
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                            {song.title}
                          </div>
                          <div className="truncate text-[11.5px] text-[var(--systemSecondary)]">
                            {song.artist}
                            {song.album ? ` · ${song.album}` : ''}
                          </div>
                        </div>
                        <div className="tabular-nums shrink-0 text-right">
                          <div className="text-[12px] font-semibold text-[var(--systemPrimary)]">
                            {song.playCount}{' '}
                            {song.playCount === 1
                              ? t('replayPlaySingular')
                              : t('replayPlayPlural')}
                          </div>
                          <div className="text-[11px] text-[var(--systemTertiary)]">
                            {formatMinutesLabel(
                              song.minutesListened,
                              song.totalDurationMs,
                              t('replayMinShort'),
                            )}
                          </div>
                        </div>
                      </button>
                    ))}
                  </div>
                </section>
              )}

              {/* Top Albums */}
              {topAlbums.length > 0 && (
                <section className="space-y-2.5">
                  <h3 className="text-[13px] font-bold tracking-[0.04em] text-[var(--systemPrimary)] uppercase">
                    {t('replayTopAlbumsHeading')}
                  </h3>
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    {topAlbums.slice(0, 6).map((album, idx) => (
                      <div
                        key={`${album.album}-${album.artist}`}
                        className="flex items-center gap-3 rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]/80 px-3.5 py-2.5"
                      >
                        <span className="tabular-nums w-5 shrink-0 text-center text-[13px] font-bold text-[var(--systemTertiary)]">
                          {idx + 1}
                        </span>
                        {album.thumbnailUrl ? (
                          <img
                            src={album.thumbnailUrl}
                            alt={album.album}
                            referrerPolicy="no-referrer"
                            className="size-10 shrink-0 rounded-[7px] object-cover"
                          />
                        ) : (
                          <div className="grid size-10 shrink-0 place-items-center rounded-[7px] bg-[var(--systemQuaternary)] text-[var(--systemTertiary)]">
                            <Disc3 className="h-4.5 w-4.5" />
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[13px] font-semibold text-[var(--systemPrimary)]">
                            {album.album}
                          </div>
                          <div className="tabular-nums truncate text-[11.5px] text-[var(--systemSecondary)]">
                            {album.artist} ·{' '}
                            {formatMinutesLabel(
                              album.minutesListened,
                              album.totalDurationMs,
                              t('replayMinShort'),
                            )}
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                </section>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
</file>

<file path="ui/vite.config.ts">
import path from 'node:path';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  envDir: '..',
  envPrefix: ['VITE_', 'BITCHORD_'],
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  resolve: {
    alias: {
      '@': path.resolve(__dirname, 'src'),
    },
  },
});
</file>

<file path="ui/src/components/AlbumView.tsx">
import { useState } from 'react';
import {
  ChevronLeft,
  Disc3,
  RefreshCw,
  Shuffle,
} from 'lucide-react';
import { CatalogShelfView, ClickableArtists } from '@/components/CatalogShelfView';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { MotionArtwork } from '@/components/MotionArtwork';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { TrackActionMenu } from '@/components/TrackActionMenu';
import {
  useAlbumDetailQuery,
  useAppleAlbumArtworkQuery,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import { highestArtwork, sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatTimeMs, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface AlbumViewProps {
  browseId: string;
  initialTitle?: string;
  initialThumbnail?: string | null;
}

export function AlbumView({ browseId, initialTitle, initialThumbnail }: AlbumViewProps) {
  const { t } = useI18n();
  const { data, isLoading, isError, error, refetch } = useAlbumDetailQuery(browseId);
  const [descExpanded, setDescExpanded] = useState(false);
  const [openMenuKey, setOpenMenuKey] = useState<string | null>(null);

  const goBackDetail = usePlayerStore((s) => s.goBackDetail);
  const playContextNow = usePlayerStore((s) => s.playContextNow);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);

  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const status = usePlayerStore((s) => s.playback.status);
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const isPlaying = status === 'playing' || status === 'buffering';

  const { data: uiPrefs } = useUiContentPreferencesQuery();
  const appleAnimatedArtwork = uiPrefs?.appleAnimatedArtwork ?? true;
  const { data: appleArtwork } = useAppleAlbumArtworkQuery(
    data?.title,
    data?.artists.map((a) => a.name).join(', '),
    appleAnimatedArtwork && Boolean(data?.title),
  );

  const backButton = (
    <div className="mx-[var(--body-gutter)] pt-4">
      <button
        type="button"
        onClick={goBackDetail}
        aria-label={t('commonBack')}
        title={t('commonBack')}
        className="inline-grid size-9 place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
      >
        <ChevronLeft size={20} strokeWidth={2.2} />
      </button>
    </div>
  );

  if (isLoading && !data) {
    return (
      <div>
        {backButton}
        <div className="mx-[var(--body-gutter)] mt-5 mb-10 grid grid-cols-1 gap-x-[34px] gap-y-5 md:grid-cols-[270px_minmax(0,1fr)]">
          <div className="aspect-square w-[270px] animate-pulse overflow-hidden rounded-[var(--radius-artwork-large)] bg-[var(--skeleton-fill)]">
            {initialThumbnail && (
              <img
                src={sizedArtwork(initialThumbnail, 320) ?? initialThumbnail}
                alt={initialTitle ?? 'Album'}
                referrerPolicy="no-referrer"
                className="size-full object-cover opacity-60"
              />
            )}
          </div>
          <div className="flex flex-col justify-end space-y-3 py-4">
            <div className="h-7 w-64 animate-pulse rounded bg-[var(--skeleton-fill)]" />
            <div className="h-6 w-44 animate-pulse rounded bg-[var(--skeleton-fill)]" />
            <div className="h-4 w-52 animate-pulse rounded bg-[var(--skeleton-fill)]" />
            <div className="flex gap-3 pt-4">
              <div className="size-9 animate-pulse rounded-full bg-[var(--skeleton-fill)]" />
              <div className="h-9 w-[150px] animate-pulse rounded-full bg-[var(--skeleton-fill)]" />
            </div>
          </div>
        </div>
        <div className="mx-[var(--body-gutter)] space-y-1">
          {Array.from({ length: 8 }).map((_, i) => (
            <div key={i} className="h-[46px] animate-pulse rounded-[6px] bg-[var(--skeleton-fill)]" />
          ))}
        </div>
      </div>
    );
  }

  if (isError || !data) {
    return (
      <div>
        {backButton}
        <div className="mx-[var(--body-gutter)] mt-6 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('albumUnableToLoad')}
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

  const coverUrl = data.thumbnailUrl ?? initialThumbnail ?? null;
  const tracks = data.tracks;
  const canPlay = tracks.length > 0;
  const albumPlaying = tracks.some((t) => t.videoId === currentVideoId);
  const artistNames = data.artists.map((a) => a.name).join(', ');

  const handleTrackClick = (track: Track, index: number) => {
    if (currentVideoId === track.videoId) {
      togglePlayPause();
    } else {
      playContextNow(tracks, index, { shuffle: false, sourceTitle: data.title });
    }
  };

  return (
    <div>
      {backButton}

      {/* Upstream DetailHeader layout */}
      <header className="mx-[var(--body-gutter)] mb-10 grid grid-cols-[auto_minmax(0,1fr)] grid-rows-[auto_1fr_auto] gap-x-[34px] pt-5 [grid-template-areas:'artwork_headings'_'artwork_description'_'artwork_actions'] max-md:grid-cols-[1fr] max-md:grid-rows-[auto] max-md:justify-items-center max-md:pt-3 max-md:text-center max-md:[grid-template-areas:'artwork'_'headings'_'actions'_'description']">
        <div className="relative w-[270px] self-start rounded-[var(--radius-artwork-large)] shadow-[0_10px_20px_0_var(--radiosityShadowColor)] [grid-area:artwork] max-lg:w-[220px]">
          {coverUrl && (
            <img
              src={sizedArtwork(coverUrl, 120) ?? coverUrl}
              alt=""
              aria-hidden="true"
              referrerPolicy="no-referrer"
              className="pointer-events-none absolute inset-0 -z-10 scale-[0.88] rounded-[var(--radius-artwork-large)] object-cover opacity-30 blur-[20px] saturate-200"
            />
          )}
          <div className="artwork-stroke relative aspect-square w-full overflow-hidden rounded-[var(--radius-artwork-large)] bg-[var(--genericJoeColor)]">
            {coverUrl ? (
              <img
                src={highestArtwork(coverUrl) ?? coverUrl}
                alt={data.title}
                referrerPolicy="no-referrer"
                className="size-full object-cover"
              />
            ) : (
              <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                <Disc3 size={64} />
              </div>
            )}
            <MotionArtwork
              src={appleArtwork?.animatedVideoUrl}
              poster={
                appleArtwork?.posterUrl ??
                (coverUrl ? (highestArtwork(coverUrl) ?? coverUrl) : null)
              }
              active={appleAnimatedArtwork && !nowPlayingOpen && status !== 'paused'}
              className="absolute inset-0 size-full object-cover"
            />
            {albumPlaying && (
              <PlayingIndicator
                playing={isPlaying}
                className="pointer-events-none absolute right-3 bottom-3 z-10"
              />
            )}
          </div>
        </div>

        <div className="flex flex-col pt-7 [grid-area:headings] max-md:items-center max-md:pt-5">
          <h1 className="flex items-center type-large-title-emphasized leading-[30px] text-[var(--systemPrimary)] max-md:justify-center">
            <span className="min-w-0 break-words">{data.title}</span>
            {data.isExplicit && <ExplicitBadge size={16} />}
          </h1>
          {data.artists.length > 0 && (
            <div className="type-large-title leading-[30px] text-[var(--keyColor)]">
              <ClickableArtists artists={data.artists} />
            </div>
          )}
          <div className="mt-1 type-callout-emphasized text-[var(--systemSecondary)]">
            {[data.subtitle, data.meta].filter(Boolean).join(' · ')}
          </div>
        </div>

        {data.description && (
          <div className="mt-8 flex max-w-[460px] items-end type-body-tall text-[var(--systemSecondary)] [grid-area:description] max-md:mt-5">
            <p className={descExpanded ? 'min-w-0' : 'line-clamp-3 min-w-0'}>{data.description}</p>
            {!descExpanded && data.description.length > 180 && (
              <button
                type="button"
                onClick={() => setDescExpanded(true)}
                className="shrink-0 ps-[5px] type-subhead-emphasized text-[var(--systemPrimary)]"
              >
                {t('commonMore')}
              </button>
            )}
          </div>
        )}

        <div className="mt-3.5 flex items-center gap-3.5 self-end [grid-area:actions]">
          <button
            type="button"
            onClick={() => canPlay && playContextNow(tracks, 0, { shuffle: true, sourceTitle: data.title })}
            disabled={!canPlay}
            aria-label={t('playerShuffle')}
            className="grid size-9 place-items-center rounded-full border-[0.75px] border-[var(--systemQuaternary)] bg-[var(--systemQuinary)] text-[var(--systemPrimary)] disabled:opacity-40 enabled:hover:bg-[var(--systemQuaternary)]"
          >
            <Shuffle size={18} strokeWidth={2.2} />
          </button>
          <button
            type="button"
            onClick={() => canPlay && playContextNow(tracks, 0, { shuffle: false, sourceTitle: data.title })}
            disabled={!canPlay}
            className="inline-flex h-9 min-w-[150px] items-center justify-center gap-1.5 rounded-full bg-[var(--button-pill-background-color)] px-3 type-title-3-emphasized text-[var(--button-pill-color)] disabled:opacity-40 enabled:hover:opacity-90"
          >
            <PlayIcon size={18} />
            <span>{t('commonPlay')}</span>
          </button>
        </div>
      </header>

      {/* Numbered Album TrackList (upstream 46px rows with hairline top borders) */}
      <section className="mx-[var(--body-gutter)]" aria-label="Songs">
        {tracks.map((track, idx) => {
          const rowKey = `${track.videoId}-${idx}`;
          const isCurrent = currentVideoId === track.videoId;
          const rowPlaying = isCurrent && isPlaying;
          const isMenuOpen = openMenuKey === rowKey;
          return (
            <div
              key={rowKey}
              onClick={() => handleTrackClick(track, idx)}
              data-current={isCurrent || undefined}
              data-menu-open={isMenuOpen || undefined}
              className="group/row relative grid h-[46px] cursor-pointer grid-cols-[minmax(0,1fr)_auto] items-center rounded-[var(--radius-track-row)] bg-transparent [contain:layout_style] before:pointer-events-none before:absolute before:inset-x-0 before:top-0 before:border-t-[0.5px] before:border-t-[var(--labelDivider)] hover:bg-[var(--tracklistHoverColor)] hover:before:border-t-transparent data-[menu-open]:bg-[var(--tracklistHoverColor)] data-[menu-open]:before:border-t-transparent data-current:bg-[color-mix(in_srgb,var(--systemPrimary)_12%,transparent)] data-current:before:border-t-transparent [&:hover+&]:before:border-t-transparent [&[data-menu-open]+&]:before:border-t-transparent [&[data-current]+&]:before:border-t-transparent"
            >
              <div className="flex h-full min-w-0 items-center gap-3">
                <div className="relative grid w-10 shrink-0 place-items-center">
                  <span className="type-body tabular-nums text-[var(--systemSecondary)] group-hover/row:invisible">
                    {isCurrent ? (
                      <PlayingIndicator
                        playing={rowPlaying}
                        plate={false}
                        className="text-[var(--keyColor)]"
                      />
                    ) : (
                      idx + 1
                    )}
                  </span>
                  <button
                    type="button"
                    aria-label={rowPlaying ? `Pause ${track.title}` : `Play ${track.title}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      handleTrackClick(track, idx);
                    }}
                    className="absolute inset-0 grid place-items-center text-[var(--systemPrimary)] opacity-0 group-hover/row:opacity-100"
                  >
                    {rowPlaying ? <PauseIcon size={16} /> : <PlayIcon size={16} />}
                  </button>
                </div>

                <div className="flex min-w-0 flex-col">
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
                  {track.artists.length > 0 &&
                    track.artist.toLowerCase() !== artistNames.toLowerCase() && (
                      <div className="truncate type-callout text-[var(--systemSecondary)]">
                        <ClickableArtists artists={track.artists} fallback={track.artist} />
                      </div>
                    )}
                </div>
              </div>

              <div className="relative flex items-center justify-end gap-1 pe-3">
                <div className={isMenuOpen ? 'flex items-center' : 'hidden items-center group-hover/row:flex'}>
                  <TrackActionMenu
                    track={track}
                    onOpenChange={(open) =>
                      setOpenMenuKey((prev) => (open ? rowKey : prev === rowKey ? null : prev))
                    }
                    triggerClassName={`grid size-7 place-items-center rounded-full transition-colors hover:bg-[var(--systemQuinary)] ${
                      isMenuOpen
                        ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                        : 'text-[var(--keyColor)]'
                    }`}
                  />
                </div>
                <span
                  className={`type-body tabular-nums text-[var(--systemSecondary)] ${
                    isMenuOpen ? 'hidden' : 'group-hover/row:hidden'
                  }`}
                >
                  {track.durationMs ? formatTimeMs(track.durationMs) : '—'}
                </span>
              </div>
            </div>
          );
        })}
      </section>

      <footer className="mx-[var(--body-gutter)] mt-[34px] px-3 pb-10 type-body-tall text-[var(--systemSecondary)]">
        {data.subtitle && <p>{data.subtitle}</p>}
        {data.meta && <p>{data.meta}</p>}
        {artistNames && <p>{artistNames}</p>}
      </footer>

      {data.moreShelves.length > 0 && (
        <div className="bg-[var(--shelfBG)] pb-8">
          {data.moreShelves.map((shelf, idx) => (
            <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}
        </div>
      )}
    </div>
  );
}
</file>

<file path="ui/src/components/TopSearchBar.tsx">
import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { Disc3, Play, Search, User, X } from 'lucide-react';
import { catalogItemToTrack } from '@/components/CatalogShelfView';
import { TrackActionMenu } from '@/components/TrackActionMenu';
import { useSearchSuggestionsQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n, type I18nKey } from '@/lib/i18n';
import type { CatalogItem, SearchSuggestionQuery } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

type SuggestionOption =
  | { kind: 'query'; query: SearchSuggestionQuery }
  | { kind: 'item'; item: CatalogItem };

function kindLabelKey(kind: CatalogItem['kind']): I18nKey {
  switch (kind) {
    case 'song':
      return 'commonSong';
    case 'album':
      return 'commonAlbum';
    case 'artist':
      return 'commonArtist';
    case 'playlist':
      return 'commonPlaylist';
  }
}

/**
 * Global Top Search Bar permanently centered at the top of the main view,
 * with a frosted-glass floating autocomplete dropdown showing live query
 * completions and instant playable/navigable items from InnerTube
 * `music/get_search_suggestions`.
 */
export function TopSearchBar() {
  const { t } = useI18n();
  const searchDraft = usePlayerStore((s) => s.searchDraft);
  const setSearchDraft = usePlayerStore((s) => s.setSearchDraft);
  const submitSearch = usePlayerStore((s) => s.submitSearch);
  const clearSearch = usePlayerStore((s) => s.clearSearch);
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const openArtist = usePlayerStore((s) => s.openArtist);

  const [debouncedDraft, setDebouncedDraft] = useState(searchDraft);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const [openMenuKey, setOpenMenuKey] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const listId = useId();

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedDraft(searchDraft.trim()), 170);
    return () => window.clearTimeout(timer);
  }, [searchDraft]);

  useEffect(() => {
    const onFocusSearch = () => {
      inputRef.current?.focus();
      inputRef.current?.select();
      setOpen(true);
    };
    window.addEventListener('bitchord:focus-search', onFocusSearch);
    return () => window.removeEventListener('bitchord:focus-search', onFocusSearch);
  }, []);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest('[data-track-action-menu="true"]')) {
        return;
      }
      if (containerRef.current && !containerRef.current.contains(target)) {
        setOpen(false);
        setOpenMenuKey(null);
      }
    };
    window.addEventListener('pointerdown', onPointerDown);
    return () => window.removeEventListener('pointerdown', onPointerDown);
  }, [open]);

  const suggestions = useSearchSuggestionsQuery(open ? debouncedDraft : '');

  const options = useMemo<SuggestionOption[]>(() => {
    const queries = (suggestions.data?.queries ?? []).map((query) => ({
      kind: 'query' as const,
      query,
    }));
    const items = (suggestions.data?.items ?? []).map((item) => ({
      kind: 'item' as const,
      item,
    }));
    return [...queries, ...items];
  }, [suggestions.data]);

  const showList = open && searchDraft.trim().length > 0 && options.length > 0;

  const pick = (option: SuggestionOption | undefined) => {
    setOpen(false);
    setActive(-1);
    if (!option) {
      submitSearch(searchDraft);
      return;
    }
    if (option.kind === 'query') {
      submitSearch(option.query.text);
      return;
    }
    const { item } = option;
    if (item.kind === 'album') {
      openAlbum(item.id, { title: item.title, thumbnailUrl: item.thumbnailUrl });
    } else if (item.kind === 'artist') {
      openArtist(item.id, { name: item.title, thumbnailUrl: item.thumbnailUrl });
    } else if (item.kind === 'song') {
      playTrackNow(catalogItemToTrack(item));
    } else {
      submitSearch(item.title);
    }
  };

  return (
    /*
     * Upstream SearchPage pattern: glass backing lives on ::before so the
     * floating autocomplete listbox isn't trapped inside a backdrop root and
     * blurs the scrolling page directly behind it.
     */
    <div className="sticky top-0 z-25 flex justify-center px-[var(--body-gutter)] py-3 before:pointer-events-none before:absolute before:inset-0 before:-z-10 before:bg-[var(--systemHeaderMaterialSover)] before:[backdrop-filter:saturate(180%)_blur(20px)] before:[-webkit-backdrop-filter:saturate(180%)_blur(20px)]">
      <div ref={containerRef} className="relative w-[min(492px,100%)]">
        <form
          className="relative flex items-center"
          role="search"
          onSubmit={(e) => {
            e.preventDefault();
            pick(active >= 0 ? options[active] : undefined);
          }}
        >
          <Search
            size={15}
            strokeWidth={2.4}
            className="pointer-events-none absolute left-3 text-[var(--systemSecondary)]"
            aria-hidden="true"
          />
          <input
            ref={inputRef}
            className="h-[38px] w-full rounded-full border border-[var(--searchBarBorderColor)] bg-[var(--pageBG)] pt-[5px] pr-[34px] pb-[5px] pl-9 type-body text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] transition-[border-color,box-shadow] duration-200 ease-out focus:border-[var(--keyColor)]/70 focus:shadow-[0_0_0_3px_rgba(var(--keyColor-rgb),0.2)] focus:outline-none [&::-webkit-search-cancel-button]:hidden"
            type="search"
            value={searchDraft}
            placeholder={t('searchPlaceholder')}
            aria-label={t('searchAria')}
            role="combobox"
            aria-expanded={showList}
            aria-controls={listId}
            aria-activedescendant={active >= 0 ? `${listId}-${active}` : undefined}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => {
              setSearchDraft(e.target.value);
              setOpen(true);
              setActive(-1);
            }}
            onFocus={() => setOpen(true)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setOpen(true);
                setActive((i) => Math.min(i + 1, options.length - 1));
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setActive((i) => Math.max(i - 1, -1));
              } else if (e.key === 'Escape') {
                setOpen(false);
                setActive(-1);
                inputRef.current?.blur();
              }
            }}
          />
          {searchDraft && (
            <button
              type="button"
              className="absolute right-2.5 grid size-4 place-items-center rounded-full bg-[var(--systemTertiary)] text-[var(--pageBG)] transition-opacity hover:opacity-90"
              aria-label={t('searchClear')}
              onClick={() => {
                clearSearch();
                setOpen(false);
                setActive(-1);
                inputRef.current?.focus();
              }}
            >
              <X size={11} strokeWidth={3} />
            </button>
          )}
        </form>

        {showList && (
          <ul
            id={listId}
            role="listbox"
            className="animate-menu-in absolute top-[calc(100%+4px)] left-0 z-50 max-h-[min(640px,70vh)] w-[min(420px,100%)] overflow-y-auto rounded-[10px] border border-black/20 bg-[var(--systemStandardThickMaterialSover)] py-1.5 shadow-[inset_0_0_0_1px_rgba(255,255,255,0.2),0_10px_40px_rgba(0,0,0,0.55)] [backdrop-filter:blur(60px)_saturate(2.2)] [-webkit-backdrop-filter:blur(60px)_saturate(2.2)]"
          >
            {options.map((option, i) => {
              const isActive = i === active;
              if (option.kind === 'query') {
                return (
                  <li
                    key={`q-${option.query.text}`}
                    id={`${listId}-${i}`}
                    role="option"
                    aria-selected={isActive}
                    data-active={isActive || undefined}
                    onMouseDown={(e) => e.preventDefault()}
                    onMouseEnter={() => setActive(i)}
                    onClick={() => pick(option)}
                    className="group/option mx-1.5 grid cursor-default grid-cols-[18px_minmax(0,1fr)] items-center gap-x-2 rounded-[5px] px-2 py-1.5 type-body text-[var(--systemSecondary)] data-active:bg-[var(--keyColorBG)] data-active:text-white"
                  >
                    <Search size={13} strokeWidth={2.4} aria-hidden="true" />
                    <span className="truncate">
                      <span className="font-medium text-[var(--systemPrimary)] group-data-active/option:text-white">
                        {option.query.typed}
                      </span>
                      <span>{option.query.rest || (!option.query.typed ? option.query.text : '')}</span>
                    </span>
                  </li>
                );
              }

              const { item } = option;
              const isSong = item.kind === 'song';
              const isArtist = item.kind === 'artist';
              const rowKey = `i-${item.kind}-${item.id}`;
              const isMenuOpen = openMenuKey === rowKey;
              return (
                <li
                  key={rowKey}
                  id={`${listId}-${i}`}
                  role="option"
                  aria-selected={isActive || isMenuOpen}
                  data-active={isActive || isMenuOpen || undefined}
                  onMouseDown={(e) => e.preventDefault()}
                  onMouseEnter={() => setActive(i)}
                  onClick={() => pick(option)}
                  className="group/option mx-1.5 mt-1 grid cursor-default grid-cols-[46px_minmax(0,1fr)_auto] items-center gap-x-2.5 rounded-[6px] p-1.5 text-[var(--systemPrimary)] data-active:bg-[var(--keyColorBG)] data-active:text-white"
                >
                  <div
                    className={`artwork-stroke relative size-[46px] shrink-0 overflow-hidden bg-[var(--genericJoeColor)] ${
                      isArtist ? 'rounded-full' : 'rounded-[5px]'
                    }`}
                  >
                    {item.thumbnailUrl ? (
                      <img
                        src={sizedArtwork(item.thumbnailUrl, 60) ?? item.thumbnailUrl}
                        alt={item.title}
                        referrerPolicy="no-referrer"
                        className="size-full object-cover"
                      />
                    ) : (
                      <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                        {isArtist ? <User size={18} /> : <Disc3 size={18} />}
                      </div>
                    )}
                    {isSong && (
                      <span className="absolute inset-0 grid place-items-center bg-black/45 text-white opacity-0 transition-opacity group-hover/option:opacity-100">
                        <Play size={16} className="ml-0.5 fill-current" />
                      </span>
                    )}
                  </div>

                  <div className="flex min-w-0 flex-col">
                    <span className="truncate type-body-emphasized">{item.title}</span>
                    <span className="mt-px truncate type-callout text-[var(--systemSecondary)] group-data-active/option:text-white/90">
                      {item.subtitle || t(kindLabelKey(item.kind))}
                    </span>
                  </div>

                  {isSong && (
                    <div
                      className={`flex items-center transition-opacity ${
                        isMenuOpen ? 'opacity-100' : 'opacity-0 group-hover/option:opacity-100'
                      }`}
                    >
                      <TrackActionMenu
                        track={catalogItemToTrack(item)}
                        onOpenChange={(next) =>
                          setOpenMenuKey((prev) =>
                            next ? rowKey : prev === rowKey ? null : prev,
                          )
                        }
                        onActionComplete={() => {
                          setOpen(false);
                          setActive(-1);
                          setOpenMenuKey(null);
                        }}
                        triggerClassName={`grid size-7 place-items-center rounded-full transition-colors hover:bg-white/20 ${
                          isMenuOpen
                            ? 'bg-white/20 text-white'
                            : 'text-[var(--systemSecondary)] group-data-active/option:text-white'
                        }`}
                      />
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}
</file>

<file path="ui/src/components/CatalogShelfView.tsx">
import { useCallback, useEffect, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight, Disc3, User } from 'lucide-react';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { TrackActionMenu } from '@/components/TrackActionMenu';
import { sizedArtwork } from '@/lib/artwork';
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
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const openArtist = usePlayerStore((s) => s.openArtist);
  const openPlaylist = usePlayerStore((s) => s.openPlaylist);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const isPlaying = usePlayerStore(
    (s) => s.playback.status === 'playing' || s.playback.status === 'buffering',
  );
  const [menuOpen, setMenuOpen] = useState(false);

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

        <div
          className={`pointer-events-none absolute inset-0 z-10 rounded-[inherit] bg-[var(--lockupHoverBGColor)] transition-opacity duration-100 ease-in ${
            menuOpen ? 'opacity-100' : 'opacity-0 group-hover/card:opacity-100'
          }`}
        />

        {isSong && (
          <>
            <button
              type="button"
              aria-label={`Play ${item.title}`}
              onClick={(e) => {
                e.stopPropagation();
                playTrackNow(catalogItemToTrack(item));
              }}
              className={`absolute bottom-2.5 left-2.5 z-20 grid size-[30px] place-items-center rounded-full bg-black/65 text-white transition-[opacity,background-color] duration-100 ease-in hover:bg-[var(--keyColorBG)] ${
                menuOpen ? 'opacity-100' : 'opacity-0 group-hover/card:opacity-100'
              }`}
            >
              <PlayIcon size={16} />
            </button>

            <div
              className={`absolute top-2 right-2 z-20 transition-opacity duration-100 ease-in ${
                menuOpen ? 'opacity-100' : 'opacity-0 group-hover/card:opacity-100'
              }`}
            >
              <TrackActionMenu
                track={catalogItemToTrack(item)}
                onOpenChange={setMenuOpen}
                iconSize={15}
                triggerClassName={`grid size-7 place-items-center rounded-full text-white transition-colors hover:bg-[var(--keyColorBG)] ${
                  menuOpen ? 'bg-[var(--keyColorBG)]' : 'bg-black/65'
                }`}
              />
            </div>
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
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const isPlaying = usePlayerStore(
    (s) => s.playback.status === 'playing' || s.playback.status === 'buffering',
  );
  const [menuOpen, setMenuOpen] = useState(false);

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

        <div
          className={`pointer-events-none absolute inset-0 z-10 rounded-[inherit] bg-[var(--lockupHoverBGColor)] transition-opacity duration-100 ease-in ${
            menuOpen ? 'opacity-100' : 'opacity-0 group-hover/card:opacity-100'
          }`}
        />

        <button
          type="button"
          aria-label={`Play ${item.title}`}
          onClick={(e) => {
            e.stopPropagation();
            triggerPlay();
          }}
          className={`absolute bottom-2.5 left-2.5 z-20 grid size-[30px] place-items-center rounded-full bg-black/65 text-white transition-[opacity,background-color] duration-100 ease-in hover:bg-[var(--keyColorBG)] ${
            menuOpen ? 'opacity-100' : 'opacity-0 group-hover/card:opacity-100'
          }`}
        >
          <PlayIcon size={16} />
        </button>

        <div
          className={`absolute top-2 right-2 z-20 transition-opacity duration-100 ease-in ${
            menuOpen ? 'opacity-100' : 'opacity-0 group-hover/card:opacity-100'
          }`}
        >
          <TrackActionMenu
            track={catalogItemToTrack(item)}
            onOpenChange={setMenuOpen}
            iconSize={15}
            triggerClassName={`grid size-7 place-items-center rounded-full text-white transition-colors hover:bg-[var(--keyColorBG)] ${
              menuOpen ? 'bg-[var(--keyColorBG)]' : 'bg-black/65'
            }`}
          />
        </div>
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
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const status = usePlayerStore((s) => s.playback.status);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const [menuOpen, setMenuOpen] = useState(false);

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
      data-menu-open={menuOpen || undefined}
      className={`group/track grid h-[55px] cursor-pointer grid-cols-[40px_minmax(0,1fr)_auto] items-center gap-x-3 rounded-[6px] py-[7.5px] pr-2 pl-0 [contain:layout_style] ${
        menuOpen ? 'bg-[var(--tracklistHoverColor)]' : 'hover:bg-[var(--tracklistHoverColor)]'
      }`}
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

      <div
        className={`flex items-center transition-opacity duration-100 ${
          menuOpen ? 'opacity-100' : 'opacity-0 group-hover/track:opacity-100'
        }`}
      >
        <TrackActionMenu
          track={track}
          onOpenChange={setMenuOpen}
          triggerClassName={`grid size-7 place-items-center rounded-full transition-colors hover:bg-[var(--systemQuinary)] ${
            menuOpen
              ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
              : 'text-[var(--keyColor)]'
          }`}
        />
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
</file>

<file path="ui/index.html">
<!doctype html>
<html lang="en" data-theme="dark">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <meta name="referrer" content="no-referrer" />
    <meta name="color-scheme" content="dark light" />
    <link rel="icon" type="image/png" href="/favicon.png" />
    <title>BitChord</title>
    <script src="/theme-init.js"></script>
    <link rel="stylesheet" href="/theme-init.css" />
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
</file>

<file path="ui/package.json">
{
  "name": "bitchord-ui",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "preview": "vite preview",
    "tauri": "tauri"
  },
  "dependencies": {
    "@fontsource-variable/dm-sans": "^5.3.1",
    "@tanstack/react-query": "^5.66.0",
    "@tauri-apps/api": "^2.2.0",
    "hls.js": "^1.7.5",
    "lucide-react": "^0.475.0",
    "react": "^19.0.0",
    "react-dom": "^19.0.0",
    "zustand": "^5.0.3"
  },
  "devDependencies": {
    "@tailwindcss/vite": "^4.0.6",
    "@tauri-apps/cli": "^2.13.0",
    "@types/react": "^19.0.8",
    "@types/react-dom": "^19.0.3",
    "@vitejs/plugin-react": "^4.3.4",
    "tailwindcss": "^4.0.6",
    "typescript": "^5.7.3"
  }
}
</file>

<file path="ui/src/components/HomeView.tsx">
import { useEffect, useMemo, useRef } from 'react';
import { ChevronRight, RefreshCw, Search, Sparkles } from 'lucide-react';
import { CatalogShelfView } from '@/components/CatalogShelfView';
import {
  useHomeFeedQuery,
  useReplayStatsQuery,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import type { CatalogItem, CatalogShelf, HomeShelf, Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const RECENTS_SHELF_PATTERNS = [
  'recently played',
  'listen again',
  'baru diputar',
  'dengarkan lagi',
  'putar lagi',
];

const VIDEO_SHELF_PATTERNS = [
  'music video',
  'recommended music video',
  'video musik',
  'videos',
  'live performance',
];

const TOP_PICKS_SHELF_PATTERNS = [
  'quick picks',
  'top picks',
  'pilihan cepat',
  'pilihan teratas',
];

const MOODS_SHELF_PATTERNS = [
  'mood',
  'genre',
  'suasana',
  'feel good',
  'chill',
  'energize',
  'workout',
  'focus',
  'commute',
  'party',
  'sleep',
  'romance',
];

function matchesAnyPattern(title: string, patterns: string[]): boolean {
  const lower = title.trim().toLowerCase();
  return patterns.some((pat) => lower.includes(pat));
}

function toCatalogShelf(shelf: HomeShelf): CatalogShelf {
  if (shelf.items && shelf.items.length > 0) {
    return {
      title: shelf.title,
      layout: shelf.layout || 'square',
      items: shelf.items,
    };
  }
  const items: CatalogItem[] = shelf.tracks.map((t) => ({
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
  }));
  return {
    title: shelf.title,
    layout: shelf.layout || 'square',
    items,
  };
}

function recentToShelf(tracks: Track[]): CatalogShelf {
  return {
    title: 'Recently Played',
    layout: 'tracks',
    items: tracks.slice(0, 16).map((t) => ({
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

export function HomeView() {
  const {
    data,
    isLoading,
    isError,
    error,
    refetch,
    isFetching,
    fetchNextPage,
    hasNextPage,
    isFetchingNextPage,
  } = useHomeFeedQuery();
  const { data: prefs } = useUiContentPreferencesQuery();
  const { t } = useI18n();
  const recentTracks = usePlayerStore((s) => s.recentTracks);
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const setReplayModalOpen = usePlayerStore((s) => s.setReplayModalOpen);
  const loadMoreRef = useRef<HTMLDivElement | null>(null);

  const hideRecents = Boolean(prefs?.hideRecents);
  const hideVideosFromHome = Boolean(prefs?.hideVideosFromHome);
  const hideTopPicks = Boolean(prefs?.hideTopPicks);
  const hideMoods = Boolean(prefs?.hideMoods);

  const now = new Date();
  const isDecember = now.getMonth() === 11;
  const currentYear = now.getFullYear();
  const { data: replayStats } = useReplayStatsQuery(currentYear, isDecember);
  const showReplayBanner = isDecember && Boolean(replayStats?.hasHistory);

  const mergedHomeShelves = useMemo(() => {
    const seenTitles = new Set<string>();
    const merged: HomeShelf[] = [];
    for (const page of data?.pages ?? []) {
      for (const shelf of page.shelves) {
        const normalizedTitle = shelf.title.trim().toLowerCase();
        if (!normalizedTitle || seenTitles.has(normalizedTitle)) {
          continue;
        }
        seenTitles.add(normalizedTitle);
        merged.push(shelf);
      }
    }
    return merged;
  }, [data?.pages]);

  useEffect(() => {
    const sentinel = loadMoreRef.current;
    if (!sentinel || !hasNextPage) return;

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting) && hasNextPage && !isFetchingNextPage) {
          void fetchNextPage();
        }
      },
      { rootMargin: '400px 0px' },
    );

    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [hasNextPage, isFetchingNextPage, fetchNextPage]);

  const shelves = mergedHomeShelves
    .map((shelf) => {
      if (!hideVideosFromHome) return toCatalogShelf(shelf);
      const filteredTracks = shelf.tracks.filter((track) => !track.isVideo);
      const videoIds = new Set(shelf.tracks.filter((track) => track.isVideo).map((track) => track.videoId));
      const filteredItems = shelf.items?.filter((item) => !videoIds.has(item.id));
      return toCatalogShelf({
        ...shelf,
        tracks: filteredTracks,
        items: filteredItems,
      });
    })
    .filter((s) => {
      if (s.items.length === 0) return false;
      if (hideRecents && matchesAnyPattern(s.title, RECENTS_SHELF_PATTERNS)) return false;
      if (hideVideosFromHome && matchesAnyPattern(s.title, VIDEO_SHELF_PATTERNS)) return false;
      if (hideTopPicks && matchesAnyPattern(s.title, TOP_PICKS_SHELF_PATTERNS)) return false;
      if (hideMoods && matchesAnyPattern(s.title, MOODS_SHELF_PATTERNS)) return false;
      if (
        !hideRecents &&
        recentTracks.length > 0 &&
        s.title.trim().toLowerCase() === 'recently played'
      ) {
        return false;
      }
      return true;
    });

  return (
    <div>
      {/* Upstream PageHeader */}
      <div className="mx-[var(--body-gutter)] flex items-center justify-between pt-4">
        <h1 className="type-header-emphasized text-[var(--systemPrimary)]">{t('homeTitle')}</h1>
        <button
          type="button"
          onClick={() => refetch()}
          disabled={isFetching && !isFetchingNextPage}
          className="inline-flex items-center gap-1.5 rounded-full bg-[var(--systemQuinary)] px-3 py-1.5 type-callout-emphasized text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)] hover:text-[var(--systemPrimary)] disabled:opacity-50"
        >
          <RefreshCw size={13} className={isFetching && !isFetchingNextPage ? 'animate-spin' : ''} />
          <span>{t('homeRefresh')}</span>
        </button>
      </div>

      {/* Automatic December Replay Banner Card */}
      {showReplayBanner && replayStats && (
        <div className="mx-[var(--body-gutter)] mt-5">
          <button
            type="button"
            onClick={() => setReplayModalOpen(true)}
            className="group relative flex w-full items-center justify-between gap-4 overflow-hidden rounded-[18px] border border-white/15 bg-[var(--systemQuinary)] px-6 py-5 text-left transition-transform duration-200 hover:scale-[1.005] active:scale-[0.995]"
          >
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 opacity-60 transition-opacity duration-300 group-hover:opacity-80"
              style={{
                background:
                  'radial-gradient(ellipse 65% 120% at 8% 50%, color-mix(in srgb, var(--keyColor) 45%, transparent), transparent 72%), radial-gradient(ellipse 55% 110% at 92% 20%, rgba(255, 118, 145, 0.25), transparent 70%)',
              }}
            />
            <div className="relative flex min-w-0 items-center gap-4">
              <div className="flex size-12 shrink-0 items-center justify-center rounded-[14px] bg-[var(--keyColor)]/25 text-[var(--keyColor)] shadow-inner backdrop-blur-md">
                <Sparkles className="h-6 w-6" />
              </div>
              <div className="min-w-0">
                <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--keyColor)] uppercase">
                  {t('homeYearInMusic')}
                </div>
                <div className="mt-0.5 text-[22px] leading-[26px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
                  Replay {replayStats.year}
                </div>
                <p className="tabular-nums mt-0.5 truncate text-[13px] text-[var(--systemSecondary)]">
                  {replayStats.totalMinutesListened > 0
                    ? t('homeMinutesListened', {
                        minutes: replayStats.totalMinutesListened.toLocaleString(),
                      })
                    : t('homeStatsReady')}{' '}
                  · {t('homePlaysCount', { count: replayStats.totalPlays.toLocaleString() })}
                  {replayStats.topArtists[0]
                    ? ` · ${t('homeTopArtist', { artist: replayStats.topArtists[0].artist })}`
                    : ''}
                </p>
              </div>
            </div>

            <div className="relative inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12.5px] font-semibold text-[var(--button-pill-color)] shadow-sm">
              <span>{t('homeViewReplay')}</span>
              <ChevronRight className="h-4 w-4 transition-transform group-hover:translate-x-0.5" />
            </div>
          </button>
        </div>
      )}

      {!hideRecents && recentTracks.length > 0 && (
        <CatalogShelfView
          shelf={{
            ...recentToShelf(recentTracks),
            title: t('navRecentlyPlayed'),
          }}
          onTitleClick={() => setActiveSection('library-recent')}
        />
      )}

      {isLoading ? (
        <div className="space-y-9 pt-9">
          {[0, 1].map((row) => (
            <div key={row} className="space-y-3.5 px-[var(--body-gutter)]">
              <div className="h-[22px] w-44 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
              <div className="grid grid-cols-4 gap-5 lg:grid-cols-5 xl:grid-cols-6">
                {Array.from({ length: 6 }).map((_, card) => (
                  <div key={card} className="space-y-2">
                    <div className="aspect-square w-full animate-pulse rounded-[7px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-3/4 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-1/2 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      ) : isError ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('homeUnableToLoad')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : t('commonCheckConnection')}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            {t('commonTryAgain')}
          </button>
        </div>
      ) : shelves.length === 0 ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-8 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('homeEmptyTitle')}
          </div>
          <p className="mx-auto mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
            {t('homeEmptyDesc')}
          </p>
          <button
            type="button"
            onClick={() => {
              setActiveSection('search');
              window.setTimeout(() => window.dispatchEvent(new Event('bitchord:focus-search')), 30);
            }}
            className="mt-5 inline-flex items-center gap-2 rounded-full bg-[var(--keyColorBG)] px-5 py-2 type-body-emphasized text-white transition-transform active:scale-95"
          >
            <Search size={15} />
            <span>{t('homeExploreMusic')}</span>
          </button>
        </div>
      ) : (
        <div>
          {shelves.map((shelf, idx) => (
            <CatalogShelfView key={`${shelf.title}-${idx}`} shelf={shelf} />
          ))}

          {isFetchingNextPage && (
            <div className="space-y-3.5 px-[var(--body-gutter)] pt-9">
              <div className="h-[22px] w-44 animate-pulse rounded-[4px] bg-[var(--skeleton-fill)]" />
              <div className="grid grid-cols-4 gap-5 lg:grid-cols-5 xl:grid-cols-6">
                {Array.from({ length: 6 }).map((_, card) => (
                  <div key={card} className="space-y-2">
                    <div className="aspect-square w-full animate-pulse rounded-[7px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-3/4 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                    <div className="h-3 w-1/2 animate-pulse rounded-[3px] bg-[var(--skeleton-fill)]" />
                  </div>
                ))}
              </div>
            </div>
          )}

          {hasNextPage && <div ref={loadMoreRef} className="h-6" aria-hidden="true" />}
        </div>
      )}
    </div>
  );
}
</file>

<file path="ui/src/components/RightSidePanel.tsx">
import { memo, useCallback, useEffect, useRef, useState } from 'react';
import { Check, Disc3, Infinity as InfinityIcon, MoreHorizontal, RefreshCw, X } from 'lucide-react';
import { LyricsView } from '@/components/LyricsView';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatTimeMs, type QueueTier, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface IndexedTrack {
  track: Track;
  index: number;
}

const CROSSFADE_CHOICES = [0, 3, 6, 9, 12] as const;

export const QueueListView = memo(function QueueListView({
  compact = false,
  onClosePanel,
}: {
  compact?: boolean;
  onClosePanel?: () => void;
}) {
  const { t } = useI18n();
  const queue = usePlayerStore((s) => s.queue);
  const crossfadeSeconds = usePlayerStore((s) => s.playback.crossfadeSeconds);
  const jumpToQueue = usePlayerStore((s) => s.jumpToQueue);
  const removeFromQueue = usePlayerStore((s) => s.removeFromQueue);
  const clearManualQueue = usePlayerStore((s) => s.clearManualQueue);
  const setAutoplay = usePlayerStore((s) => s.setAutoplay);
  const refreshAutoplay = usePlayerStore((s) => s.refreshAutoplay);
  const changeCrossfade = usePlayerStore((s) => s.changeCrossfade);

  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement | null>(null);

  const closeMenu = useCallback(() => setMenuOpen(false), []);

  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [menuOpen]);

  const curIdx = queue.currentIndex ?? -1;
  const currentTrack = curIdx >= 0 ? queue.tracks[curIdx] : null;
  const autoplayEnabled = queue.autoplayEnabled ?? true;

  const upcoming: IndexedTrack[] = queue.tracks
    .map((track, index) => ({ track, index }))
    .filter(({ index, track }) => {
      if (index <= curIdx) return false;
      if (track.queueTier === 'AUTOPLAY' && !autoplayEnabled) return false;
      return true;
    });

  const byTier = (tier: QueueTier) => upcoming.filter((item) => item.track.queueTier === tier);
  const userQueue = byTier('USER_QUEUE');
  const contextQueue = byTier('CONTEXT');
  const autoplayQueue = autoplayEnabled ? byTier('AUTOPLAY') : [];

  const playingFrom =
    queue.playingFrom ??
    currentTrack?.playbackSource ??
    currentTrack?.albumName ??
    currentTrack?.title ??
    null;

  const renderRow = ({ track, index }: IndexedTrack) => (
    <li
      key={track.queueEntryId ?? `${track.videoId}-${index}`}
      onClick={() => jumpToQueue(index)}
      className="group/row relative grid h-[55px] cursor-pointer grid-cols-[40px_minmax(0,1fr)_40px] items-center gap-x-3 rounded-[6px] px-2.5 [contain:layout_style] hover:bg-[var(--systemQuinary)]"
    >
      <div className="relative size-10">
        <div className="artwork-stroke relative size-10 overflow-hidden rounded-[5px] bg-[var(--genericJoeColor)]">
          {track.thumbnailUrl ? (
            <img
              src={sizedArtwork(track.thumbnailUrl, 80) ?? track.thumbnailUrl}
              alt={track.title}
              referrerPolicy="no-referrer"
              className="size-full object-cover"
            />
          ) : (
            <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
              <Disc3 size={16} />
            </div>
          )}
        </div>
        {track.queueEntryId && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              removeFromQueue(track.queueEntryId!);
            }}
            aria-label={`Remove ${track.title}`}
            className="absolute -top-1.5 -left-1.5 hidden size-[22px] place-items-center rounded-full bg-[var(--opaqueShelfBG)] text-[var(--systemPrimary)] shadow-[0_1px_3px_#0006] group-hover/row:grid"
          >
            <X size={12} strokeWidth={3} />
          </button>
        )}
      </div>

      <div className="flex min-w-0 flex-col text-start">
        <span className="truncate type-body text-[var(--systemPrimary)]">{track.title}</span>
        <span className="truncate type-body text-[var(--systemSecondary)]">{track.artist}</span>
      </div>

      <span className="justify-self-end type-body tabular-nums text-[var(--systemSecondary)]">
        {track.durationMs ? formatTimeMs(track.durationMs) : ''}
      </span>
    </li>
  );

  return (
    <div className="flex h-full flex-col">
      <div className={`flex shrink-0 items-center gap-2 px-5 pb-3 ${compact ? 'pt-[23px]' : 'pt-5'}`}>
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <h3 className="type-title-2-emphasized text-[var(--systemPrimary)]">Up Next</h3>
          {playingFrom && (
            <p className="truncate type-callout text-[var(--systemSecondary)]">
              Playing from {playingFrom}
            </p>
          )}
        </div>

        {userQueue.length > 0 && (
          <button
            type="button"
            onClick={clearManualQueue}
            className="mr-1 type-title-3 text-[var(--keyColor)] hover:underline"
          >
            {t('commonClear')}
          </button>
        )}

        <button
          type="button"
          onClick={() => setAutoplay(!autoplayEnabled)}
          aria-label="AutoPlay"
          aria-pressed={autoplayEnabled}
          title="AutoPlay: keep playing similar music when the queue ends"
          className={`grid size-8 flex-none place-items-center rounded-full transition-colors duration-100 ${
            autoplayEnabled
              ? 'bg-[#fa2d48]/20 text-[#fa2d48] hover:bg-[#fa2d48]/30'
              : 'bg-[var(--systemQuinary)] text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)] hover:text-[var(--systemPrimary)]'
          }`}
        >
          <InfinityIcon size={18} strokeWidth={2.2} />
        </button>

        <div ref={menuRef} className="relative flex-none">
          <button
            type="button"
            onClick={() => setMenuOpen((prev) => !prev)}
            aria-label="Playback options"
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            className="grid size-8 flex-none place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors duration-100 hover:bg-[var(--systemQuaternary)]"
          >
            <MoreHorizontal size={18} />
          </button>

          {menuOpen && (
            <div
              role="menu"
              aria-label="Playback options"
              className="glass-material shadow-glass absolute right-0 top-10 z-50 w-48 overflow-hidden rounded-[10px] border border-[var(--labelDivider)] py-1.5"
            >
              <div className="px-3 py-1 text-[11px] font-semibold tracking-wide text-[var(--systemSecondary)] uppercase">
                Crossfade
              </div>
              {CROSSFADE_CHOICES.map((seconds) => {
                const isSelected = Math.round(crossfadeSeconds) === seconds;
                return (
                  <button
                    key={seconds}
                    type="button"
                    role="menuitemradio"
                    aria-checked={isSelected}
                    onClick={() => {
                      closeMenu();
                      void changeCrossfade(seconds);
                    }}
                    className="flex w-full items-center justify-between px-3 py-1.5 text-left type-callout text-[var(--systemPrimary)] hover:bg-[var(--systemQuinary)]"
                  >
                    <span>{seconds === 0 ? 'Off' : `${seconds} seconds`}</span>
                    {isSelected && <Check size={14} className="text-[#fa2d48]" />}
                  </button>
                );
              })}

              {autoplayEnabled && currentTrack && (
                <>
                  <div className="my-1 border-t border-[var(--labelDivider)]" />
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      closeMenu();
                      void refreshAutoplay();
                    }}
                    className="flex w-full items-center gap-2 px-3 py-1.5 text-left type-callout text-[var(--systemPrimary)] hover:bg-[var(--systemQuinary)]"
                  >
                    <RefreshCw size={13} />
                    <span>Refresh AutoPlay</span>
                  </button>
                </>
              )}

              {onClosePanel && (
                <>
                  <div className="my-1 border-t border-[var(--labelDivider)]" />
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      closeMenu();
                      onClosePanel();
                    }}
                    className="flex w-full items-center gap-2 px-3 py-1.5 text-left type-callout text-[var(--systemSecondary)] hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]"
                  >
                    <X size={13} />
                    <span>{t('queueClosePanel')}</span>
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      </div>

      {upcoming.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 pb-20 text-center type-callout text-[var(--systemSecondary)]">
          <p className="type-callout-emphasized text-[var(--systemPrimary)]">Nothing in Up Next</p>
          <p>
            {autoplayEnabled && queue.repeatMode === 'off' && curIdx >= 0
              ? 'AutoPlay is finding similar music.'
              : 'Songs you play next appear here.'}
          </p>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-2.5 pb-[120px] [scrollbar-width:thin]">
          {userQueue.length > 0 && (
            <div className="mb-2">
              <ol className="flex flex-col">{userQueue.map(renderRow)}</ol>
            </div>
          )}

          {contextQueue.length > 0 && (
            <div className="mb-2">
              {userQueue.length > 0 && (
                <h4 className="mx-2.5 mt-3 mb-1 type-callout-emphasized text-[var(--systemSecondary)]">
                  {playingFrom
                    ? t('queueContinueFrom', { source: playingFrom })
                    : t('queueContinuePlaying')}
                </h4>
              )}
              <ol className="flex flex-col">{contextQueue.map(renderRow)}</ol>
            </div>
          )}

          {autoplayEnabled && autoplayQueue.length > 0 && (
            <div className="mt-[18px]">
              <h4 className="mx-2.5 mb-0.5 flex items-center gap-1.5 type-callout-emphasized text-[var(--systemPrimary)]">
                <InfinityIcon size={14} strokeWidth={2.4} /> AutoPlay
              </h4>
              <p className="mx-2.5 mb-2 type-callout text-[var(--systemSecondary)]">
                Similar music, from YouTube Music&apos;s radio.
              </p>
              <ol className="flex flex-col">{autoplayQueue.map(renderRow)}</ol>
            </div>
          )}
        </div>
      )}
    </div>
  );
});

export const RightSidePanel = memo(function RightSidePanel() {
  const { t } = useI18n();
  const sidePanel = usePlayerStore((s) => s.sidePanel);
  const setSidePanel = usePlayerStore((s) => s.setSidePanel);

  if (!sidePanel) return null;

  return (
    <aside
      aria-label={sidePanel === 'queue' ? 'Up Next' : t('playerLyrics')}
      className="glass-material shadow-glass animate-slide-in absolute inset-y-0 right-0 z-30 flex w-[var(--side-panel-width)] flex-col border-l border-[var(--labelDivider)]"
    >
      {sidePanel === 'lyrics' ? (
        <>
          <div className="flex shrink-0 items-center justify-between gap-2 px-5 pt-5 pb-3">
            <h3 className="type-title-2-emphasized text-[var(--systemPrimary)]">
              {t('playerLyrics')}
            </h3>
            <button
              type="button"
              onClick={() => setSidePanel(null)}
              aria-label={t('queueClosePanel')}
              className="grid size-8 flex-none place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
            >
              <X size={15} strokeWidth={2.2} />
            </button>
          </div>
          <div className="min-h-0 flex-1 overflow-hidden">
            <LyricsView variant="panel" />
          </div>
        </>
      ) : (
        <div className="min-h-0 flex-1 overflow-hidden">
          <QueueListView compact onClosePanel={() => setSidePanel(null)} />
        </div>
      )}
    </aside>
  );
});
</file>

<file path="ui/src/components/SearchView.tsx">
import { useEffect, useMemo, useState } from 'react';
import { Disc3 } from 'lucide-react';
import {
  CircleArtistCard,
  ClickableArtists,
  SquareCatalogCard,
} from '@/components/CatalogShelfView';
import { ExplicitBadge, PauseIcon, PlayIcon } from '@/components/icons/Transport';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { TrackActionMenu } from '@/components/TrackActionMenu';
import { useMoodsAndGenresQuery, useSearchCatalogQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n, type I18nKey } from '@/lib/i18n';
import {
  formatTimeMs,
  type MoodCategory,
  type MoodCategoryGroup,
  type SearchFilter,
  type Track,
} from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const MUSIC_FILTERS: Array<{ id: SearchFilter; labelKey: I18nKey }> = [
  { id: 'songs', labelKey: 'commonSongs' },
  { id: 'albums', labelKey: 'commonAlbums' },
  { id: 'artists', labelKey: 'commonArtists' },
  { id: 'playlists', labelKey: 'commonPlaylists' },
];

const FALLBACK_MOOD_GROUPS: MoodCategoryGroup[] = [
  {
    title: 'Moods & moments',
    items: [
      { title: 'Chill', color: '#8fa8d8', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Commute', color: '#eab308', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Energize', color: '#facc15', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Feel good', color: '#86efac', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Focus', color: '#cbd5e1', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Gaming', color: '#a1a1aa', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Party', color: '#c084fc', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Romance', color: '#ef4444', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Sad', color: '#94a3b8', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Sleep', color: '#818cf8', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Workout', color: '#fb923c', browseId: 'FEmusic_moods_and_genres_category', params: null },
    ],
  },
  {
    title: 'Genres',
    items: [
      { title: 'Pop', color: '#f43f5e', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Hip-Hop', color: '#f97316', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'R&B & Soul', color: '#a855f7', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Indie & Alternative', color: '#14b8a6', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Rock', color: '#dc2626', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'K-Pop', color: '#ec4899', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Electronic', color: '#3b82f6', browseId: 'FEmusic_moods_and_genres_category', params: null },
      { title: 'Jazz', color: '#d97706', browseId: 'FEmusic_moods_and_genres_category', params: null },
    ],
  },
];

/**
 * Single 16:9 Moods & Genres tile matching BitChord Web (`CategoryTiles.tsx`):
 * - Smooth `color` gradient fallback when `thumbnailUrl` is missing, loading, or fails.
 * - Grayscale cover art with `mix-blend-multiply` + `mix-blend-screen` duotone tint
 *   and bottom contrast scrim so the category title stays crisp.
 * - Solid 4px vertical accent bar on the left edge.
 */
function MoodCategoryTile({
  cat,
  onClick,
}: {
  cat: MoodCategory;
  onClick: (cat: MoodCategory) => void;
}) {
  const [imgLoaded, setImgLoaded] = useState(false);
  const [imgError, setImgError] = useState(false);

  const coverUrl = cat.thumbnailUrl?.trim() || null;

  useEffect(() => {
    setImgLoaded(false);
    setImgError(false);
  }, [coverUrl]);

  const showCover = Boolean(coverUrl && !imgError);
  const fadeStyle: React.CSSProperties = {
    opacity: imgLoaded ? 1 : 0,
    transition: 'opacity 300ms ease',
  };

  return (
    <li className="[content-visibility:auto] [contain-intrinsic-size:auto_160px]">
      <button
        type="button"
        onClick={() => onClick(cat)}
        style={
          {
            '--tile-color': cat.color,
            background: `radial-gradient(120% 90% at 100% 0%, color-mix(in srgb, ${cat.color} 70%, #ffffff) 0%, transparent 70%), linear-gradient(160deg, ${cat.color}, color-mix(in srgb, ${cat.color} 55%, #000000))`,
          } as React.CSSProperties
        }
        className="relative isolate flex aspect-video w-full items-end overflow-hidden rounded-[var(--radius-artwork-large)] px-3.5 py-3 text-left text-white [contain:layout_style_paint] transition-transform duration-200 ease-[var(--ease-out-panel)] hover:scale-[1.015] active:scale-[0.99]"
      >
        {showCover && (
          <>
            <img
              src={coverUrl!}
              alt=""
              referrerPolicy="no-referrer"
              loading="lazy"
              decoding="async"
              draggable={false}
              onLoad={() => setImgLoaded(true)}
              onError={() => setImgError(true)}
              className="pointer-events-none absolute inset-0 size-full object-cover grayscale contrast-[1.05]"
              style={{ ...fadeStyle, objectPosition: '50% 25%' }}
            />
            <span
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 mix-blend-multiply"
              style={{
                ...fadeStyle,
                background: 'color-mix(in srgb, var(--tile-color) 68%, #ffffff)',
              }}
            />
            <span
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 mix-blend-screen"
              style={{
                ...fadeStyle,
                background: 'color-mix(in srgb, var(--tile-color) 32%, #000000)',
              }}
            />
          </>
        )}
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 bottom-0 h-3/5 bg-[linear-gradient(to_top,rgba(0,0,0,0.45),transparent)]"
        />
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 left-0 w-[4px]"
          style={{ background: 'var(--tile-color)' }}
        />
        <span className="relative pl-1 type-title-2-emphasized [text-shadow:0_1px_8px_rgba(0,0,0,0.35)]">
          {cat.title}
        </span>
      </button>
    </li>
  );
}

/**
 * Search view:
 * - Landing: Moods & Genres 16:9 CategoryTiles (from FEmusic_moods_and_genres)
 * - Active query (submitted from the permanent Global TopSearchBar): Songs-first results
 *   with scope tabs: Songs, Albums, Artists, Playlists.
 */
export function SearchView() {
  const { t } = useI18n();
  const searchQuery = usePlayerStore((s) => s.searchQuery);
  const submitSearch = usePlayerStore((s) => s.submitSearch);
  const openBrowseCategory = usePlayerStore((s) => s.openBrowseCategory);
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const playbackStatus = usePlayerStore((s) => s.playback.status);
  const isPlayingNow = playbackStatus === 'playing' || playbackStatus === 'buffering';

  const [filter, setFilter] = useState<SearchFilter>('songs');
  const [openMenuKey, setOpenMenuKey] = useState<string | null>(null);

  // Always default to Songs whenever a new search query is submitted from TopSearchBar
  useEffect(() => {
    setFilter('songs');
  }, [searchQuery]);

  const { data: moodGroupsData, isLoading: moodsLoading } = useMoodsAndGenresQuery();
  const moodGroups = useMemo(() => {
    const raw =
      moodGroupsData && moodGroupsData.length > 0 ? moodGroupsData : FALLBACK_MOOD_GROUPS;
    return raw.filter((group) => {
      const normalized = group.title.trim().toLowerCase();
      return normalized !== 'for you' && normalized !== 'untuk anda';
    });
  }, [moodGroupsData]);

  const {
    data: catalog,
    isLoading,
    isError,
    error,
    refetch,
  } = useSearchCatalogQuery(searchQuery, filter);

  const tracks = useMemo(() => (catalog?.tracks ?? []).filter((t) => !t.isVideo), [catalog]);
  const albums = useMemo(() => catalog?.albums ?? [], [catalog]);
  const artists = useMemo(() => catalog?.artists ?? [], [catalog]);
  const playlists = useMemo(() => catalog?.playlists ?? [], [catalog]);

  const hasCurrentResults =
    filter === 'songs'
      ? tracks.length > 0
      : filter === 'albums'
        ? albums.length > 0
        : filter === 'artists'
          ? artists.length > 0
          : playlists.length > 0;

  const handleCategoryClick = (cat: MoodCategory) => {
    if (cat.params && cat.browseId) {
      openBrowseCategory(cat.browseId, { params: cat.params, title: cat.title });
    } else {
      submitSearch(cat.title);
    }
  };

  if (!searchQuery) {
    return (
      <div>
        {moodsLoading && !moodGroupsData ? (
          <div className="mx-[var(--body-gutter)] mt-8 mb-8 grid grid-cols-2 gap-5 sm:grid-cols-3 lg:grid-cols-4">
            {Array.from({ length: 12 }).map((_, i) => (
              <div
                key={i}
                className="aspect-video animate-pulse rounded-[var(--radius-artwork-large)] bg-[var(--skeleton-fill)]"
              />
            ))}
          </div>
        ) : (
          <div>
            {moodGroups.map((group) => (
              <section key={group.title} className="pt-3" aria-label={group.title}>
                <h2 className="mx-[var(--body-gutter)] type-title-2-emphasized text-[var(--systemPrimary)]">
                  {group.title || t('searchBrowseCategories')}
                </h2>
                <ul className="mx-[var(--body-gutter)] mt-3 mb-8 grid grid-cols-4 gap-5 max-lg:grid-cols-3 max-[607px]:grid-cols-2 max-[607px]:gap-2.5">
                  {group.items.map((cat) => (
                    <MoodCategoryTile
                      key={`${group.title}-${cat.title}-${cat.params ?? ''}`}
                      cat={cat}
                      onClick={handleCategoryClick}
                    />
                  ))}
                </ul>
              </section>
            ))}
          </div>
        )}
      </div>
    );
  }

  return (
    <div>
      {/* Segmented Scope Filter Bar: Songs, Albums, Artists, Playlists */}
      <div className="mx-[var(--body-gutter)] mt-1 mb-5 flex flex-wrap items-center gap-2">
        <div
          className="inline-flex gap-0.5 rounded-[9px] bg-[var(--segmentedControlBG)] p-0.5"
          role="group"
          aria-label={t('searchFilterAria')}
        >
          {MUSIC_FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              aria-pressed={filter === f.id}
              onClick={() => setFilter(f.id)}
              className="rounded-[7px] px-3 py-[3px] type-callout-emphasized text-[var(--systemSecondary)] transition-colors aria-pressed:bg-[var(--segmentedControlSelectedBG)] aria-pressed:text-[var(--systemPrimary)] aria-pressed:shadow-[0_1px_3px_rgb(0_0_0/0.12)]"
            >
              {t(f.labelKey)}
            </button>
          ))}
        </div>
      </div>

      {isLoading ? (
        filter === 'songs' ? (
          <div className="mx-[var(--body-gutter)] space-y-1.5 pt-1">
            {Array.from({ length: 10 }).map((_, i) => (
              <div
                key={i}
                className="flex h-[54px] items-center gap-3 rounded-[8px] bg-[var(--systemQuinary)]/60 px-2"
              >
                <div className="size-10 animate-pulse rounded-[5px] bg-[var(--skeleton-fill)]" />
                <div className="flex-1 space-y-1.5">
                  <div className="h-3.5 w-52 animate-pulse rounded bg-[var(--skeleton-fill)]" />
                  <div className="h-3 w-36 animate-pulse rounded bg-[var(--skeleton-fill)]" />
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div className="mx-[var(--body-gutter)] grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 pt-1">
            {Array.from({ length: 10 }).map((_, i) => (
              <div key={i} className="space-y-2">
                <div
                  className={`aspect-square w-full animate-pulse bg-[var(--skeleton-fill)] ${
                    filter === 'artists' ? 'rounded-full' : 'rounded-[7px]'
                  }`}
                />
                <div className="h-3.5 w-3/4 animate-pulse rounded bg-[var(--skeleton-fill)]" />
                <div className="h-3 w-1/2 animate-pulse rounded bg-[var(--skeleton-fill)]" />
              </div>
            ))}
          </div>
        )
      ) : isError ? (
        <div className="mx-[var(--body-gutter)] mt-6 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('searchFailed')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {error instanceof Error ? error.message : t('searchUnableToReach')}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            {t('commonTryAgain')}
          </button>
        </div>
      ) : !hasCurrentResults ? (
        <div className="mx-[var(--body-gutter)] py-20 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('searchNoResults')}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {t('searchNoResultsDesc', { query: searchQuery })}
          </p>
        </div>
      ) : (
        <div>
          {filter === 'songs' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Songs">
              <div className="divide-y divide-[var(--labelDivider)]/60 border-t border-b border-[var(--labelDivider)]/60">
                {tracks.map((track: Track, idx: number) => {
                  const rowKey = `${track.videoId}-${idx}`;
                  const isCurrent = currentVideoId === track.videoId;
                  const rowPlaying = isCurrent && isPlayingNow;
                  const isMenuOpen = openMenuKey === rowKey;
                  return (
                    <div
                      key={rowKey}
                      onClick={() => (isCurrent ? togglePlayPause() : playTrackNow(track))}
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
                        <div className="absolute inset-0 grid place-items-center bg-[var(--lockupHoverBGColor)] text-white opacity-0 transition-opacity duration-100 ease-in group-hover/row:opacity-100">
                          {rowPlaying ? <PauseIcon size={17} /> : <PlayIcon size={17} />}
                        </div>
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

                      <div className="w-12 text-right type-body tabular-nums text-[var(--systemSecondary)]">
                        {track.durationMs ? formatTimeMs(track.durationMs) : '—'}
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {filter === 'albums' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Albums">
              <ul className="grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-5 min-[1580px]:grid-cols-6">
                {albums.map((album) => (
                  <li key={`search-album-${album.id}`}>
                    <SquareCatalogCard item={album} />
                  </li>
                ))}
              </ul>
            </section>
          )}

          {filter === 'artists' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Artists">
              <ul className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-6">
                {artists.map((artist) => (
                  <li key={`search-artist-${artist.id}`}>
                    <CircleArtistCard item={artist} />
                  </li>
                ))}
              </ul>
            </section>
          )}

          {filter === 'playlists' && (
            <section className="mx-[var(--body-gutter)]" aria-label="Playlists">
              <ul className="grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-x-5 gap-y-6 min-[1260px]:grid-cols-5 min-[1580px]:grid-cols-6">
                {playlists.map((playlist) => (
                  <li key={`search-playlist-${playlist.id}`}>
                    <SquareCatalogCard item={playlist} />
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      )}
    </div>
  );
}
</file>

<file path="ui/src/components/StatsForNerdsPopover.tsx">
import { useEffect, useState } from 'react';
import {
  Activity,
  AudioWaveform,
  Disc3,
  Loader2,
  Radio,
  ShieldCheck,
  Sparkles,
  X,
} from 'lucide-react';
import { useAddonsQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import {
  extractErrorMessage,
  formatAudioBadge,
  switchCurrentTrackToYoutube,
  upgradeCurrentTrackToLossless,
  type IpcError,
} from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function formatUpgradeError(
  err: unknown,
  unavailableMsg: string,
  failedMsg: string,
): { message: string; isUnavailable: boolean } {
  const ipc = err && typeof err === 'object' ? (err as Partial<IpcError>) : null;
  const raw =
    typeof ipc?.message === 'string' && ipc.message.trim().length > 0
      ? ipc.message
      : extractErrorMessage(err);

  const cleaned = raw
    .replace(/^(?:ADDON_ERROR|LOSSLESS_UNAVAILABLE):\s*/i, '')
    .replace(/^Add-on protocol error:\s*/i, '')
    .replace(/^(?:[A-Z0-9_]+:\s*)+/, '')
    .trim();

  const lower = cleaned.toLowerCase();
  const isUnavailable =
    ipc?.code === 'LOSSLESS_UNAVAILABLE' ||
    lower.includes('tidak tersedia') ||
    lower.includes('no matching lossless') ||
    lower.includes('not found');

  return {
    message: cleaned || (isUnavailable ? unavailableMsg : failedMsg),
    isUnavailable,
  };
}

export function StatsForNerdsPopover() {
  const { t } = useI18n();
  const statsOpen = usePlayerStore((s) => s.statsOpen);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);
  const playback = usePlayerStore((s) => s.playback);
  const applyAudioFormatChanged = usePlayerStore((s) => s.applyAudioFormatChanged);
  const { data: addons = [] } = useAddonsQuery();
  const [switchingTarget, setSwitchingTarget] = useState<'youtube' | 'lossless' | null>(null);
  const [switchError, setSwitchError] = useState<string | null>(null);
  const [unavailableTrackId, setUnavailableTrackId] = useState<string | null>(null);

  const trackId = playback.currentTrack?.videoId ?? null;
  const isLossless = playback.audioFormat?.isLossless ?? false;

  useEffect(() => {
    setSwitchError(null);
  }, [statsOpen, trackId, isLossless]);

  useEffect(() => {
    if (!trackId || isLossless) {
      setUnavailableTrackId(null);
    }
  }, [trackId, isLossless]);

  if (!statsOpen) return null;

  const fmt = playback.audioFormat;
  const badge = formatAudioBadge(fmt);
  const hasEnabledAddons = addons.some((addon) => addon.enabled);
  const isUnavailableForTrack = Boolean(trackId && unavailableTrackId === trackId);
  const isSwitching = switchingTarget !== null;

  const handleSelectLossless = async () => {
    if (isSwitching || isLossless || !hasEnabledAddons) return;
    setSwitchingTarget('lossless');
    setSwitchError(null);
    setUnavailableTrackId(null);
    try {
      const upgraded = await upgradeCurrentTrackToLossless(true);
      applyAudioFormatChanged(upgraded);
      setUnavailableTrackId(null);
    } catch (err) {
      const parsed = formatUpgradeError(
        err,
        t('statsLosslessUnavailable'),
        t('statsLosslessFailed'),
      );
      setSwitchError(parsed.message);
      if (parsed.isUnavailable && trackId) {
        setUnavailableTrackId(trackId);
      }
    } finally {
      setSwitchingTarget(null);
    }
  };

  const handleSelectYoutube = async () => {
    if (isSwitching || !isLossless) return;
    setSwitchingTarget('youtube');
    setSwitchError(null);
    try {
      const switched = await switchCurrentTrackToYoutube();
      applyAudioFormatChanged(switched);
    } catch (err) {
      setSwitchError(extractErrorMessage(err));
    } finally {
      setSwitchingTarget(null);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/25 pb-24"
      onClick={() => setStatsOpen(false)}
    >
      <div
        role="dialog"
        aria-label={t('statsTitle')}
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass w-[360px] rounded-[14px] p-4 text-[var(--systemPrimary)]"
      >
        <div className="flex items-center justify-between border-b border-[var(--labelDivider)] pb-2.5">
          <div className="flex items-center gap-2">
            <Activity className="h-4 w-4 text-[var(--keyColor)]" />
            <span className="text-[13px] font-bold">{t('statsTitle')}</span>
          </div>
          <button
            type="button"
            onClick={() => setStatsOpen(false)}
            aria-label={t('statsClose')}
            className="rounded-full p-1 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        {!fmt ? (
          <div className="py-6 text-center text-[12px] text-[var(--systemSecondary)]">
            {t('statsNoTelemetry')}
          </div>
        ) : (
          <div className="mt-3 space-y-3">
            <div className="flex items-center justify-between rounded-[10px] bg-[var(--systemQuinary)] px-3 py-2">
              <div className="flex items-center gap-2">
                <AudioWaveform className="h-4 w-4 text-[var(--keyColor)]" />
                <span className="tabular-nums text-[12px] font-bold">{badge}</span>
              </div>
              {fmt.isHiRes ? (
                <span className="rounded-full bg-[var(--keyColor)]/20 px-2 py-0.5 text-[10px] font-bold text-[var(--keyColor)]">
                  HI-RES LOSSLESS
                </span>
              ) : fmt.isLossless ? (
                <span className="rounded-full bg-[var(--systemGreen)]/20 px-2 py-0.5 text-[10px] font-bold text-[var(--systemGreen)]">
                  LOSSLESS
                </span>
              ) : (
                <span className="rounded-full bg-[var(--systemQuaternary)] px-2 py-0.5 text-[10px] font-semibold text-[var(--systemSecondary)]">
                  LOSSY
                </span>
              )}
            </div>

            <dl className="grid grid-cols-2 gap-x-4 gap-y-2.5 text-[12px]">
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsCodec')}</dt>
                <dd className="mt-0.5 font-semibold uppercase">{fmt.codec}</dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsSource')}</dt>
                <dd className="mt-0.5 truncate font-semibold" title={fmt.sourceName}>
                  {fmt.sourceName}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsSampleRate')}</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.sampleRateHz ? `${(fmt.sampleRateHz / 1000).toFixed(1).replace(/\.0$/, '')} kHz` : '—'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsBitDepth')}</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.bitDepth ? `${fmt.bitDepth}-bit` : 'Float32'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsBitrate')}</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.bitrateKbps ? `${fmt.bitrateKbps} kbps` : '—'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsChannels')}</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.channels ? `${fmt.channels} ch` : '2 ch'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsDspCrossfade')}</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {playback.crossfadeSeconds > 0
                    ? `${playback.crossfadeSeconds.toFixed(1)}s Equal-Power`
                    : t('statsZeroTouch')}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">{t('statsOutputPipeline')}</dt>
                <dd className="mt-0.5 flex items-center gap-1 font-semibold">
                  <ShieldCheck className="h-3.5 w-3.5 text-[var(--systemGreen)]" />
                  <span>WASAPI Lock-Free</span>
                </dd>
              </div>
            </dl>

            {playback.currentTrack && playback.currentTrack.videoId.startsWith('local:') && (
              <div className="flex items-center justify-between rounded-[10px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-3 py-2 text-[11px]">
                <span className="font-semibold text-[var(--systemPrimary)]">
                  {t('statsNativeLocalStream')}
                </span>
                <span className="text-[var(--systemSecondary)]">{fmt.sourceName}</span>
              </div>
            )}

            {playback.currentTrack && !playback.currentTrack.videoId.startsWith('local:') && (
              <div className="space-y-2 border-t border-[var(--labelDivider)] pt-2.5">
                <div className="flex items-center justify-between text-[11px]">
                  <span className="font-semibold text-[var(--systemSecondary)]">
                    {t('statsSelectQuality')}
                  </span>
                  <span className="text-[10.5px] text-[var(--systemTertiary)]">
                    {t('statsSwitchSeamless')}
                  </span>
                </div>

                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    disabled={isSwitching || !isLossless}
                    onClick={handleSelectYoutube}
                    aria-pressed={!isLossless}
                    className={`flex flex-col items-start rounded-[10px] border px-3 py-2 text-left transition-colors ${
                      !isLossless
                        ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/15 text-[var(--systemPrimary)]'
                        : 'border-[var(--labelDivider)] bg-[var(--systemQuinary)] text-[var(--systemSecondary)] hover:border-[var(--systemTertiary)] hover:text-[var(--systemPrimary)] disabled:opacity-60'
                    }`}
                  >
                    <span className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--systemPrimary)]">
                      {switchingTarget === 'youtube' ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--keyColor)]" />
                      ) : (
                        <Radio className="h-3.5 w-3.5 text-[var(--keyColor)]" />
                      )}
                      <span>YouTube Music</span>
                    </span>
                    <span className="mt-0.5 text-[10.5px] text-[var(--systemSecondary)]">
                      {t('statsYtmOriginal')}
                    </span>
                  </button>

                  <button
                    type="button"
                    disabled={isSwitching || isLossless || !hasEnabledAddons}
                    onClick={handleSelectLossless}
                    aria-pressed={isLossless}
                    className={`flex flex-col items-start rounded-[10px] border px-3 py-2 text-left transition-colors ${
                      isLossless
                        ? 'border-[var(--systemGreen)] bg-[var(--systemGreen)]/15 text-[var(--systemPrimary)]'
                        : !hasEnabledAddons
                          ? 'cursor-not-allowed border-[var(--labelDivider)] bg-[var(--systemQuinary)]/60 text-[var(--systemTertiary)] opacity-70'
                          : 'border-[var(--labelDivider)] bg-[var(--systemQuinary)] text-[var(--systemSecondary)] hover:border-[var(--systemTertiary)] hover:text-[var(--systemPrimary)] disabled:opacity-60'
                    }`}
                  >
                    <span className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--systemPrimary)]">
                      {switchingTarget === 'lossless' ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--systemGreen)]" />
                      ) : (
                        <Sparkles className="h-3.5 w-3.5 text-[var(--systemGreen)]" />
                      )}
                      <span>Lossless</span>
                    </span>
                    <span className="mt-0.5 text-[10.5px] text-[var(--systemSecondary)]">
                      {!hasEnabledAddons
                        ? t('statsEnableAddonFirst')
                        : isUnavailableForTrack
                          ? t('statsRetryFlac')
                          : t('statsFlacHiRes')}
                    </span>
                  </button>
                </div>

                {switchError && !isUnavailableForTrack && (
                  <p className="text-[11px] leading-snug text-[#ff6961]">{switchError}</p>
                )}
                {switchError && isUnavailableForTrack && (
                  <p className="text-[11px] leading-snug text-[var(--systemSecondary)]">
                    {switchError}
                  </p>
                )}
              </div>
            )}

            {playback.currentTrack && (
              <div className="flex items-center gap-2 border-t border-[var(--labelDivider)] pt-2.5 text-[11px] text-[var(--systemTertiary)]">
                <Disc3 className="h-3.5 w-3.5 shrink-0" />
                <span className="truncate">
                  {playback.currentTrack.title} — {playback.currentTrack.artist}
                </span>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
</file>

<file path="ui/src/styles/global.css">
@import "tailwindcss";
@import "./tokens.css";

/* Match upstream web: hover isn't gated by (hover: hover). */
@custom-variant hover (&:hover);

@theme {
  --animate-menu-in: menu-in 0.12s ease-out;
  --animate-slide-in: slide-in var(--duration-panel) var(--ease-out-panel);
  --animate-fade: fade 0.15s ease-out;
  --animate-zoom: zoom 0.2s ease-out;
  --animate-fade-in: fade-in 0.4s ease;
  --animate-shimmer: shimmer 1.6s ease-in-out infinite;
  --animate-pill-wave: pill-wave 0.96s cubic-bezier(0.45, 0, 0.55, 1) infinite;
  --animate-skip-in: skip-in 0.52s var(--spring-soft) both;
  --animate-skip-mid: skip-mid 0.52s var(--spring-soft) both;
  --animate-skip-out: skip-out 0.42s ease-out both;
  --animate-repeat-spin: repeat-spin 0.58s var(--spring-hero) both;
  --animate-repeat-badge: repeat-badge 0.5s var(--spring-hero) 0.15s both;
  --animate-shuffle-draw: shuffle-draw 0.48s var(--ease-out-panel) both;
  --animate-shuffle-head: shuffle-head 0.42s var(--spring-hero) both;

  @keyframes menu-in {
    from {
      opacity: 0;
      transform: translate3d(0, 0, 0) scale(0.97);
    }
  }
  @keyframes slide-in {
    from {
      transform: translate3d(100%, 0, 0);
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes zoom {
    from {
      transform: translate3d(0, 0, 0) scale(0.97);
    }
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
  @keyframes shimmer {
    to {
      transform: translate3d(100%, 0, 0);
    }
  }
  @keyframes pill-wave {
    0%,
    100% {
      opacity: 0.42;
      transform: scaleY(0.38);
    }
    50% {
      opacity: 1;
      transform: scaleY(1);
    }
  }
  @keyframes skip-in {
    from {
      opacity: 0;
      transform: translate3d(-6px, 0, 0) scale(0.2);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }
  @keyframes skip-mid {
    from {
      transform: translate3d(0, 0, 0);
    }
    to {
      transform: translate3d(11.795px, 0, 0);
    }
  }
  @keyframes skip-out {
    from {
      opacity: 1;
      transform: translate3d(11.795px, 0, 0) scale(1);
    }
    to {
      opacity: 0;
      transform: translate3d(18px, 0, 0) scale(0.2);
    }
  }
  @keyframes repeat-spin {
    from {
      transform: rotate(-180deg);
    }
    to {
      transform: rotate(0deg);
    }
  }
  @keyframes repeat-badge {
    from {
      opacity: 0;
      transform: scale(0.2);
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }
  @keyframes shuffle-draw {
    from {
      stroke-dashoffset: 1;
    }
    to {
      stroke-dashoffset: 0;
    }
  }
  @keyframes shuffle-head {
    from {
      opacity: 0;
      transform: translate3d(-3px, 0, 0) scale(0.45);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }
}

@theme inline {
  --color-page: var(--pageBG);
  --color-primary: var(--systemPrimary);
  --color-secondary: var(--systemSecondary);
  --color-tertiary: var(--systemTertiary);
  --color-quaternary: var(--systemQuaternary);
  --color-quinary: var(--systemQuinary);
  --color-key: var(--keyColor);
  --color-key-bg: var(--keyColorBG);
  --color-divider: var(--labelDivider);
  --color-vibrant-divider: var(--vibrantDivider);
  --color-glass: var(--glassMaterialBackground);
  --color-thin-material: var(--systemStandardThinMaterialSover);
  --color-thick-material: var(--systemStandardThickMaterialSover);
  --color-header-material: var(--systemHeaderMaterialSover);
  --color-nav-selected: var(--navSidebarSelectedState);
  --color-tracklist-hover: var(--tracklistHoverColor);
  --color-shelf: var(--shelfBG);
  --color-opaque-shelf: var(--opaqueShelfBG);
  --color-lockup-hover: var(--lockupHoverBGColor);
  --color-joe: var(--genericJoeColor);
  --color-scrim: var(--modalScrimColor);
  --color-search-border: var(--searchBarBorderColor);
  --color-segmented: var(--segmentedControlBG);
  --color-segmented-selected: var(--segmentedControlSelectedBG);
  --color-pill: var(--button-pill-color);
  --color-pill-bg: var(--button-pill-background-color);
  --color-skeleton: var(--skeleton-fill);
  --color-skeleton-shimmer: var(--skeleton-shimmer);

  --radius-artwork-sm: var(--radius-artwork-small);
  --radius-artwork-md: var(--radius-artwork-medium);
  --radius-artwork-lg: var(--radius-artwork-large);
  --radius-nav: var(--radius-nav-item);
  --radius-row: var(--radius-track-row);
  --radius-pill: 1000px;

  --ease-panel: var(--ease-out-panel);
  --shadow-glass: 0 10px 40px var(--glassMaterialShadowColor);

  --type-header-emphasized: var(--header-emphasized);
  --type-large-title: var(--large-title);
  --type-large-title-emphasized: var(--large-title-emphasized);
  --type-title-1-emphasized: var(--title-1-emphasized);
  --type-title-2: var(--title-2);
  --type-title-2-emphasized: var(--title-2-emphasized);
  --type-title-3: var(--title-3);
  --type-title-3-emphasized: var(--title-3-emphasized);
  --type-body: var(--body);
  --type-body-emphasized: var(--body-emphasized);
  --type-body-tall: var(--body-tall);
  --type-headline: var(--headline);
  --type-body-reduced: var(--body-reduced);
  --type-callout: var(--callout);
  --type-callout-medium: var(--callout-medium);
  --type-callout-emphasized: var(--callout-emphasized);
  --type-subhead-emphasized: var(--subhead-emphasized);
  --type-caption-2: var(--caption-2);
  --type-footnote: var(--footnote);
}

@utility type-* {
  --tw-sort: font-family;
  font: --value(--type-*);
  font: --value([*]) var(--font-family);
}

@layer components {
  .glass-material {
    background-color: var(--glassMaterialBackground);
    -webkit-backdrop-filter: blur(22px) saturate(190%);
    backdrop-filter: blur(22px) saturate(190%);
  }

  .glass-pill {
    background-color: var(--glassMaterialBackground);
    -webkit-backdrop-filter: blur(22px) saturate(190%);
    backdrop-filter: blur(22px) saturate(190%);
    box-shadow: 0 10px 40px var(--glassMaterialShadowColor);
  }

  .glass-pill::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    box-shadow:
      inset 0.5px 0.5px 0 var(--glassMaterialInnerStroke),
      inset 0.5px -0.5px 0 var(--glassMaterialInnerStroke),
      inset -0.5px 0.5px 0 var(--glassMaterialInnerStroke),
      inset -0.5px -0.5px 0 var(--glassMaterialInnerStroke);
    opacity: var(--glassMaterialInnerStrokeAlpha);
  }

  .liquid-glass {
    position: relative;
    background-color: var(--systemStandardThickMaterialSover);
    background-image: linear-gradient(
      180deg,
      color-mix(in srgb, #fff 7%, transparent),
      color-mix(in srgb, #fff 1%, transparent) 45%,
      transparent
    );
    -webkit-backdrop-filter: blur(22px) saturate(190%);
    backdrop-filter: blur(22px) saturate(190%);
    box-shadow:
      inset 0 0.5px 0 color-mix(in srgb, #fff 38%, transparent),
      inset 0 -0.5px 0 color-mix(in srgb, #000 6%, transparent),
      0 10px 32px var(--glassMaterialShadowColor);
  }

  .liquid-glass::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    background: radial-gradient(
      120% 70% at 50% -20%,
      color-mix(in srgb, #fff 14%, transparent),
      transparent 60%
    );
    opacity: 0.45;
  }
}
@utility artwork-stroke {
  &::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    box-shadow:
      inset 0.5px 0.5px 0 var(--containerInnerStroke),
      inset 0.5px -0.5px 0 var(--containerInnerStroke),
      inset -0.5px 0.5px 0 var(--containerInnerStroke),
      inset -0.5px -0.5px 0 var(--containerInnerStroke);
    opacity: var(--containerInnerStrokeAlpha);
  }
}

html,
body,
#root {
  height: 100%;
  margin: 0;
  padding: 0;
  background: var(--pageBG);
  color: var(--systemPrimary);
  font: var(--body);
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  text-rendering: optimizeLegibility;
  overscroll-behavior: none;
  user-select: none;
  overflow: hidden;
}

::selection {
  background-color: rgba(var(--keyColor-rgb), 0.3);
}

button {
  cursor: pointer;
}

button:disabled {
  cursor: default;
}

.tabular-nums {
  font-variant-numeric: tabular-nums;
}

/* Preserved helper classes for existing desktop components */
.glass-surface {
  background: var(--glassMaterialBackground);
  backdrop-filter: saturate(220%) blur(16px);
  -webkit-backdrop-filter: saturate(220%) blur(16px);
  border: 1px solid rgba(255, 255, 255, 0.08);
}

.liquid-glass-thin {
  background: var(--systemStandardThinMaterialSover);
  backdrop-filter: saturate(180%) blur(16px);
  -webkit-backdrop-filter: saturate(180%) blur(16px);
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 6px 20px var(--glassMaterialShadowColor);
}

.lyrics-fade-mask {
  mask-image: linear-gradient(
    to bottom,
    transparent 0%,
    rgba(0, 0, 0, 1) 11%,
    rgba(0, 0, 0, 1) 86%,
    transparent 100%
  );
  -webkit-mask-image: linear-gradient(
    to bottom,
    transparent 0%,
    rgba(0, 0, 0, 1) 11%,
    rgba(0, 0, 0, 1) 86%,
    transparent 100%
  );
}

* {
  scrollbar-width: none;
}

*::-webkit-scrollbar {
  display: none;
}

.no-scrollbar::-webkit-scrollbar {
  display: none;
}

.no-scrollbar {
  scrollbar-width: none;
}

@keyframes interludePulse {
  0%, 80%, 100% {
    opacity: 0.35;
    transform: scale(0.86);
  }
  40% {
    opacity: 1;
    transform: scale(1.15);
  }
}

.interlude-dot {
  animation: interludePulse 1.5s infinite ease-in-out;
}

.interlude-dot:nth-child(2) {
  animation-delay: 0.22s;
}

.interlude-dot:nth-child(3) {
  animation-delay: 0.44s;
}

@media (prefers-contrast: more) {
  .glass-surface,
  .glass-pill,
  .glass-material,
  .liquid-glass,
  .liquid-glass-thin {
    backdrop-filter: none !important;
    -webkit-backdrop-filter: none !important;
    background: var(--solidSurfaceSecondary) !important;
  }
}

@media (prefers-reduced-motion: reduce) {
  *,
  *::before,
  *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
    scroll-behavior: auto !important;
  }
}
</file>

<file path="ui/src/styles/tokens.css">
/*
 * Design tokens ported directly from reference/BitChord-upstream/web/app/src/styles/tokens.css
 * with Windows 11 desktop TitleBar and backwards-compatible aliases preserved.
 */

:root {
  /* ---- Type ------------------------------------------------------------ */
  --font-family: 'DM Sans Variable', 'DM Sans', system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif;
  --font-sans: var(--font-family);
  --font-lyrics: 'SF Pro Display', var(--font-family);

  --header-emphasized: 700 34px / 40px var(--font-family);
  --large-title: 400 26px / 32px var(--font-family);
  --large-title-emphasized: 700 26px / 32px var(--font-family);
  --title-1-emphasized: 700 22px / 26px var(--font-family);
  --title-2: 400 17px / 22px var(--font-family);
  --title-2-emphasized: 700 17px / 22px var(--font-family);
  --title-3: 400 15px / 20px var(--font-family);
  --title-3-emphasized: 600 15px / 20px var(--font-family);
  --body: 400 13px / 16px var(--font-family);
  --body-emphasized: 600 13px / 16px var(--font-family);
  --body-tall: 400 13px / 18px var(--font-family);
  --headline: 700 13px / 16px var(--font-family);
  --body-reduced: 400 14px / 20px var(--font-family);
  --callout: 400 12px / 15px var(--font-family);
  --callout-medium: 500 12px / 15px var(--font-family);
  --callout-emphasized: 600 12px / 15px var(--font-family);
  --subhead-emphasized: 600 11px / 14px var(--font-family);
  --caption-2: 500 10px / 13px var(--font-family);
  --footnote: 400 11px / 14px var(--font-family);

  /* ---- Layout ------------------------------------------------------------ */
  --titlebar-height: 36px;
  --web-navigation-width: 260px;
  --sidebar-width: var(--web-navigation-width);
  --body-gutter: 25px;
  --player-pill-height: 56px;
  --player-pill-max-width: 668px;
  --player-bottom-offset: 20px;
  --side-panel-width: 300px;
  --sidepanel-width: var(--side-panel-width);

  /* ---- Radii ------------------------------------------------------------- */
  --radius-artwork-small: 5px;
  --radius-artwork-lcd: 6px;
  --radius-artwork-medium: 7px;
  --radius-artwork-large: 10px;
  --radius-nav-item: 8px;
  --radius-track-row: 6px;
  --radius-modal: 14px;
  --radius-pill: 1000px;

  /* ---- Motion ------------------------------------------------------------ */
  --ease-out-panel: cubic-bezier(0.215, 0.61, 0.355, 1);
  --duration-panel: 0.3s;
  --global-transition: opacity 0.1s ease-in;
  --duration-arrow: 0.25s;
  --spring-cover: cubic-bezier(0.34, 1.3, 0.64, 1);

  --spring-hero: linear(0, 0.0111, 0.0407, 0.0844, 0.1382, 0.1988, 0.2634, 0.3297, 0.3961, 0.4611, 0.5236, 0.5828, 0.6381, 0.6893, 0.7361, 0.7785, 0.8165, 0.8502, 0.8799, 0.9057, 0.928, 0.9471, 0.9632, 0.9766, 0.9877, 0.9966, 1.0037, 1.0092, 1.0133, 1.0162, 1.0182, 1.0194, 1.0199, 1.0199, 1.0194, 1.0186, 1.0177, 1.0165, 1.0152, 1.0139, 1.0126, 1.0113, 1.01, 1.0088, 1.0077, 1.0066, 1.0056, 1.0048, 1.004, 1.0033, 1.0026, 1.0021, 1.0016, 1.0012, 1.0009, 1.0006, 1.0003, 1.0001, 1, 0.9999, 1);
  --spring-soft: linear(0, 0.0085, 0.0314, 0.0656, 0.108, 0.1564, 0.2088, 0.2634, 0.319, 0.3744, 0.4287, 0.4814, 0.5318, 0.5796, 0.6246, 0.6666, 0.7054, 0.7412, 0.774, 0.8038, 0.8307, 0.8549, 0.8766, 0.8959, 0.9129, 0.928, 0.9411, 0.9525, 0.9624, 0.9709, 0.9782, 0.9843, 0.9894, 0.9937, 0.9972, 1, 1.0023, 1.004, 1.0054, 1.0064, 1.007, 1.0075, 1.0077, 1.0077, 1.0076, 1.0074, 1.0072, 1.0068, 1.0064, 1.006, 1.0056, 1.0052, 1.0047, 1.0043, 1.0039, 1.0035, 1.0032, 1.0028, 1.0025, 1.0022, 1);
  --spring-close: linear(0, 0.0092, 0.0338, 0.0697, 0.1139, 0.1635, 0.2165, 0.2712, 0.3261, 0.3804, 0.4331, 0.4837, 0.5319, 0.5772, 0.6196, 0.659, 0.6953, 0.7287, 0.7592, 0.787, 0.8121, 0.8348, 0.8552, 0.8735, 0.8898, 0.9043, 0.9172, 0.9285, 0.9386, 0.9474, 0.9551, 0.9618, 0.9677, 0.9728, 0.9772, 0.981, 0.9842, 0.987, 0.9894, 0.9914, 0.9931, 0.9946, 0.9958, 0.9968, 0.9976, 0.9983, 0.9988, 0.9993, 0.9996, 0.9999, 1.0001, 1.0003, 1.0004, 1.0005, 1.0006, 1.0006, 1.0006, 1.0006, 1.0006, 1.0006, 1);

  /* ---- z-index ----------------------------------------------------------- */
  --z-default: 1;
  --z-bubbles: 50;
  --z-web-chrome: 30;
  --z-contextual-menus: 45;
  --z-modal: 60;

  /* ---- Colour: light ----------------------------------------------------- */
  color-scheme: light;

  --pageBG: #ffffff;
  --pageBG-rgb: 255, 255, 255;

  --systemPrimary: #000000e0;
  --systemSecondary: #0000008f;
  --systemTertiary: #0000007a;
  --systemQuaternary: #0000001a;
  --systemQuinary: #0000000d;

  --systemPrimary-onDark: #ffffffeb;
  --systemSecondary-onDark: #ffffffa3;
  --systemTertiary-onDark: #ffffff66;

  --keyColor: #d60017;
  --keyColor-rgb: 214, 0, 23;
  --keyColor-rollover: #a20000;
  --keyColor-pressed: #bb0000;
  --keyColorBG: #d60017;
  --selectionColor: #d60017;
  --keyColor-focus-color: rgba(var(--keyColor-rgb), 0.6);

  --systemRed: #ff3b30;
  --systemGreen: #28cd41;
  --systemBlue: #007aff;
  --systemGray: #8e8e93;
  --systemGray2: #aeaeb2;
  --systemGray3: #c7c7cc;
  --systemGray4: #d1d1d6;
  --systemGray5: #e5e5ea;
  --systemGray6: #f2f2f7;

  --labelDivider: #00000026;
  --vibrantDivider: #3c3c434a;

  --glassMaterialBackground: #f5f5f7bf;
  --glassMaterialShadowColor: #0000001a;
  --glassMaterialInnerStroke: #000000;
  --glassMaterialInnerStrokeAlpha: 0.05;
  --glassMaterialBackdropFilter: saturate(220%) blur(16px);
  --liquidGlassTint: #0000000a;

  --systemStandardThinMaterialSover: #f6f6f67a;
  --systemStandardThickMaterialSover: #f6f6f6cc;
  --menuMaterialBackground: #ffffffd6;
  --systemHeaderMaterialSover: #ffffffeb;

  --navSidebarSelectedState: #3c3c431a;
  --tracklistHoverColor: #0000000f;
  --shelfBG: #0000000d;
  --opaqueShelfBG: #f2f2f2;
  --footerBg: #fbfbfb;
  --lockupHoverBGColor: #3333334d;
  --genericJoeColor: #ebebeb;
  --modalScrimColor: #00000073;
  --searchBarBorderColor: #00000026;
  --segmentedControlBG: #7676801f;
  --segmentedControlSelectedBG: #ffffff;
  --button-pill-color: #ffffff;
  --button-pill-background-color: #000000;
  --button-pill-bg: var(--button-pill-background-color);
  --radiosityShadowColor: #0000001a;
  --dialogShadowColor: #00000040;
  --contextMenuOverrideTextColor: #ff3b30;
  --nowPlayingBackdropBG: #878787;

  --containerInnerStroke: #000000;
  --containerInnerStrokeAlpha: 0.1;

  --skeleton-fill: #0000000f;
  --skeleton-shimmer: #ffffff99;

  --solidSurfacePrimary: #ffffff;
  --solidSurfaceSecondary: #f2f2f2;
}

@media (min-width: 1000px) {
  :root {
    --body-gutter: 40px;
  }
}

:root[data-theme='dark'] {
  color-scheme: dark;

  --pageBG: #1f1f1f;
  --pageBG-rgb: 31, 31, 31;

  --systemPrimary: #ffffffeb;
  --systemSecondary: #ffffffa3;
  --systemTertiary: #ffffff66;
  --systemQuaternary: #ffffff1a;
  --systemQuinary: #ffffff0d;

  --keyColor: #fa586a;
  --keyColor-rgb: 250, 88, 106;
  --keyColor-rollover: #ff5f7a;
  --keyColor-pressed: #ff4661;
  --keyColorBG: #fa233b;
  --selectionColor: #c11b2e;

  --systemRed: #ff453a;
  --systemGreen: #32d74b;
  --systemBlue: #0a84ff;
  --systemGray: #98989d;
  --systemGray2: #636366;
  --systemGray3: #48484a;
  --systemGray4: #3a3a3c;
  --systemGray5: #2c2c2e;
  --systemGray6: #1c1c1e;

  --labelDivider: #ffffff1a;
  --vibrantDivider: #ebebf530;

  --glassMaterialBackground: #1c1c2094;
  --glassMaterialShadowColor: #00000033;
  --glassMaterialInnerStroke: #ffffff;
  --glassMaterialInnerStrokeAlpha: 0.14;
  --liquidGlassTint: #ffffff0f;

  --systemStandardThinMaterialSover: #28282880;
  --systemStandardThickMaterialSover: #1b1b1fb8;
  --menuMaterialBackground: #1c1c20cc;
  --systemHeaderMaterialSover: #1f1f1fcc;

  --navSidebarSelectedState: #ffffff0d;
  --tracklistHoverColor: #ffffff0f;
  --shelfBG: #ffffff0d;
  --opaqueShelfBG: #2b2b2b;
  --footerBg: #323232;
  --genericJoeColor: #323232;
  --searchBarBorderColor: #ffffff26;
  --segmentedControlBG: #7676803d;
  --segmentedControlSelectedBG: #636366;
  --button-pill-color: #000000;
  --button-pill-background-color: #ffffff;
  --button-pill-bg: var(--button-pill-background-color);
  --radiosityShadowColor: #0000004d;
  --dialogShadowColor: #0000008c;

  --containerInnerStroke: #ffffff;
  --containerInnerStrokeAlpha: 0.25;

  --skeleton-fill: #ffffff12;
  --skeleton-shimmer: #ffffff14;

  --solidSurfacePrimary: #0e0e0e;
  --solidSurfaceSecondary: #141414;
}

@media (prefers-contrast: more) {
  :root {
    --glassMaterialBackground: #f2f2f2;
    --menuMaterialBackground: #ffffff;
    --glassMaterialBackdropFilter: none;
    --liquidGlassTint: #f2f2f2;
    --systemSecondary: #000000c2;
    --labelDivider: #0000004d;
  }

  :root[data-theme='dark'] {
    --glassMaterialBackground: #0e0e0e;
    --menuMaterialBackground: #141414;
    --liquidGlassTint: #0e0e0e;
    --systemSecondary: #ffffffb3;
    --labelDivider: #ffffff4d;
  }
}
</file>

<file path="ui/src/components/LibraryView.tsx">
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
  ListMusic,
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
import { TrackActionMenu } from '@/components/TrackActionMenu';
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
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const currentVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const status = usePlayerStore((s) => s.playback.status);
  const isPlaying = status === 'playing' || status === 'buffering';
  const [openMenuKey, setOpenMenuKey] = useState<string | null>(null);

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
                  : playContextNow(tracks, idx, { shuffle: false, sourceTitle })
              }
              data-menu-open={isMenuOpen || undefined}
              className={`group/row grid h-[54px] cursor-pointer grid-cols-[minmax(0,36.5fr)_minmax(0,25.25fr)_minmax(0,25.25fr)_minmax(0,13fr)] items-center rounded-[10px] transition-colors max-md:grid-cols-[minmax(0,1fr)_auto] ${
                isCurrent
                  ? 'bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)]'
                  : isMenuOpen
                    ? 'bg-[var(--tracklistHoverColor)]'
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
                <div className={isMenuOpen ? 'flex items-center' : 'hidden items-center group-hover/row:flex'}>
                  <TrackActionMenu
                    track={track}
                    onOpenChange={(open) =>
                      setOpenMenuKey((prev) => (open ? rowKey : prev === rowKey ? null : prev))
                    }
                    triggerClassName={`grid size-7 place-items-center rounded-full transition-colors hover:bg-[var(--systemQuinary)] ${
                      isMenuOpen
                        ? 'bg-[var(--systemQuinary)] text-[var(--systemPrimary)]'
                        : 'text-[var(--keyColor)]'
                    }`}
                  />
                </div>
                <span
                  className={`type-body tabular-nums text-[var(--systemSecondary)] ${
                    isMenuOpen ? 'hidden' : 'group-hover/row:hidden'
                  }`}
                >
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
</file>

<file path="ui/src/components/TitleBar.tsx">
import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ArrowDownCircle, Copy, Loader2, Minus, Square, X } from 'lucide-react';
import { useUpdaterStore } from '@/stores/useUpdaterStore';
import logoImg from '@/assets/logo.png';
import { useI18n } from '@/lib/i18n';
import { isTauriRuntime } from '@/lib/tauri';

export function TitleBar() {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);
  const updateStatus = useUpdaterStore((s) => s.status);
  const updateInfo = useUpdaterStore((s) => s.updateInfo);
  const updateProgress = useUpdaterStore((s) => s.progress);
  const installUpdate = useUpdaterStore((s) => s.installUpdate);
  const updateBusy =
    updateStatus === 'downloading' || updateStatus === 'verifying' || updateStatus === 'installing';
  const showUpdatePill = (updateStatus === 'available' || updateBusy) && !!updateInfo;
  let updateLabel = t('updateBtnLabel');
  if (updateStatus === 'downloading') {
    const pct = updateProgress?.percent;
    updateLabel = pct != null ? t('updateDownloading', { percent: Math.round(pct) }) : t('updateDownloading', { percent: 0 });
  } else if (updateStatus === 'verifying') {
    updateLabel = t('updateVerifying');
  } else if (updateStatus === 'installing') {
    updateLabel = t('updateInstalling');
  }

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    let mounted = true;
    let unlisten: (() => void) | undefined;

    const syncMaximized = () => {
      win
        .isMaximized()
        .then((isMax) => {
          if (mounted) setMaximized(isMax);
        })
        .catch(() => {});
    };

    syncMaximized();

    win
      .onResized(() => {
        syncMaximized();
      })
      .then((fn) => {
        if (mounted) {
          unlisten = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});

    return () => {
      mounted = false;
      unlisten?.();
    };
  }, []);

  const handleMinimize = async () => {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().minimize();
  };

  const handleToggleMaximize = async () => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    await win.toggleMaximize();
    setMaximized(await win.isMaximized());
  };

  const handleClose = async () => {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().close();
  };

  return (
    <header
      data-tauri-drag-region
      onDoubleClick={handleToggleMaximize}
      className="z-30 flex h-[var(--titlebar-height)] shrink-0 items-center justify-between border-b border-[var(--labelDivider)] bg-transparent pl-4 select-none"
    >
      <div
        data-tauri-drag-region
        className="flex items-center"
      >
        <img
          src={logoImg}
          alt="BitChord"
          className="h-[20px] w-auto object-contain select-none pointer-events-none"
        />
      </div>

      <div data-tauri-drag-region className="h-full flex-1" />

      {showUpdatePill && (
        <button
          type="button"
          data-tauri-drag-region="false"
          disabled={updateBusy}
          onClick={() => void installUpdate()}
          onDoubleClick={(e) => e.stopPropagation()}
          title={t('updateBtnTooltip', { version: updateInfo?.latestVersion ?? '' })}
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
          className="mr-2 flex h-[26px] items-center gap-1.5 rounded-full bg-[#1d7afc] px-3 text-[12px] font-bold text-white shadow-sm transition-all hover:scale-[1.03] hover:bg-[#3b8cff] active:scale-95 disabled:cursor-default disabled:opacity-90 disabled:hover:scale-100"
        >
          {updateBusy ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <ArrowDownCircle className="h-3.5 w-3.5" />
          )}
          <span className="tabular-nums whitespace-nowrap">{updateLabel}</span>
        </button>
      )}

      <div className="flex h-full items-center">
        <button
          type="button"
          onClick={handleMinimize}
          aria-label={t('titleMinimize')}
          className="flex h-[36px] w-[46px] items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={handleToggleMaximize}
          aria-label={maximized ? t('titleRestore') : t('titleMaximize')}
          className="flex h-[36px] w-[46px] items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
        >
          {maximized ? <Copy className="h-3 w-3" /> : <Square className="h-3 w-3" />}
        </button>
        <button
          type="button"
          onClick={handleClose}
          aria-label={t('titleClose')}
          title={t('titleMinimizeToTray')}
          className="flex h-[36px] w-[46px] items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-[#c42b1c] hover:text-white"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </header>
  );
}
</file>

<file path="ui/src/components/NowPlayingView.tsx">
import { memo, useEffect, useRef, useState } from 'react';
import {
  ChevronDown,
  Disc3,
  ListOrdered,
  Loader2,
  Mic2,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { ClickableArtists } from '@/components/CatalogShelfView';
import { LyricsView } from '@/components/LyricsView';
import { MotionArtwork } from '@/components/MotionArtwork';
import { QueueListView } from '@/components/RightSidePanel';
import {
  useAppleAlbumArtworkQuery,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import { useProgressRefs } from '@/hooks/useProgressRefs';
import { highestArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatAudioBadge, type BackdropTrio, type RgbColor } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function rgbStr(c: RgbColor, alpha = 1): string {
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
}

/**
 * 3-pool Ambient Mesh Gradient canvas driven by `BackdropTrio` (`deep`, `prim`, `acc`).
 * Capped at 15 FPS, 64x36 backing store and automatically halts when paused, hidden, or reduced-motion is enabled.
 */
function AmbientMeshBackdrop({
  backdrop,
  active,
}: {
  backdrop: BackdropTrio;
  active: boolean;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const phaseRef = useRef(0);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    // Tiny backing store; CSS bilinear upscaling smooths the gradients at a fraction of the fill cost.
    const w = 64;
    const h = 36;
    canvas.width = w;
    canvas.height = h;

    const drawFrame = (t: number) => {
      ctx.fillStyle = rgbStr(backdrop.deep, 1);
      ctx.fillRect(0, 0, w, h);

      const pools: Array<{ color: RgbColor; x: number; y: number; r: number; alpha: number }> = [
        {
          color: backdrop.prim,
          x: w * (0.28 + Math.sin(t * 0.09) * 0.14),
          y: h * (0.32 + Math.cos(t * 0.07) * 0.15),
          r: w * 0.62,
          alpha: 0.85,
        },
        {
          color: backdrop.acc,
          x: w * (0.74 + Math.cos(t * 0.08) * 0.14),
          y: h * (0.64 + Math.sin(t * 0.1) * 0.14),
          r: w * 0.56,
          alpha: 0.72,
        },
        {
          color: backdrop.prim,
          x: w * (0.5 + Math.sin(t * 0.05 + 2.1) * 0.2),
          y: h * (0.85 + Math.cos(t * 0.06 + 1.2) * 0.12),
          r: w * 0.5,
          alpha: 0.55,
        },
      ];

      for (const p of pools) {
        const grad = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, p.r);
        grad.addColorStop(0, rgbStr(p.color, p.alpha));
        grad.addColorStop(1, rgbStr(p.color, 0));
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, w, h);
      }
    };

    drawFrame(phaseRef.current);

    if (!active || reducedMotion) return;

    let rafId = 0;
    let lastRender = performance.now();
    const minFrameMs = 1000 / 15; // Slow ambient drift capped at 15 FPS

    const stopLoop = () => {
      if (rafId) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };

    const startLoop = () => {
      if (rafId || document.hidden) return;
      lastRender = performance.now();
      const loop = (now: number) => {
        if (document.hidden) {
          rafId = 0;
          return;
        }
        if (now - lastRender >= minFrameMs) {
          const dt = Math.min(0.1, (now - lastRender) / 1000);
          phaseRef.current += dt;
          drawFrame(phaseRef.current);
          lastRender = now;
        }
        rafId = window.requestAnimationFrame(loop);
      };
      rafId = window.requestAnimationFrame(loop);
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        stopLoop();
      } else {
        startLoop();
      }
    };

    document.addEventListener('visibilitychange', onVisibilityChange);
    startLoop();

    return () => {
      stopLoop();
      document.removeEventListener('visibilitychange', onVisibilityChange);
    };
  }, [backdrop, active]);

  return (
    <div
      className="pointer-events-none absolute inset-0 overflow-hidden transition-colors duration-[900ms] ease-out"
      style={{ backgroundColor: rgbStr(backdrop.deep, 1) }}
    >
      <canvas
        ref={canvasRef}
        className="h-full w-full scale-110 saturate-[1.25]"
        style={{ imageRendering: 'auto' }}
      />
      <div
        className="absolute inset-0"
        style={{
          background:
            'linear-gradient(180deg, rgba(0,0,0,0.22) 0%, rgba(0,0,0,0.34) 55%, rgba(0,0,0,0.56) 100%)',
        }}
      />
    </div>
  );
}

const NowPlayingVolumeControl = memo(function NowPlayingVolumeControl() {
  const { t } = useI18n();
  const volume = usePlayerStore((s) => s.volume);
  const muted = usePlayerStore((s) => s.muted);
  const changeVolume = usePlayerStore((s) => s.changeVolume);
  const toggleMute = usePlayerStore((s) => s.toggleMute);

  return (
    <div className="mt-5 flex w-full max-w-[315px] items-center gap-3">
      <button
        type="button"
        onClick={toggleMute}
        aria-label={muted ? t('playerUnmute') : t('playerMute')}
        className="text-white/70 hover:text-white"
      >
        {muted || volume === 0 ? (
          <VolumeX className="h-4 w-4" />
        ) : (
          <Volume2 className="h-4 w-4" />
        )}
      </button>
      <input
        type="range"
        min={0}
        max={1}
        step={0.01}
        value={muted ? 0 : volume}
        onChange={(e) => changeVolume(parseFloat(e.target.value))}
        aria-label={t('playerVolume')}
        className="h-1 flex-1 cursor-pointer accent-white"
      />
    </div>
  );
});

export function NowPlayingView() {
  const { t } = useI18n();
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const setNowPlayingOpen = usePlayerStore((s) => s.setNowPlayingOpen);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);

  const playback = usePlayerStore((s) => s.playback);
  const queue = usePlayerStore((s) => s.queue);
  const backdrop = usePlayerStore((s) => s.backdrop);

  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const nextTrack = usePlayerStore((s) => s.nextTrack);
  const previousTrack = usePlayerStore((s) => s.previousTrack);
  const seek = usePlayerStore((s) => s.seek);
  const cycleRepeat = usePlayerStore((s) => s.cycleRepeat);
  const toggleQueueShuffle = usePlayerStore((s) => s.toggleQueueShuffle);
  const openAlbum = usePlayerStore((s) => s.openAlbum);

  const [rightPane, setRightPane] = useState<'lyrics' | 'queue' | null>('lyrics');

  const track = playback.currentTrack;
  const isPlaying = playback.status === 'playing';
  const isLoading = playback.status === 'buffering';
  const durationMs = playback.durationMs || track?.durationMs || 0;
  const qualityBadge = formatAudioBadge(playback.audioFormat);

  const { data: uiPrefs } = useUiContentPreferencesQuery();
  const appleAnimatedArtwork = uiPrefs?.appleAnimatedArtwork ?? true;
  const { data: appleArtwork } = useAppleAlbumArtworkQuery(
    track?.albumName ?? track?.title,
    track?.artist,
    nowPlayingOpen && appleAnimatedArtwork && Boolean(track),
  );

  const { barRef, elapsedRef, remainingRef } = useProgressRefs({
    playing: isPlaying,
    enabled: nowPlayingOpen && Boolean(track),
    fallbackDurationMs: durationMs,
  });

  if (!nowPlayingOpen) return null;

  const handleScrub = (e: React.MouseEvent<HTMLDivElement>) => {
    if (durationMs <= 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    seek(ratio * durationMs);
  };

  return (
    <div
      className="fixed inset-0 z-40 flex flex-col overflow-hidden text-white"
      role="dialog"
      aria-label="Full-Screen Now Playing"
    >
      <AmbientMeshBackdrop backdrop={backdrop} active={isPlaying} />

      {/* Top Bar (semi-transparent pills without extra backdrop-filter over canvas) */}
      <div className="relative z-10 flex h-14 shrink-0 items-center justify-between px-6">
        <button
          type="button"
          onClick={() => setNowPlayingOpen(false)}
          aria-label={t('playerMinimizeNowPlaying')}
          className="flex h-9 items-center gap-1.5 rounded-full border border-white/15 bg-white/12 px-3.5 text-[13px] font-semibold text-white/90 transition-colors hover:bg-white/20 active:scale-95"
        >
          <ChevronDown className="h-4 w-4" />
          <span>{t('commonClose')}</span>
        </button>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setRightPane((p) => (p === 'lyrics' ? null : 'lyrics'))}
            aria-pressed={rightPane === 'lyrics'}
            className={`flex h-9 items-center gap-1.5 rounded-full border border-white/15 px-3.5 text-[12px] font-semibold transition-colors ${
              rightPane === 'lyrics' ? 'bg-white/25 text-white' : 'bg-white/10 text-white/75 hover:text-white'
            }`}
          >
            <Mic2 className="h-3.5 w-3.5" />
            <span>{t('playerLyrics')}</span>
          </button>

          <button
            type="button"
            onClick={() => setRightPane((p) => (p === 'queue' ? null : 'queue'))}
            aria-pressed={rightPane === 'queue'}
            className={`flex h-9 items-center gap-1.5 rounded-full border border-white/15 px-3.5 text-[12px] font-semibold transition-colors ${
              rightPane === 'queue' ? 'bg-white/25 text-white' : 'bg-white/10 text-white/75 hover:text-white'
            }`}
          >
            <ListOrdered className="h-3.5 w-3.5" />
            <span>{t('playerUpNext')}</span>
          </button>
        </div>
      </div>

      {/* Main Content: 1-Column Centered or 2-Column Split */}
      <div
        className={`relative z-10 mx-auto grid min-h-0 w-full max-w-[1380px] flex-1 items-center gap-10 px-8 pb-8 transition-all duration-[620ms] ${
          rightPane ? 'grid-cols-1 lg:grid-cols-[minmax(340px,460px)_1fr]' : 'grid-cols-1 place-items-center'
        }`}
        style={{ transitionTimingFunction: 'var(--ease-out-panel)' }}
      >
        {/* Left Column: Artwork + Scrubber + Quality Pill + Controls */}
        <div className="flex w-full max-w-[440px] flex-col items-center">
          {/* Cover Art with Play/Pause Scale Animation (1.0 -> 0.92) & Radiosity Glow */}
          <div className="relative mb-7 w-full max-w-[380px] aspect-square">
            <div
              className="pointer-events-none absolute inset-4 rounded-[20px] opacity-65 blur-[36px] transition-transform duration-[450ms]"
              style={{
                background: rgbStr(backdrop.acc, 0.7),
                transform: isPlaying ? 'scale(1.02)' : 'scale(0.86)',
                transitionTimingFunction: 'var(--spring-cover)',
              }}
            />
            <div
              className="relative h-full w-full overflow-hidden rounded-[12px] bg-white/10 shadow-[0_24px_60px_rgba(0,0,0,0.48)] transition-transform duration-[450ms]"
              style={{
                transform: isPlaying ? 'scale(1)' : 'scale(0.92)',
                transitionTimingFunction: 'var(--spring-cover)',
              }}
            >
              {track?.thumbnailUrl ? (
                <img
                  src={highestArtwork(track.thumbnailUrl) ?? track.thumbnailUrl}
                  alt={track.title}
                  referrerPolicy="no-referrer"
                  className="h-full w-full object-cover"
                />
              ) : (
                <div className="flex h-full w-full items-center justify-center">
                  <Disc3 className="h-20 w-20 text-white/40" />
                </div>
              )}
              <MotionArtwork
                src={appleArtwork?.animatedVideoUrl}
                poster={
                  appleArtwork?.posterUrl ??
                  (track?.thumbnailUrl
                    ? (highestArtwork(track.thumbnailUrl) ?? track.thumbnailUrl)
                    : null)
                }
                active={nowPlayingOpen && appleAnimatedArtwork && isPlaying}
                className="absolute inset-0 h-full w-full object-cover"
              />
            </div>
          </div>

          {/* Track Metadata */}
          <div className="w-full space-y-1 text-left">
            <h2 className="truncate text-[22px] leading-[28px] font-bold tracking-[-0.015em] text-white">
              {track ? track.title : t('playerNothingPlaying')}
            </h2>
            <div className="truncate text-[15px] leading-[20px] text-white/75">
              {track ? (
                <>
                  <ClickableArtists
                    artists={track.artists}
                    fallback={track.artist}
                    className="hover:text-white"
                  />
                  {track.albumName && (
                    <>
                      {' — '}
                      {track.albumId ? (
                        <button
                          type="button"
                          onClick={() =>
                            openAlbum(track.albumId!, {
                              title: track.albumName ?? undefined,
                              thumbnailUrl: track.thumbnailUrl,
                            })
                          }
                          className="hover:text-white hover:underline"
                        >
                          {track.albumName}
                        </button>
                      ) : (
                        <span>{track.albumName}</span>
                      )}
                    </>
                  )}
                </>
              ) : (
                t('playerSelectTrackHint')
              )}
            </div>
          </div>

          {/* Interactive Scrubber (DOM-ref driven, 4px -> 8px hover) */}
          <div className="group/scrub mt-5 w-full space-y-1.5">
            <div
              role="slider"
              aria-label={t('playerSeekPosition')}
              aria-valuemin={0}
              aria-valuemax={durationMs}
              tabIndex={0}
              onClick={handleScrub}
              className="flex h-4 cursor-pointer items-center"
            >
              <div className="h-[4px] w-full overflow-hidden rounded-full bg-white/25 transition-[height] duration-150 group-hover/scrub:h-[8px]">
                <div
                  ref={barRef}
                  className="h-full w-full origin-left rounded-full bg-white will-change-transform"
                  style={{ transform: 'scaleX(0)' }}
                />
              </div>
            </div>

            <div className="flex items-center justify-between">
              <span
                ref={elapsedRef}
                className="tabular-nums text-[11px] font-semibold text-white/65"
              >
                0:00
              </span>

              <button
                type="button"
                onClick={() => setStatsOpen(true)}
                className="tabular-nums rounded-full bg-white/15 px-2.5 py-0.5 text-[10px] font-bold tracking-wide text-white/95 transition-colors hover:bg-white/25"
              >
                {qualityBadge}
              </button>

              <span
                ref={remainingRef}
                className="tabular-nums text-[11px] font-semibold text-white/65"
              >
                -0:00
              </span>
            </div>
          </div>

          {/* Transport Controls */}
          <div className="mt-5 flex w-full max-w-[315px] items-center justify-between">
            <button
              type="button"
              onClick={toggleQueueShuffle}
              aria-label={t('playerShuffle')}
              className={`rounded-full p-2 transition-colors ${
                queue.shuffleEnabled ? 'text-[var(--keyColor)]' : 'text-white/70 hover:text-white'
              }`}
            >
              <Shuffle className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={previousTrack}
              aria-label={t('playerPrevious')}
              className="rounded-full p-2 text-white/90 transition-transform hover:scale-105 active:scale-95"
            >
              <SkipBack className="h-7 w-7 fill-current" />
            </button>

            <button
              type="button"
              onClick={togglePlayPause}
              aria-label={isLoading ? t('playerLoading') : isPlaying ? t('playerPause') : t('playerPlay')}
              className="flex h-13 w-13 items-center justify-center rounded-full bg-white text-black shadow-lg transition-transform hover:scale-105 active:scale-95"
            >
              {isLoading ? (
                <Loader2 className="h-6 w-6 animate-spin" />
              ) : isPlaying ? (
                <Pause className="h-6 w-6 fill-current" />
              ) : (
                <Play className="ml-0.5 h-6 w-6 fill-current" />
              )}
            </button>

            <button
              type="button"
              onClick={nextTrack}
              aria-label={t('playerNext')}
              className="rounded-full p-2 text-white/90 transition-transform hover:scale-105 active:scale-95"
            >
              <SkipForward className="h-7 w-7 fill-current" />
            </button>

            <button
              type="button"
              onClick={cycleRepeat}
              aria-label={t('playerRepeat')}
              className={`rounded-full p-2 transition-colors ${
                queue.repeatMode !== 'off' ? 'text-[var(--keyColor)]' : 'text-white/70 hover:text-white'
              }`}
            >
              {queue.repeatMode === 'one' ? (
                <Repeat1 className="h-4 w-4" />
              ) : (
                <Repeat className="h-4 w-4" />
              )}
            </button>
          </div>

          {/* Volume Bar (isolated Zustand selector so dragging never re-renders NowPlayingView/LyricsView) */}
          <NowPlayingVolumeControl />
        </div>

        {/* Right Column: Karaoke Lyrics or 3-Tier Queue */}
        {rightPane && (
          <div className="hidden h-full max-h-[78vh] min-h-0 flex-col overflow-hidden rounded-[16px] lg:flex">
            {rightPane === 'lyrics' ? (
              <LyricsView variant="fullscreen" />
            ) : (
              <div className="liquid-glass h-full overflow-hidden rounded-[16px]">
                <QueueListView />
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
</file>

<file path="ui/src/lib/i18n.ts">
import { useUiContentPreferencesQuery } from '@/hooks/useMusicQueries';
import type { AppLanguage } from '@/lib/tauri';

const DICTIONARY = {
  id: {
    // Common
    commonRefresh: 'Muat Ulang',
    commonRetry: 'Coba Lagi',
    commonTryAgain: 'Coba Lagi',
    commonReset: 'Reset',
    commonSave: 'Simpan',
    commonCancel: 'Batal',
    commonRemove: 'Hapus',
    commonClose: 'Tutup',
    commonBack: 'Kembali',
    commonPlay: 'Putar',
    commonPause: 'Jeda',
    commonClear: 'Bersihkan',
    commonMore: 'SELENGKAPNYA',
    commonBrowse: 'Jelajah',
    commonSong: 'Lagu',
    commonSongs: 'Lagu',
    commonArtist: 'Artis',
    commonArtists: 'Artis',
    commonAlbum: 'Album',
    commonAlbums: 'Album',
    commonPlaylist: 'Playlist',
    commonPlaylists: 'Playlist',
    commonTime: 'Durasi',
    commonOff: 'Mati',
    commonCenter: 'Tengah',
    commonCustom: 'Kustom',
    commonDefault: 'Default',
    commonAll: 'Semua',
    commonLocal: 'Lokal',
    commonLoading: 'Memuat...',
    commonCheckConnection: 'Periksa koneksi internet kamu lalu coba lagi.',
    commonNothingHere: 'Belum ada konten di sini.',

    // TitleBar
    titleMinimize: 'Kecilkan',
    titleMaximize: 'Perbesar',
    titleRestore: 'Pulihkan',
    titleClose: 'Tutup',
    titleMinimizeToTray: 'Sembunyikan ke System Tray',
    // Updater
    updateBtnLabel: 'Perbarui BitChord',
    updateBtnTooltip: 'Versi v{version} tersedia',
    updateDownloading: 'Mengunduh {percent}%',
    updateVerifying: 'Memverifikasi...',
    updateInstalling: 'Memasang...',
    updateSectionTitle: 'Pembaruan Aplikasi',
    updateCurrentVersion: 'Versi saat ini',
    updateCheckBtn: 'Periksa Pembaruan',
    updateChecking: 'Memeriksa...',
    updateUpToDate: 'Sudah terbaru',
    updateAvailableBadge: 'Pembaruan v{version} tersedia',
    updateInstallBtn: 'Unduh & Pasang',
    updateReleaseNotes: 'Catatan rilis',
    updateNoInstaller: 'Installer Windows tidak ditemukan pada rilis ini.',
    updateCheckFailed: 'Gagal memeriksa pembaruan',

    // TopSearchBar
    searchPlaceholder: 'Artis, Lagu, Lirik, dan Lainnya',
    searchAria: 'Cari',
    searchClear: 'Hapus pencarian',

    // Navigation (Sidebar)
    navSearch: 'Cari',
    navHome: 'Beranda',
    navNew: 'Baru',
    navLibrary: 'Koleksi',
    navRecentlyPlayed: 'Baru Diputar',
    navArtists: 'Artis',
    navAlbums: 'Album',
    navSongs: 'Lagu',
    navMadeForYou: 'Dibuat Untukmu',
    navLocalMusic: 'Musik Lokal',
    navPlaylists: 'Playlist',
    navAllPlaylists: 'Semua Playlist',
    navSpotifyPlaylists: 'Playlist Spotify',
    navLikedMusic: 'Musik Disukai',
    navFavoriteSongs: 'Lagu Favorit',
    navAddons: 'Add-on',
    navSettings: 'Pengaturan',
    navCloseSettings: 'Tutup Pengaturan',
    navSignInYtm: 'Masuk dengan YouTube Music',
    navSwitchAccount: 'Ganti Akun',
    navSwitchAccountLower: 'Ganti akun',
    navAddAnotherAccount: 'Tambah akun lain',
    navConnectedServices: 'Layanan Terhubung',
    navConnectSpotify: 'Hubungkan Spotify',
    navImportPlaylists: 'Impor playlist',
    navSpotifyConnected: 'Spotify Terhubung',
    navDisconnectSpotify: 'Putuskan Spotify',
    navActiveAddonsTitle: '{count} add-on aktif',

    // Home
    homeTitle: 'Beranda',
    homeRefresh: 'Muat Ulang',
    homeUnableToLoad: 'Gagal memuat Beranda',
    homeEmptyTitle: 'Beranda kamu masih kosong',
    homeEmptyDesc:
      'Cari lagu, artis, atau album di bilah atas — BitChord otomatis mencari sumber lossless atau memutar langsung dari YouTube Music.',
    homeExploreMusic: 'Jelajahi Musik',
    homeYearInMusic: 'Kilas Balik Musikmu',
    homeMinutesListened: '{minutes} menit didengarkan',
    homeStatsReady: 'Statistik mendengarkan siap',
    homePlaysCount: '{count} putaran',
    homeTopArtist: 'Artis teratas: {artist}',
    homeViewReplay: 'Lihat Replay',

    // New / Explore
    newTitle: 'Baru',
    newUnableToLoad: 'Gagal memuat Baru & Jelajah',
    newEmptyTitle: 'Belum ada rilisan baru',
    newEmptyDesc: 'Coba muat ulang untuk mengambil daftar terbaru dari YouTube Music.',

    // Search
    searchFilterAria: 'Filter hasil pencarian',
    searchBrowseCategories: 'Jelajahi Kategori',
    searchFailed: 'Pencarian gagal',
    searchUnableToReach: 'Tidak dapat terhubung ke YouTube Music.',
    searchNoResults: 'Tidak Ada Hasil',
    searchNoResultsDesc: 'Coba kata kunci lain selain "{query}".',

    // Library
    libraryDiscoverMusic: 'Temukan Musik',
    libraryNoHistoryTitle: 'Belum ada riwayat putar',
    libraryNoHistoryDesc: 'Lagu yang kamu putar di BitChord akan langsung muncul di sini.',
    libraryNoLikedTitle: 'Belum ada Musik Disukai',
    libraryNoLikedDesc: 'Lagu yang kamu sukai di YouTube Music akan muncul otomatis di sini.',
    libraryNoFavoritesTitle: 'Belum ada Lagu Favorit',
    libraryNoFavoritesDesc:
      'Masuk dengan YouTube Music atau tekan ikon hati di bilah pemutar untuk menyimpan lagu favorit.',
    libraryScanning: 'Memindai...',
    libraryRescan: 'Pindai Ulang',
    libraryManageSources: 'Kelola Sumber',
    libraryNoLocalSourcesTitle: 'Belum ada sumber musik lokal atau jaringan',
    libraryNoLocalSourcesDesc:
      'Tambahkan folder musik Windows, jaringan SMB (\\\\server\\share), atau server WebDAV di Pengaturan untuk memindai file FLAC, WAV, ALAC, MP3, M4A, Opus, dan OGG.',
    libraryNoLocalMatchesTitle: 'Tidak ada file audio yang cocok',
    libraryNoLocalMatchesDesc:
      'Jalankan pemindaian koleksi atau periksa filter sumber dan filter audio non-musik 30 detik di Pengaturan.',
    libraryScanLibrary: 'Pindai Koleksi',
    libraryOpenSettings: 'Buka Pengaturan',
    libraryNoArtistsTitle: 'Belum ada Artis',
    libraryNoArtistsDesc: 'Masuk dengan YouTube Music atau putar lagu untuk melihat daftar artis.',
    libraryNoAlbumsTitle: 'Belum ada Album',
    libraryNoAlbumsDesc: 'Masuk dengan YouTube Music atau simpan album untuk melihat koleksimu di sini.',
    libraryPersonalizedMixesTitle: 'Mix pilihan untukmu',
    libraryPersonalizedMixesDesc:
      'Jelajahi dan putar lagu dari Beranda atau Baru untuk membentuk daftar Dibuat Untukmu.',
    librarySongCount: '{count} lagu',
    spotifyPlaylistsTitle: 'Playlist Spotify',
    spotifyPlaylistsSubtitle:
      'Impor dan sinkronkan playlist Spotify ke koleksi lokal untuk diputar lewat add-on FLAC lossless atau YouTube Music.',
    spotifySyncBtn: 'Sinkronkan',
    spotifyResyncBtn: 'Sinkron Ulang',
    spotifySyncing: 'Menyinkronkan...',
    spotifySyncProgress: 'Mencocokkan {completed}/{total} lagu ({matched} cocok)...',
    spotifySyncComplete:
      'Berhasil menyinkronkan "{title}": {matched} dari {total} lagu cocok dan tersimpan di playlist lokal.',
    spotifySyncedBadge: 'Tersinkron ({count})',
    spotifyOpenSynced: 'Buka',
    spotifyEmptyTitle: 'Tidak ada playlist Spotify',
    spotifyEmptyDesc: 'Buat atau ikuti playlist di Spotify lalu muat ulang daftar ini.',
    spotifySignInPromptTitle: 'Hubungkan akun Spotify',
    spotifySignInPromptDesc:
      'Masuk ke Spotify secara native untuk melihat dan menyinkronkan seluruh playlist serta Liked Songs kamu.',
    spotifyUnableToLoad: 'Gagal memuat playlist Spotify',
    localPlaylistSourceSpotify: 'Spotify',
    localPlaylistSourceLocal: 'Lokal',

    // Album / Artist / Playlist / Browse Detail
    albumUnableToLoad: 'Gagal memuat Album',
    artistUnableToLoad: 'Gagal memuat Artis',
    artistShuffleTopSongs: 'Acak Lagu Teratas',
    artistLatestRelease: 'Rilisan Terbaru',
    artistTopSongs: 'Lagu Teratas',
    artistAbout: 'Tentang {name}',
    playlistLoadingTracks: 'Memuat daftar lagu...',
    playlistUnableToLoad: 'Gagal memuat {title}',
    playlistEmptyTitle: 'Playlist ini kosong',
    playlistEmptyDesc: 'Lagu yang ditambahkan ke playlist YouTube Music ini akan muncul di sini.',
    browseUnableToLoad: 'Gagal memuat {title}',

    // Player & Now Playing
    playerShuffle: 'Acak',
    playerPrevious: 'Sebelumnya',
    playerPlay: 'Putar',
    playerPause: 'Jeda',
    playerLoading: 'Memuat',
    playerNext: 'Berikutnya',
    playerRepeat: 'Ulangi',
    playerRepeatAll: 'Ulangi semua',
    playerRepeatOne: 'Ulangi satu',
    playerLyrics: 'Lirik',
    playerUpNext: 'Berikutnya',
    playerVolume: 'Volume',
    playerMute: 'Bisukan',
    playerUnmute: 'Bunyikan',
    playerPlayNext: 'Putar Berikutnya',
    playerAddToQueue: 'Tambah ke Antrean',
    playerGoToArtist: 'Lihat Artis',
    playerGoToAlbum: 'Lihat Album',
    playerAddLiked: 'Tambah ke Musik Disukai',
    playerRemoveLiked: 'Hapus dari Musik Disukai',
    playerAddToPlaylist: 'Tambah ke Playlist',
    playlistNewPlaylist: 'Playlist Baru',
    playlistNamePlaceholder: 'Nama playlist',
    playlistCreateBtn: 'Buat',
    playlistCreating: 'Membuat...',
    playlistDestYoutube: 'YouTube Music',
    playlistDestLocal: 'Playlist Lokal',
    playlistDestLocalShort: 'Lokal',
    playlistNoneYet: 'Belum ada playlist. Buat baru di atas.',
    playerStatsForNerds: 'Statistik Audio',
    playerOpenFullScreen: 'Buka pemutar layar penuh',
    playerMoreActions: 'Tindakan lainnya',
    playerNothingPlaying: 'Tidak Ada Lagu Diputar',
    playerSelectTrackHint: 'Pilih lagu dari Beranda atau Pencarian',
    playerMinimizeNowPlaying: 'Tutup Layar Penuh',
    playerSeekPosition: 'Posisi pemutaran',
    playerAddonFallbackNotice: 'Sumber lagu dari add-on tidak tersedia — dialihkan ke YouTube Music.',
    playerSwitchAudioQuality: 'Ganti Kualitas Audio',

    // Queue / Right Side Panel
    queuePlayingFrom: 'Memutar dari {source}',
    queueEmptyTitle: 'Antrean masih kosong',
    queueEmptyDesc: 'Lagu yang kamu pilih Putar Berikutnya atau Tambah ke Antrean akan tampil di sini.',
    queueUserQueue: 'Antrean Pengguna',
    queueContinueFrom: 'Lanjutkan dari {source}',
    queueContinuePlaying: 'Lanjutkan Memutar',
    queueAutoplay: 'Putar Otomatis',
    queueAutoplayDesc: 'Musik serupa dari radio YouTube Music.',
    queueClosePanel: 'Tutup panel',

    // Lyrics
    lyricsNoTrackTitle: 'Tidak Ada Lagu Diputar',
    lyricsNoTrackDesc: 'Putar lagu untuk menampilkan lirik karaoke tersinkronisasi.',
    lyricsUnavailableTitle: 'Lirik tidak tersedia',
    lyricsUnavailableDesc: 'Tidak ditemukan lirik yang cocok dari penyedia lirik yang aktif.',
    lyricsVideoUnavailableDesc: 'Lirik tidak tersedia untuk music video.',

    // Stats for Nerds Popover
    statsTitle: 'Pipeline Audio · Statistik Audio',
    statsClose: 'Tutup Statistik Audio',
    statsNoTelemetry:
      'Belum ada telemetri dekoder aktif. Putar lagu untuk memeriksa statistik WASAPI & Symphonia.',
    statsCodec: 'Kodek (Terukur)',
    statsSource: 'Sumber',
    statsSampleRate: 'Laju Sampel',
    statsBitDepth: 'Kedalaman Bit',
    statsBitrate: 'Bitrate',
    statsChannels: 'Kanal',
    statsDspCrossfade: 'DSP Crossfade',
    statsZeroTouch: 'Bypass Bit-Exact',
    statsOutputPipeline: 'Pipeline Output',
    statsNativeLocalStream: 'Stream Lokal / Jaringan Asli',
    statsSelectQuality: 'Pilih Kualitas Audio',
    statsSwitchSeamless: 'Ganti sumber tanpa ulang lagu',
    statsYtmOriginal: 'Opus / AAC · Versi asli',
    statsEnableAddonFirst: 'Aktifkan add-on dulu',
    statsRetryFlac: 'Coba lagi · FLAC',
    statsFlacHiRes: 'FLAC / Hi-Res',
    statsLosslessUnavailable: 'Versi lossless tidak tersedia untuk lagu ini',
    statsLosslessFailed: 'Gagal meningkatkan ke versi lossless',

    // Add-on Manager Modal
    addonManagerTitle: 'Manajer Add-on',
    addonManagerSubtitle:
      'Sumber audio lossless HTTP/JSON eksternal (otomatis kembali ke YouTube Music jika tidak ditemukan)',
    addonManagerClose: 'Tutup Manajer Add-on',
    addonInstallLabel: 'Pasang melalui URL manifest.json',
    addonInstallBtn: 'Pasang',
    addonAlreadyInstalled: 'URL add-on ini sudah terpasang.',
    addonLoading: 'Memuat add-on terpasang...',
    addonEmptyTitle: 'Belum ada add-on terpasang',
    addonEmptyDesc:
      'Tempel URL manifest.json bergaya Stremio di atas untuk mengaktifkan streaming FLAC Hi-Res.',
    addonActiveHealthy: 'Aktif & Sehat',
    addonDisabled: 'Nonaktif',
    addonLosslessVerified: 'Lossless Terverifikasi',
    addonDownloads: 'Unduhan',
    addonAuthRequired: 'Perlu Autentikasi',
    addonMoveUp: 'Naikkan prioritas',
    addonMoveDown: 'Turunkan prioritas',
    addonPreferredQuality: 'Kualitas Stream Pilihan',
    addonConfirmRemove: 'Hapus "{name}" secara permanen?',

    // Replay Modal
    replaySubtitle: 'Sorotan riwayat mendengarkan lokalmu tahun ini',
    replayDecemberSeason: 'Musim Desember',
    replayCalculating: 'Menghitung Replay {year}...',
    replayNoHistoryTitle: 'Belum ada riwayat mendengarkan untuk {year}',
    replayNoHistoryDesc:
      'Setiap lagu yang kamu dengarkan minimal 15 detik otomatis dicatat secara lokal di BitChord sepanjang tahun. Mulai putar musik untuk membangun Replay {year}.',
    replayMinutesListenedHeading: 'Menit Didengarkan',
    replayMinutesInYear: 'menit di {year}',
    replayPlaysRecorded: 'putaran tercatat',
    replayTopArtistsCount: 'artis teratas',
    replayTopArtistBadge: 'Artis #1',
    replayTopArtistsHeading: 'Artis Teratas',
    replayByTimeListened: 'Berdasarkan durasi dengar',
    replayTopSongsHeading: 'Lagu Teratas',
    replayClickToPlay: 'Klik untuk putar',
    replayTopAlbumsHeading: 'Album Teratas',
    replayMinShort: 'mnt',
    replayPlaySingular: 'putaran',
    replayPlayPlural: 'putaran',

    // Settings
    settingsTitle: 'Pengaturan',
    settingsSubtitle:
      'Akun YouTube Music, pipeline audio DSP, tampilan, preferensi konten, bahasa, dan add-on lossless.',
    sectionAccount: 'Akun',
    sectionAudioDsp: 'Pemutaran Audio & DSP',
    sectionContentPrefs: 'Preferensi Konten',
    sectionLyricsSources: 'Sumber Lirik',
    sectionIntegrations: 'Integrasi',
    sectionAppearance: 'Tampilan',
    sectionLocalSources: 'Musik Lokal & Jaringan',
    sectionSourcesRuntime: 'Sumber & Runtime',
    sectionBackupRestore: 'Cadangkan & Pulihkan',

    // Settings: Account
    accountYtmTitle: 'Akun YouTube Music',
    accountSavedCount: '{count} akun tersimpan',
    accountSignedInSummary: 'Masuk ke YouTube Music · {count} akun tersimpan',
    accountAddBtn: 'Tambah akun',
    accountSwitchTitle: 'Ganti Akun',
    accountSignInDesc:
      'Masuk secara native untuk menyinkronkan Musik Disukai, Playlist, Album Koleksi, Artis, dan Beranda personalmu.',
    accountSpotifyTitle: 'Akun Spotify',
    accountSpotifyDesc:
      'Masuk secara native tanpa ekstensi browser untuk menyinkronkan playlist dan Liked Songs Spotify ke koleksi lokal.',
    accountSpotifySignIn: 'Masuk ke Spotify',
    accountSpotifySignOut: 'Keluar',
    accountSpotifyConnected: 'Terhubung ke Spotify',

    // Settings: Audio & DSP
    dspZeroTouchBadge: 'Bypass Bit-Exact Tanpa Sentuhan',
    dspActiveBadge: 'DSP Aktif',
    dspOutputDeviceTitle: 'Perangkat Output',
    dspOutputDeviceDesc:
      'Pilih endpoint output Windows WASAPI secara langsung tanpa perlu memulai ulang aplikasi.',
    dspSystemDefault: 'Default Sistem (Windows)',
    dspDisconnected: 'Terputus',
    dspCrossfadeTitle: 'Crossfade Equal-Power',
    dspCrossfadeDesc:
      'Transisi halus antar lagu dengan daya konstan (0 dtk = bypass gapless bit-exact).',
    dspLoudnessTitle: 'Normalisasi kenyaringan',
    dspLoudnessDesc:
      'Samakan volume lagu secara otomatis menggunakan metadata stream loudnessDb YouTube Music.',
    dspSkipSilenceTitle: 'Lewati jeda hening',
    dspSkipSilenceDesc:
      'Otomatis lewati bagian hening berkepanjangan (< -60 dB lebih dari 1 detik).',
    dspBalanceTitle: 'Keseimbangan Stereo',
    dspBalanceDesc: 'Atur keseimbangan kanal stereo Kiri / Kanan.',
    dspBalanceResetTitle: 'Kembalikan keseimbangan ke Tengah',
    dspEqTitle: 'Equalizer 7-Band',
    dspEqDesc: 'Equalizer biquad IIR 7-band real-time (-12 dB hingga +12 dB) tanpa alokasi memori.',
    dspEqFlat: 'Datar',
    dspEqBassBoost: 'Bass Boost',
    dspEqVocal: 'Vokal',
    dspEqTreble: 'Treble',

    // Settings: Discord RPC
    discordTitle: 'Discord Rich Presence',
    discordDesc:
      'Aktifkan Discord Rich Presence secara native lewat Discord Desktop IPC tanpa ekstensi browser.',
    discordConnected: 'Terhubung ke Discord Desktop',
    discordDisabled: 'Nonaktif',
    discordNotDetected: 'Discord tidak terdeteksi',
    discordLosslessTitle: 'Tampilkan kualitas Hi-Res / Lossless di status',
    discordLosslessDesc:
      'Tampilkan format audio (mis. FLAC 24-bit/96kHz • BitChord) saat kursor diarahkan ke sampul album.',
    discordClearOnPauseTitle: 'Hapus status saat dijeda',
    discordClearOnPauseDesc:
      'Hapus aktivitas mendengarkan segera saat dijeda alih-alih menampilkan status jeda.',
    discordClientIdTitle: 'Application Client ID Kustom',
    discordClientIdDesc:
      'ID Aplikasi Discord Developer opsional. Kosongkan untuk memakai default BitChord ({defaultId}).',

    // Settings: Appearance, Zoom, Language
    themeTitle: 'Tema',
    themeDesc: 'Lapisan frosted glass beradaptasi dengan efek Windows 11 Mica / Acrylic.',
    themeDark: 'Gelap',
    themeLight: 'Terang',
    themeSystem: 'Sistem',
    zoomTitle: 'Tingkat Zoom',
    zoomSubtitle: 'Atur skala antarmuka WebView2 secara presisi tanpa distorsi.',
    zoomShortcutHint: 'Pintasan',
    zoomDense: 'Padat',
    zoomDefault: 'Default',
    zoomSpacious: 'Lega',
    zoomReset: 'Reset',
    languageTitle: 'Bahasa Aplikasi',
    languageDesc: 'Pilih bahasa antarmuka menyeluruh untuk seluruh bagian aplikasi.',
    languageIndonesian: 'Bahasa Indonesia',
    languageEnglish: 'English',

    // Settings: Content Preferences
    prefMusicOnlyTitle: 'Utamakan versi musik resmi (ATV)',
    prefMusicOnlyDesc:
      'Saat aktif, otomatis prioritaskan versi audio resmi (ATV) dibandingkan video musik ketika memutar item dari YouTube Music.',
    prefHideRecentsTitle: 'Sembunyikan Baru Diputar di Beranda',
    prefHideRecentsDesc: 'Sembunyikan rak Baru Diputar / Dengarkan Lagi dari halaman Beranda.',
    prefHideVideosTitle: 'Sembunyikan Video dari Beranda',
    prefHideVideosDesc: 'Sembunyikan rak video musik dan item video dari halaman Beranda.',
    prefHideTopPicksTitle: 'Sembunyikan Pilihan Teratas',
    prefHideTopPicksDesc: 'Sembunyikan rak Pilihan Cepat / Pilihan Teratas dari halaman Beranda.',
    prefHideMoodsTitle: 'Sembunyikan Mood & Genre',
    prefHideMoodsDesc: 'Sembunyikan rak suasana hati dan genre dari halaman Beranda.',
    prefShareActivityTitle: 'Bagikan Aktivitas Mendengarkan ke YouTube',
    prefShareActivityDesc: 'Catat lagu yang diputar di BitChord ke riwayat YouTube Music agar membentuk rekomendasi akunmu (perlu login).',
    sectionAppleMusic: 'Apple Music',
    prefAppleArtistArtTitle: 'Foto Artis Apple Music',
    prefAppleArtistArtDesc: 'Tampilkan foto editorial dan logo artis dari Apple Music di halaman Artis.',
    prefAppleAnimatedTitle: 'Sampul Bergerak',
    prefAppleAnimatedDesc: 'Putar sampul album animasi Apple Music di Sedang Diputar dan Detail Album (dijeda otomatis saat musik dijeda).',
    sectionListenTogether: 'Dengarkan Bersama',
    ltDescription: 'Dengarkan musik yang sama secara sinkron bersama teman.',
    ltCreateRoom: 'Buat Ruang',
    ltRoomCode: 'Kode ruang',
    ltCopy: 'Salin',
    ltCopied: 'Tersalin',
    ltJoinRoom: 'Gabung ke ruang',
    ltJoinPlaceholder: 'BC-XXXX',
    ltJoin: 'Gabung',
    ltLeave: 'Keluar',
    ltStopHosting: 'Akhiri sesi',
    ltConnecting: 'Menghubungkan…',
    ltHosting: 'Kamu host · {n} terhubung',
    ltJoined: 'Terhubung ke {host} · {n} terhubung',
    ltAdvanced: 'Lanjutan',
    ltCustomRelay: 'URL Relay Kustom (Opsional)',
    ltCustomRelayHint: 'Kosongkan untuk memakai server bawaan.',
    ltSave: 'Simpan',
    ltEffectiveRelay: 'Relay aktif',
    ltInvalidCode: 'Kode harus berformat BC-XXXX',
    ltOpen: 'Dengarkan Bersama',
    prefBlurLyricsTitle: 'Buramkan baris lirik tidak aktif',
    prefBlurLyricsDesc:
      'Terapkan efek blur halus pada baris lirik yang belum atau sudah lewat agar fokus tetap pada baris aktif.',

    // Settings: Lyrics Sources
    lyricsSourcesTitle: 'Prioritas Penyedia Lirik',
    lyricsSourcesDesc:
      'Atur urutan prioritas dan aktif/nonaktif ke-11 penyedia lirik untuk parallel race. Perubahan langsung berlaku pada pencarian berikutnya.',
    lyricsSourcesReset: 'Urutan Default',
    lyricsSourcesMoveUp: 'Naikkan prioritas',
    lyricsSourcesMoveDown: 'Turunkan prioritas',
    lyricsSourcesEnabledCount: 'aktif',
    lyricsWordSync: 'Sinkron Kata',
    lyricsLineSync: 'Sinkron Baris',
    lyricsPlainText: 'Teks Polos',

    // Settings: Local Music & Network Sources
    localIndexedTitle: 'Folder Terindeks & Jaringan Bersama',
    localIndexedDesc:
      'Memindai folder Windows lokal, jaringan SMB (\\\\server\\share), dan server WebDAV untuk file FLAC, WAV, ALAC, MP3, M4A, Opus, dan OGG.',
    localEmptyList:
      'Belum ada folder lokal atau jaringan bersama yang diatur. Tambahkan folder atau SMB/WebDAV di bawah.',
    localTrackCount: '{count} lagu',
    localAddFolderTitle: 'Tambah Folder Musik Lokal',
    localAddFolderDesc:
      'Pilih folder Windows atau masukkan path (mis. C:\\Users\\Kamu\\Music) untuk memindai lagu offline.',
    localBrowseBtn: 'Pilih',
    localAddFolderBtn: 'Tambah Folder',
    localFilterNonMusicTitle: 'Filter audio non-musik',
    localFilterNonMusicDesc:
      'Sembunyikan klip audio berdurasi kurang dari 30 detik agar rekaman suara dan efek sistem tidak memenuhi koleksi musik.',
    localNetworkTitle: 'Atur Jaringan Bersama SMB / WebDAV',
    localNetworkDesc:
      'Putar koleksi lossless langsung dari NAS atau server WebDAV cloud melalui Symphonia & WASAPI.',
    localDisplayNamePlaceholder: 'Nama Tampilan (opsional)',
    localUsernamePlaceholder: 'Nama Pengguna (opsional)',
    localPasswordPlaceholder: 'Kata Sandi (opsional)',
    localSaveShareBtn: 'Simpan Jaringan',
    localNoticeAdded: 'Menambahkan "{name}" dan mengindeks {count} lagu{filtered}.',
    localNoticeConfigured: 'Berhasil menyimpan sumber {kind} "{name}".',
    localNoticeScanned: 'Memindai {folders} sumber: {count} lagu terindeks{filtered}.',
    localNoticeFilteredSuffix: ' ({count} klip <30 dtk disembunyikan)',

    // Settings: Sources & Runtime
    runtimeAddonsTitle: 'Add-on Lossless Eksternal',
    runtimeAddonsCount: '{count} add-on manifest HTTP/JSON terpasang',
    runtimeManageAddonsBtn: 'Kelola Add-on',
    runtimeModeTitle: 'Mode Resolusi Lossless Add-on',
    runtimeModeDesc:
      'Pilih kapan add-on lossless dipanggil. Tidak ada auto-upgrade di tengah lagu.',
    runtimeModeBeforePlay: 'Resolve Sebelum Putar',
    runtimeModeBeforePlayDesc:
      'Resolve stream lossless dari add-on terlebih dahulu sebelum playback dimulai.',
    runtimeModeManual: 'Manual / On-Demand',
    runtimeModeManualDesc:
      'Langsung putar YouTube Music tanpa jeda; upgrade manual lewat Statistik Audio.',
    runtimeModeDisabled: 'Hanya YouTube Music',
    runtimeModeDisabledDesc:
      'Nonaktifkan lookup add-on dan selalu putar langsung dari YouTube Music.',
    runtimeCoreEngine: 'Mesin Inti',
    runtimeInnertubeClient: 'Klien InnerTube',

    // Settings: Backup & Restore
    backupReplaySummary: '{minutes} menit didengarkan · {plays} putaran tercatat tahun ini.',
    backupReplayEmpty: 'Lihat progres mendengarkan lokalmu untuk tahun ini kapan saja.',
    backupOpenReplay: 'Buka Replay',
    backupJsonTitle: 'Cadangan Data Lokal (JSON)',
    backupJsonDesc:
      'Ekspor atau pulihkan riwayat pemutaran, playlist lokal, add-on terpasang, dan pengaturan aplikasi dalam satu file JSON.',
    backupExportBtn: 'Ekspor data (JSON)',
    backupImportBtn: 'Impor data (JSON)',
    backupIncludeAddonsLabel: 'Sertakan URL add-on terpasang dalam cadangan',
    backupAddonsPrivacyNote:
      'Catatan privasi: URL add-on dapat memuat token akses privat pada path-nya. Biarkan tidak dicentang sebelum membagikan file cadangan.',
    backupExportedNotice: 'Cadangan berhasil diekspor sebagai {file}.',
    backupImportedNotice:
      'Berhasil memulihkan {history} riwayat, {playlists} playlist, {addons} add-on, dan {settings} pengaturan.',
  },
  en: {
    // Common
    commonRefresh: 'Refresh',
    commonRetry: 'Retry',
    commonTryAgain: 'Try Again',
    commonReset: 'Reset',
    commonSave: 'Save',
    commonCancel: 'Cancel',
    commonRemove: 'Remove',
    commonClose: 'Close',
    commonBack: 'Back',
    commonPlay: 'Play',
    commonPause: 'Pause',
    commonClear: 'Clear',
    commonMore: 'MORE',
    commonBrowse: 'Browse',
    commonSong: 'Song',
    commonSongs: 'Songs',
    commonArtist: 'Artist',
    commonArtists: 'Artists',
    commonAlbum: 'Album',
    commonAlbums: 'Albums',
    commonPlaylist: 'Playlist',
    commonPlaylists: 'Playlists',
    commonTime: 'Time',
    commonOff: 'Off',
    commonCenter: 'Center',
    commonCustom: 'Custom',
    commonDefault: 'Default',
    commonAll: 'All',
    commonLocal: 'Local',
    commonLoading: 'Loading...',
    commonCheckConnection: 'Check your internet connection and try again.',
    commonNothingHere: 'Nothing here yet.',

    // TitleBar
    titleMinimize: 'Minimize',
    titleMaximize: 'Maximize',
    titleRestore: 'Restore',
    titleClose: 'Close',
    titleMinimizeToTray: 'Minimize to System Tray',
    // Updater
    updateBtnLabel: 'Update BitChord now',
    updateBtnTooltip: 'v{version} is available',
    updateDownloading: 'Downloading {percent}%',
    updateVerifying: 'Verifying...',
    updateInstalling: 'Installing...',
    updateSectionTitle: 'App Updates',
    updateCurrentVersion: 'Current version',
    updateCheckBtn: 'Check for Updates',
    updateChecking: 'Checking...',
    updateUpToDate: 'Up to date',
    updateAvailableBadge: 'Update v{version} available',
    updateInstallBtn: 'Download & Install',
    updateReleaseNotes: 'Release notes',
    updateNoInstaller: 'No Windows installer found in this release.',
    updateCheckFailed: 'Update check failed',

    // TopSearchBar
    searchPlaceholder: 'Artists, Songs, Lyrics, and More',
    searchAria: 'Search',
    searchClear: 'Clear search',

    // Navigation (Sidebar)
    navSearch: 'Search',
    navHome: 'Home',
    navNew: 'New',
    navLibrary: 'Library',
    navRecentlyPlayed: 'Recently Played',
    navArtists: 'Artists',
    navAlbums: 'Albums',
    navSongs: 'Songs',
    navMadeForYou: 'Made for You',
    navLocalMusic: 'Local Music',
    navPlaylists: 'Playlists',
    navAllPlaylists: 'All Playlists',
    navSpotifyPlaylists: 'Spotify Playlists',
    navLikedMusic: 'Liked Music',
    navFavoriteSongs: 'Favorite Songs',
    navAddons: 'Add-ons',
    navSettings: 'Settings',
    navCloseSettings: 'Close Settings',
    navSignInYtm: 'Sign in with YouTube Music',
    navSwitchAccount: 'Switch Account',
    navSwitchAccountLower: 'Switch account',
    navAddAnotherAccount: 'Add another account',
    navConnectedServices: 'Connected Services',
    navConnectSpotify: 'Connect Spotify',
    navImportPlaylists: 'Import playlists',
    navSpotifyConnected: 'Spotify Connected',
    navDisconnectSpotify: 'Disconnect Spotify',
    navActiveAddonsTitle: '{count} active add-on(s)',

    // Home
    homeTitle: 'Home',
    homeRefresh: 'Refresh',
    homeUnableToLoad: 'Unable to load Home Feed',
    homeEmptyTitle: 'Your Home Feed is empty',
    homeEmptyDesc:
      'Search for any song, artist, or album in the top bar — BitChord automatically resolves lossless add-ons or falls back seamlessly to YouTube Music.',
    homeExploreMusic: 'Explore Music',
    homeYearInMusic: 'Your Year in Music',
    homeMinutesListened: '{minutes} minutes listened',
    homeStatsReady: 'Listening stats ready',
    homePlaysCount: '{count} plays',
    homeTopArtist: 'Top artist: {artist}',
    homeViewReplay: 'View Replay',

    // New / Explore
    newTitle: 'New',
    newUnableToLoad: 'Unable to load New & Explore',
    newEmptyTitle: 'No new releases available',
    newEmptyDesc: 'Try refreshing to fetch the latest YouTube Music Explore shelves.',

    // Search
    searchFilterAria: 'Filter search results',
    searchBrowseCategories: 'Browse Categories',
    searchFailed: 'Search failed',
    searchUnableToReach: 'Unable to reach YouTube Music.',
    searchNoResults: 'No Results',
    searchNoResultsDesc: 'Try a new search for something other than "{query}".',

    // Library
    libraryDiscoverMusic: 'Discover Music',
    libraryNoHistoryTitle: 'No listening history yet',
    libraryNoHistoryDesc: 'Songs you play in BitChord appear here immediately for quick replay.',
    libraryNoLikedTitle: 'No Liked Music yet',
    libraryNoLikedDesc: 'Songs you like on YouTube Music will appear here automatically.',
    libraryNoFavoritesTitle: 'No Favorite Songs yet',
    libraryNoFavoritesDesc:
      'Sign in with YouTube Music or tap the heart icon in the player bar to save your favorite tracks.',
    libraryScanning: 'Scanning...',
    libraryRescan: 'Rescan',
    libraryManageSources: 'Manage Sources',
    libraryNoLocalSourcesTitle: 'No local or network music sources yet',
    libraryNoLocalSourcesDesc:
      'Add Windows music folders, SMB shares (\\\\server\\share), or WebDAV servers in Settings to index and play FLAC, WAV, ALAC, MP3, M4A, Opus, and OGG files.',
    libraryNoLocalMatchesTitle: 'No matching audio tracks found',
    libraryNoLocalMatchesDesc:
      'Run a library scan or check your source filter / 30-second non-music filter in Settings.',
    libraryScanLibrary: 'Scan Library',
    libraryOpenSettings: 'Open Settings',
    libraryNoArtistsTitle: 'No Artists yet',
    libraryNoArtistsDesc:
      'Sign in with YouTube Music or play songs to see your library artists here.',
    libraryNoAlbumsTitle: 'No Albums yet',
    libraryNoAlbumsDesc:
      'Sign in with YouTube Music or save albums to see your collection here.',
    libraryPersonalizedMixesTitle: 'Personalized mixes',
    libraryPersonalizedMixesDesc:
      'Explore and play songs from Home or New to build your Made for You mixes.',
    librarySongCount: '{count} songs',
    spotifyPlaylistsTitle: 'Spotify Playlists',
    spotifyPlaylistsSubtitle:
      'Import and sync your Spotify playlists into local playlists — playback automatically routes through lossless FLAC add-ons or YouTube Music.',
    spotifySyncBtn: 'Sync / Import',
    spotifyResyncBtn: 'Re-sync',
    spotifySyncing: 'Syncing...',
    spotifySyncProgress: 'Matching {completed}/{total} tracks ({matched} matched)...',
    spotifySyncComplete:
      'Synced "{title}": {matched} of {total} tracks matched and saved to local playlists.',
    spotifySyncedBadge: 'Synced ({count})',
    spotifyOpenSynced: 'Open',
    spotifyEmptyTitle: 'No Spotify playlists found',
    spotifyEmptyDesc: 'Create or follow playlists on Spotify and refresh this list.',
    spotifySignInPromptTitle: 'Connect your Spotify account',
    spotifySignInPromptDesc:
      'Sign in natively to browse and sync all your Spotify playlists and Liked Songs.',
    spotifyUnableToLoad: 'Unable to load Spotify playlists',
    localPlaylistSourceSpotify: 'Spotify',
    localPlaylistSourceLocal: 'Local',

    // Album / Artist / Playlist / Browse Detail
    albumUnableToLoad: 'Unable to load Album',
    artistUnableToLoad: 'Unable to load Artist',
    artistShuffleTopSongs: 'Shuffle Top Songs',
    artistLatestRelease: 'Latest Release',
    artistTopSongs: 'Top Songs',
    artistAbout: 'About {name}',
    playlistLoadingTracks: 'Loading tracks...',
    playlistUnableToLoad: 'Unable to load {title}',
    playlistEmptyTitle: 'This playlist is empty',
    playlistEmptyDesc: 'Songs added to this YouTube Music playlist will appear here.',
    browseUnableToLoad: 'Unable to load {title}',

    // Player & Now Playing
    playerShuffle: 'Shuffle',
    playerPrevious: 'Previous',
    playerPlay: 'Play',
    playerPause: 'Pause',
    playerLoading: 'Loading',
    playerNext: 'Next',
    playerRepeat: 'Repeat',
    playerRepeatAll: 'Repeat all',
    playerRepeatOne: 'Repeat one',
    playerLyrics: 'Lyrics',
    playerUpNext: 'Up Next',
    playerVolume: 'Volume',
    playerMute: 'Mute',
    playerUnmute: 'Unmute',
    playerPlayNext: 'Play Next',
    playerAddToQueue: 'Add to Queue',
    playerGoToArtist: 'Go to Artist',
    playerGoToAlbum: 'Go to Album',
    playerAddLiked: 'Add to Liked Music',
    playerRemoveLiked: 'Remove from Liked Music',
    playerAddToPlaylist: 'Add to Playlist',
    playlistNewPlaylist: 'New Playlist',
    playlistNamePlaceholder: 'Playlist name',
    playlistCreateBtn: 'Create',
    playlistCreating: 'Creating...',
    playlistDestYoutube: 'YouTube Music',
    playlistDestLocal: 'Local Playlist',
    playlistDestLocalShort: 'Local',
    playlistNoneYet: 'No playlists yet. Create one above.',
    playerStatsForNerds: 'Stats for Nerds',
    playerOpenFullScreen: 'Open full screen player',
    playerMoreActions: 'More track actions',
    playerNothingPlaying: 'Nothing Playing',
    playerSelectTrackHint: 'Select a track from Home or Search',
    playerMinimizeNowPlaying: 'Minimize Now Playing',
    playerSeekPosition: 'Seek position',
    playerAddonFallbackNotice: 'Add-on audio source unavailable — switched to YouTube Music.',
    playerSwitchAudioQuality: 'Switch Audio Quality',

    // Queue / Right Side Panel
    queuePlayingFrom: 'Playing from {source}',
    queueEmptyTitle: 'Nothing in Up Next',
    queueEmptyDesc: 'Songs you play next or add to queue appear here.',
    queueUserQueue: 'User Queue',
    queueContinueFrom: 'Continue from {source}',
    queueContinuePlaying: 'Continue Playing',
    queueAutoplay: 'AutoPlay',
    queueAutoplayDesc: "Similar music, from YouTube Music's radio.",
    queueClosePanel: 'Close panel',

    // Lyrics
    lyricsNoTrackTitle: 'No Track Playing',
    lyricsNoTrackDesc: 'Play a song to view karaoke word-synced lyrics.',
    lyricsUnavailableTitle: 'Lyrics not available',
    lyricsUnavailableDesc: 'No matching lyrics found across enabled lyric providers for this track.',
    lyricsVideoUnavailableDesc: 'Synced lyrics are not available for music videos.',

    // Stats for Nerds Popover
    statsTitle: 'Audio Pipeline · Stats for Nerds',
    statsClose: 'Close Stats for Nerds',
    statsNoTelemetry:
      'No active decoder telemetry yet. Play a track to inspect measured WASAPI & Symphonia stats.',
    statsCodec: 'Codec (Measured)',
    statsSource: 'Source',
    statsSampleRate: 'Sample Rate',
    statsBitDepth: 'Bit Depth',
    statsBitrate: 'Bitrate',
    statsChannels: 'Channels',
    statsDspCrossfade: 'DSP Crossfade',
    statsZeroTouch: 'Zero-Touch Bypass',
    statsOutputPipeline: 'Output Pipeline',
    statsNativeLocalStream: 'Native Local / Network Stream',
    statsSelectQuality: 'Select Audio Quality',
    statsSwitchSeamless: 'Switch source without restarting track',
    statsYtmOriginal: 'Opus / AAC · Original stream',
    statsEnableAddonFirst: 'Enable an add-on first',
    statsRetryFlac: 'Try again · FLAC',
    statsFlacHiRes: 'FLAC / Hi-Res',
    statsLosslessUnavailable: 'Lossless version is not available for this track',
    statsLosslessFailed: 'Failed to upgrade to lossless stream',

    // Add-on Manager Modal
    addonManagerTitle: 'Add-on Manager',
    addonManagerSubtitle:
      'Remote HTTP/JSON lossless audio sources (falls back to YouTube Music automatically)',
    addonManagerClose: 'Close Add-on Manager',
    addonInstallLabel: 'Install via manifest.json URL',
    addonInstallBtn: 'Install',
    addonAlreadyInstalled: 'This add-on URL is already installed.',
    addonLoading: 'Loading installed add-ons...',
    addonEmptyTitle: 'No add-ons installed',
    addonEmptyDesc:
      'Paste a Stremio-style BitChord manifest.json URL above to unlock Hi-Res FLAC streaming.',
    addonActiveHealthy: 'Active & Healthy',
    addonDisabled: 'Disabled',
    addonLosslessVerified: 'Lossless Verified',
    addonDownloads: 'Downloads',
    addonAuthRequired: 'Auth Required',
    addonMoveUp: 'Move up priority',
    addonMoveDown: 'Move down priority',
    addonPreferredQuality: 'Preferred Stream Quality',
    addonConfirmRemove: 'Remove "{name}" permanently?',

    // Replay Modal
    replaySubtitle: 'Your local listening highlights from this year',
    replayDecemberSeason: 'December Season',
    replayCalculating: 'Calculating your Replay {year}...',
    replayNoHistoryTitle: 'No listening history for {year} yet',
    replayNoHistoryDesc:
      'Every song you listen to for at least 15 seconds is automatically recorded locally in BitChord throughout the year. Start playing music to build your Replay {year}.',
    replayMinutesListenedHeading: 'Minutes Listened',
    replayMinutesInYear: 'minutes in {year}',
    replayPlaysRecorded: 'plays recorded',
    replayTopArtistsCount: 'top artists',
    replayTopArtistBadge: '#1 Artist',
    replayTopArtistsHeading: 'Top Artists',
    replayByTimeListened: 'By time listened',
    replayTopSongsHeading: 'Top Songs',
    replayClickToPlay: 'Click to play',
    replayTopAlbumsHeading: 'Top Albums',
    replayMinShort: 'min',
    replayPlaySingular: 'play',
    replayPlayPlural: 'plays',

    // Settings
    settingsTitle: 'Settings',
    settingsSubtitle:
      'YouTube Music account, audio DSP pipeline, appearance, content preferences, language, and external lossless add-ons.',
    sectionAccount: 'Account',
    sectionAudioDsp: 'Audio Playback & DSP',
    sectionContentPrefs: 'Content Preferences',
    sectionLyricsSources: 'Lyrics Sources',
    sectionIntegrations: 'Integrations',
    sectionAppearance: 'Appearance',
    sectionLocalSources: 'Local Music & Network Sources',
    sectionSourcesRuntime: 'Sources & Runtime',
    sectionBackupRestore: 'Backup and Restore',

    // Settings: Account
    accountYtmTitle: 'YouTube Music Account',
    accountSavedCount: '{count} saved accounts',
    accountSignedInSummary: 'Signed in to YouTube Music · {count} saved accounts',
    accountAddBtn: 'Add account',
    accountSwitchTitle: 'Switch Account',
    accountSignInDesc:
      'Sign in natively to sync your Liked Music, Playlists, Library Albums, Artists, and personalized Home feed.',
    accountSpotifyTitle: 'Spotify Account',
    accountSpotifyDesc:
      'Sign in natively without a browser extension to sync your Spotify playlists and Liked Songs into your local library.',
    accountSpotifySignIn: 'Sign in to Spotify',
    accountSpotifySignOut: 'Sign out',
    accountSpotifyConnected: 'Connected to Spotify',

    // Settings: Audio & DSP
    dspZeroTouchBadge: 'Bit-Exact Zero-Touch Bypass',
    dspActiveBadge: 'DSP Active',
    dspOutputDeviceTitle: 'Output Device',
    dspOutputDeviceDesc:
      'Select an active Windows WASAPI output endpoint dynamically without restarting.',
    dspSystemDefault: 'System Default (Windows)',
    dspDisconnected: 'Disconnected',
    dspCrossfadeTitle: 'Equal-Power Crossfade',
    dspCrossfadeDesc:
      'Smooth constant-power transition between tracks (0s = bit-exact gapless bypass).',
    dspLoudnessTitle: 'Loudness normalization',
    dspLoudnessDesc:
      "Automatically level track volume using YouTube Music's loudnessDb stream metadata.",
    dspSkipSilenceTitle: 'Skip silence',
    dspSkipSilenceDesc:
      'Automatically skip extended silent passages (< -60 dB for more than 1 second).',
    dspBalanceTitle: 'Balance',
    dspBalanceDesc: 'Adjust stereo Left / Right channel balance.',
    dspBalanceResetTitle: 'Reset balance to Center',
    dspEqTitle: '7-Band Equalizer',
    dspEqDesc:
      'Real-time 7-band IIR biquad EQ (-12 dB to +12 dB) with zero-allocation processing.',
    dspEqFlat: 'Flat',
    dspEqBassBoost: 'Bass Boost',
    dspEqVocal: 'Vocal',
    dspEqTreble: 'Treble',

    // Settings: Discord RPC
    discordTitle: 'Discord Rich Presence',
    discordDesc:
      'Enable Discord Rich Presence natively over Discord Desktop IPC without any browser extension.',
    discordConnected: 'Connected to Discord Desktop',
    discordDisabled: 'Disabled',
    discordNotDetected: 'Discord not detected',
    discordLosslessTitle: 'Show Hi-Res / Lossless quality in status',
    discordLosslessDesc:
      'Display audio format (e.g. FLAC 24-bit/96kHz • BitChord) on cover art hover when playing lossless audio.',
    discordClearOnPauseTitle: 'Clear presence when paused',
    discordClearOnPauseDesc:
      'Remove your listening activity immediately on pause instead of showing a paused status.',
    discordClientIdTitle: 'Custom Application Client ID',
    discordClientIdDesc:
      "Optional Discord Developer Application ID. Leave empty to use BitChord's default ({defaultId}).",

    // Settings: Appearance, Zoom, Language
    themeTitle: 'Theme',
    themeDesc: 'Layered frosted glass adapts over Windows 11 Mica / Acrylic vibrancy.',
    themeDark: 'Dark',
    themeLight: 'Light',
    themeSystem: 'System',
    zoomTitle: 'Zoom level',
    zoomSubtitle: 'Adjust native WebView2 interface scaling crisply across all panels.',
    zoomShortcutHint: 'Shortcuts',
    zoomDense: 'Dense',
    zoomDefault: 'Default',
    zoomSpacious: 'Spacious',
    zoomReset: 'Reset',
    languageTitle: 'App Language',
    languageDesc: 'Choose the interface language across the entire application.',
    languageIndonesian: 'Indonesian (Bahasa Indonesia)',
    languageEnglish: 'English',

    // Settings: Content Preferences
    prefMusicOnlyTitle: 'Prefer music-only version (ATV)',
    prefMusicOnlyDesc:
      'When enabled, prioritize official audio tracks (ATV) over music videos when playing YouTube Music items.',
    prefHideRecentsTitle: 'Hide Recents from Home',
    prefHideRecentsDesc: 'Hide the Recently Played / Listen Again shelf on the Home feed.',
    prefHideVideosTitle: 'Hide Videos from Home',
    prefHideVideosDesc: 'Hide music video shelves and video items from the Home feed.',
    prefHideTopPicksTitle: 'Hide Top Picks',
    prefHideTopPicksDesc: 'Hide Quick Picks / Top Picks shelves from the Home feed.',
    prefHideMoodsTitle: 'Hide Moods & Genres',
    prefHideMoodsDesc: 'Hide Moods & Genres shelves from the Home feed.',
    prefShareActivityTitle: 'Share Listening Activity to YouTube',
    prefShareActivityDesc: 'Report songs played in BitChord to your YouTube Music history so they shape your account recommendations (requires sign-in).',
    sectionAppleMusic: 'Apple Music',
    prefAppleArtistArtTitle: 'Artist Art',
    prefAppleArtistArtDesc: 'Show Apple Music editorial artist photos and logos on Artist pages.',
    prefAppleAnimatedTitle: 'Animated Artwork',
    prefAppleAnimatedDesc: 'Play Apple Music motion covers in Now Playing and Album Detail (stops automatically when paused).',
    sectionListenTogether: 'Listen Together',
    ltDescription: 'Listen to the same music in sync with friends.',
    ltCreateRoom: 'Create Room',
    ltRoomCode: 'Room code',
    ltCopy: 'Copy',
    ltCopied: 'Copied',
    ltJoinRoom: 'Join Room',
    ltJoinPlaceholder: 'BC-XXXX',
    ltJoin: 'Join',
    ltLeave: 'Leave',
    ltStopHosting: 'End session',
    ltConnecting: 'Connecting…',
    ltHosting: 'You\'re hosting · {n} connected',
    ltJoined: 'Connected to {host} · {n} connected',
    ltAdvanced: 'Advanced',
    ltCustomRelay: 'Custom Relay URL (Optional)',
    ltCustomRelayHint: 'Leave empty to use the built-in server.',
    ltSave: 'Save',
    ltEffectiveRelay: 'Active relay',
    ltInvalidCode: 'Code must look like BC-XXXX',
    ltOpen: 'Listen Together',
    prefBlurLyricsTitle: 'Blur unfocused lyrics',
    prefBlurLyricsDesc:
      'Apply progressive blur to inactive lyric lines so the active singing line stays in focus.',

    // Settings: Lyrics Sources
    lyricsSourcesTitle: 'Lyrics Provider Priority',
    lyricsSourcesDesc:
      'Reorder or toggle all 11 lyrics providers used in the parallel race. Changes apply immediately on the next lookup.',
    lyricsSourcesReset: 'Default Order',
    lyricsSourcesMoveUp: 'Move up',
    lyricsSourcesMoveDown: 'Move down',
    lyricsSourcesEnabledCount: 'enabled',
    lyricsWordSync: 'Word Sync',
    lyricsLineSync: 'Line Sync',
    lyricsPlainText: 'Plain Text',

    // Settings: Local Music & Network Sources
    localIndexedTitle: 'Indexed Folders & Network Shares',
    localIndexedDesc:
      'Scans local Windows folders, SMB shares (\\\\server\\share), and WebDAV servers for FLAC, WAV, ALAC, MP3, M4A, Opus, and OGG files.',
    localEmptyList:
      'No local folders or network shares configured yet. Add a folder or SMB/WebDAV share below.',
    localTrackCount: '{count} tracks',
    localAddFolderTitle: 'Add Local Music Folder',
    localAddFolderDesc:
      'Browse for a Windows folder or enter a path (e.g. C:\\Users\\You\\Music) to scan for offline tracks.',
    localBrowseBtn: 'Browse',
    localAddFolderBtn: 'Add Folder',
    localFilterNonMusicTitle: 'Filter non-music audio',
    localFilterNonMusicDesc:
      'Hide audio clips shorter than 30 seconds so voice recordings and system sound effects do not clutter your music library.',
    localNetworkTitle: 'Configure SMB / WebDAV Network Share',
    localNetworkDesc:
      'Stream lossless libraries directly from your NAS or cloud WebDAV server via Symphonia & WASAPI.',
    localDisplayNamePlaceholder: 'Display Name (optional)',
    localUsernamePlaceholder: 'Username (optional)',
    localPasswordPlaceholder: 'Password (optional)',
    localSaveShareBtn: 'Save Network Share',
    localNoticeAdded: 'Added "{name}" and indexed {count} tracks{filtered}.',
    localNoticeConfigured: 'Configured {kind} share "{name}".',
    localNoticeScanned: 'Scanned {folders} sources: {count} tracks indexed{filtered}.',
    localNoticeFilteredSuffix: ' ({count} clips <30s hidden)',

    // Settings: Sources & Runtime
    runtimeAddonsTitle: 'External Lossless Add-ons',
    runtimeAddonsCount: '{count} installed HTTP/JSON manifest add-on(s)',
    runtimeManageAddonsBtn: 'Manage Add-ons',
    runtimeModeTitle: 'Lossless Add-on Resolution Mode',
    runtimeModeDesc:
      'Choose when lossless add-ons are queried. Never performs automatic mid-song upgrades.',
    runtimeModeBeforePlay: 'Resolve Before Play',
    runtimeModeBeforePlayDesc:
      'Resolve lossless streams from add-ons before playback starts.',
    runtimeModeManual: 'Manual / On-Demand',
    runtimeModeManualDesc:
      'Play YouTube Music immediately; upgrade manually via Stats for Nerds.',
    runtimeModeDisabled: 'YouTube Music Only',
    runtimeModeDisabledDesc:
      'Disable add-on lookups and always play directly from YouTube Music.',
    runtimeCoreEngine: 'Core Engine',
    runtimeInnertubeClient: 'InnerTube Client',

    // Settings: Backup & Restore
    backupReplaySummary: '{minutes} minutes listened · {plays} plays recorded this year.',
    backupReplayEmpty: 'View your local listening progress for the current year anytime.',
    backupOpenReplay: 'Open Replay',
    backupJsonTitle: 'Local Data Backup (JSON)',
    backupJsonDesc:
      'Export or restore your playback history, local playlists, installed add-ons, and app settings in a single JSON file.',
    backupExportBtn: 'Export data (JSON)',
    backupImportBtn: 'Import data (JSON)',
    backupIncludeAddonsLabel: 'Include installed add-on URLs in backup',
    backupAddonsPrivacyNote:
      'Privacy note: Add-on URLs may contain private access tokens in their path. Leave this unchecked before sharing your backup file.',
    backupExportedNotice: 'Backup exported as {file}.',
    backupImportedNotice:
      'Restored {history} history entries, {playlists} playlists, {addons} add-ons, and {settings} settings.',
  },
} as const;

export type I18nKey = keyof (typeof DICTIONARY)['en'];

export function translate(
  lang: AppLanguage,
  key: I18nKey,
  params?: Record<string, string | number>,
): string {
  let text: string = DICTIONARY[lang]?.[key] ?? DICTIONARY.en[key];
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      text = text.replace(new RegExp(`\\{${k}\\}`, 'g'), String(v));
    }
  }
  return text;
}

export function useI18n() {
  const { data: prefs } = useUiContentPreferencesQuery();
  const lang: AppLanguage = prefs?.appLanguage === 'id' ? 'id' : 'en';
  const t = (key: I18nKey, params?: Record<string, string | number>) => translate(lang, key, params);
  return { lang, t };
}
</file>

<file path="ui/src/components/LyricsView.tsx">
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Mic2, Minus, Plus, Sparkles } from 'lucide-react';
import { useTrackLyricsQuery, useUiContentPreferencesQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import {
  getPlaybackState,
  type LyricLine,
  type LyricSyllable,
  type PlaybackState,
} from '@/lib/tauri';
import {
  getLivePositionMs,
  subscribePlaybackClock,
  usePlayerStore,
} from '@/stores/usePlayerStore';

interface LyricsViewProps {
  /** Compact mode for the 300px right side panel; full mode for Full-Screen Now Playing. */
  variant?: 'panel' | 'fullscreen';
}

const DISTANCE_OPACITY = [1.0, 0.72, 0.56, 0.44, 0.34];
const DISTANCE_BLUR_PX = [0, 1.1, 2.0, 2.8, 3.4];

const LYRICS_OFFSETS_STORAGE_KEY = 'bitchord-lyrics-offsets-v1';
const LYRICS_OFFSET_STEP_MS = 500;
const LYRICS_OFFSET_MIN_MS = -30_000;
const LYRICS_OFFSET_MAX_MS = 30_000;
const LYRICS_OFFSETS_MAX_ENTRIES = 200;

function clampOffsetMs(ms: number): number {
  if (!Number.isFinite(ms)) return 0;
  return Math.max(LYRICS_OFFSET_MIN_MS, Math.min(LYRICS_OFFSET_MAX_MS, Math.round(ms)));
}

function readLyricsOffsets(): Record<string, number> {
  try {
    const raw = window.localStorage.getItem(LYRICS_OFFSETS_STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
    const result: Record<string, number> = {};
    for (const [key, val] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof val === 'number' && Number.isFinite(val)) {
        result[key] = clampOffsetMs(val);
      }
    }
    return result;
  } catch {
    return {};
  }
}

function loadLyricsOffsetMs(videoId: string | null): number {
  if (!videoId) return 0;
  const map = readLyricsOffsets();
  return map[videoId] ?? 0;
}

function saveLyricsOffsetMs(videoId: string, offsetMs: number): void {
  try {
    const map = readLyricsOffsets();
    const clamped = clampOffsetMs(offsetMs);
    delete map[videoId];
    if (clamped !== 0) {
      map[videoId] = clamped;
    }
    const keys = Object.keys(map);
    if (keys.length > LYRICS_OFFSETS_MAX_ENTRIES) {
      const excess = keys.length - LYRICS_OFFSETS_MAX_ENTRIES;
      for (let i = 0; i < excess; i++) {
        delete map[keys[i]];
      }
    }
    window.localStorage.setItem(LYRICS_OFFSETS_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Ignore storage quota or private mode errors.
  }
}

function formatOffsetSeconds(offsetMs: number): string {
  const secs = offsetMs / 1000;
  if (offsetMs > 0) return `+${secs.toFixed(1)}s`;
  if (offsetMs < 0) return `${secs.toFixed(1)}s`;
  return '0.0s';
}

const EMPTY_LINES: LyricLine[] = [];

function buildEffectiveSyllables(lines: LyricLine[], index: number): LyricSyllable[] {
  const line = lines[index];
  if (!line) return [];
  if (line.syllables.length > 0) {
    return line.syllables;
  }
  if (line.startMs == null) {
    return [];
  }

  const tokens = line.text.match(/\S+\s*/g);
  if (!tokens || tokens.length <= 1) {
    return [];
  }

  const startMs = line.startMs;
  const nextStartMs = lines[index + 1]?.startMs;
  const rawEndMs =
    line.endMs != null && line.endMs > startMs
      ? line.endMs
      : nextStartMs != null && nextStartMs > startMs
        ? nextStartMs
        : startMs + Math.min(6000, Math.max(1800, line.text.length * 85));

  const singDurationMs =
    Math.min(rawEndMs - startMs, Math.max(1500, line.text.length * 110)) * 0.9;
  const weights = tokens.map((token) => Math.max(1, token.trim().length));
  const totalWeight = weights.reduce((sum, w) => sum + w, 0);

  let cursorMs = startMs;
  return tokens.map((token, idx) => {
    const spanMs = (singDurationMs * weights[idx]) / totalWeight;
    const wordStartMs = cursorMs;
    const wordEndMs = idx === tokens.length - 1 ? startMs + singDurationMs : cursorMs + spanMs;
    cursorMs = wordEndMs;
    return {
      text: token,
      startMs: wordStartMs,
      endMs: wordEndMs,
    };
  });
}

function findActiveLineIndex(lines: LyricLine[], positionMs: number): number {
  let active = -1;
  for (let i = 0; i < lines.length; i++) {
    const start = lines[i].startMs;
    if (start != null && positionMs >= start) {
      active = i;
    } else if (start != null && start > positionMs) {
      break;
    }
  }
  return active;
}

function findActiveWordIndex(
  syllables: LyricSyllable[] | undefined,
  positionMs: number,
): number {
  if (!syllables || syllables.length === 0) return -1;
  let active = -1;
  for (let i = 0; i < syllables.length; i++) {
    const syl = syllables[i];
    if (positionMs >= syl.startMs) {
      active = i;
    } else {
      break;
    }
  }
  return active;
}

function isInterludeActive(lines: LyricLine[], activeLineIndex: number, positionMs: number): boolean {
  if (activeLineIndex < 0) return false;
  const cur = lines[activeLineIndex];
  const next = lines[activeLineIndex + 1];
  if (!cur?.endMs || !next?.startMs) return false;
  return positionMs > cur.endMs + 400 && next.startMs - positionMs > 1200;
}

interface LyricSyncState {
  activeLineIndex: number;
  activeWordIndex: number;
  showInterlude: boolean;
}

const INITIAL_SYNC: LyricSyncState = {
  activeLineIndex: -1,
  activeWordIndex: -1,
  showInterlude: false,
};

function computeSyncState(
  lines: LyricLine[],
  effectiveSyllablesByLine: LyricSyllable[][],
  isSynced: boolean,
  hasWordTokens: boolean,
  status: PlaybackState['status'],
  positionMs: number,
): LyricSyncState {
  if (!isSynced || lines.length === 0 || status === 'stopped') {
    return INITIAL_SYNC;
  }
  const activeLineIndex = findActiveLineIndex(lines, positionMs);
  const activeWordIndex =
    hasWordTokens && activeLineIndex >= 0
      ? findActiveWordIndex(effectiveSyllablesByLine[activeLineIndex], positionMs)
      : -1;
  const showInterlude = isInterludeActive(lines, activeLineIndex, positionMs);
  return { activeLineIndex, activeWordIndex, showInterlude };
}

export const LyricsView = memo(function LyricsView({ variant = 'panel' }: LyricsViewProps) {
  const trackId = usePlayerStore((s) => s.playback.currentTrack?.videoId ?? null);
  const trackTitle = usePlayerStore((s) => s.playback.currentTrack?.title ?? '');
  const trackArtist = usePlayerStore((s) => s.playback.currentTrack?.artist ?? '');
  const trackAlbum = usePlayerStore((s) => s.playback.currentTrack?.albumName ?? null);
  const trackDurationMs = usePlayerStore((s) => s.playback.currentTrack?.durationMs ?? null);
  const isMusicVideo = usePlayerStore((s) => Boolean(s.playback.currentTrack?.isVideo));
  const status = usePlayerStore((s) => s.playback.status);
  const seek = usePlayerStore((s) => s.seek);
  const isLyricsOpen = usePlayerStore((s) =>
    variant === 'fullscreen' ? s.nowPlayingOpen : s.sidePanel === 'lyrics',
  );

  const { data: doc, isLoading } = useTrackLyricsQuery(
    isMusicVideo ? null : trackId,
    trackTitle,
    trackArtist,
    trackAlbum,
    trackDurationMs,
  );
  const { data: prefs } = useUiContentPreferencesQuery();
  const { t } = useI18n();
  const blurUnfocusedLyrics = prefs?.blurUnfocusedLyrics ?? true;

  const containerRef = useRef<HTMLDivElement>(null);
  const lineRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const resumeTimerRef = useRef<number | null>(null);
  const isAutoScrollingRef = useRef(false);
  const hasInitialScrolledRef = useRef(false);

  const lines = doc?.lines ?? EMPTY_LINES;
  const isWordSynced = doc?.syncType === 'wordSynced';
  const isSynced = isWordSynced || doc?.syncType === 'lineSynced';
  const effectiveSyllablesByLine = useMemo(
    () => lines.map((_, idx) => buildEffectiveSyllables(lines, idx)),
    [lines],
  );
  const hasWordTokens = useMemo(
    () => isSynced && effectiveSyllablesByLine.some((syls) => syls.length > 0),
    [isSynced, effectiveSyllablesByLine],
  );

  // Per-track lyrics sync offset (persisted in localStorage).
  const [offsetState, setOffsetState] = useState<{ trackId: string | null; ms: number }>(() => ({
    trackId,
    ms: loadLyricsOffsetMs(trackId),
  }));
  const offsetMs = offsetState.trackId === trackId ? offsetState.ms : loadLyricsOffsetMs(trackId);

  useEffect(() => {
    setOffsetState({ trackId, ms: loadLyricsOffsetMs(trackId) });
  }, [trackId]);

  const updateOffsetMs = (nextMs: number) => {
    if (!trackId) return;
    const clamped = clampOffsetMs(nextMs);
    setOffsetState({ trackId, ms: clamped });
    saveLyricsOffsetMs(trackId, clamped);
  };

  // Always start with manual scroll pause disabled when LyricsView mounts/opens.
  const [isUserScrolling, setIsUserScrolling] = useState(false);
  // Synchronously compute active line index on initial render from current positionMs.
  const [syncState, setSyncState] = useState<LyricSyncState>(() =>
    computeSyncState(
      lines,
      effectiveSyllablesByLine,
      isSynced,
      hasWordTokens,
      status,
      Math.max(0, getLivePositionMs() + offsetMs),
    ),
  );

  // On mount, open, or track change: reset manual scroll state, scroll back to top (`scrollTop = 0`),
  // and fetch authoritative positionMs from the Rust backend so mid-song opens snap accurately.
  useEffect(() => {
    if (!isLyricsOpen) return;

    setIsUserScrolling(false);
    setSyncState(INITIAL_SYNC);
    hasInitialScrolledRef.current = false;
    if (resumeTimerRef.current !== null) {
      window.clearTimeout(resumeTimerRef.current);
      resumeTimerRef.current = null;
    }

    let scrollResetTimer: number | null = null;
    if (containerRef.current) {
      isAutoScrollingRef.current = true;
      containerRef.current.scrollTop = 0;
      scrollResetTimer = window.setTimeout(() => {
        isAutoScrollingRef.current = false;
      }, 80);
    }

    if (!trackId) {
      return () => {
        if (scrollResetTimer !== null) {
          window.clearTimeout(scrollResetTimer);
        }
      };
    }

    let cancelled = false;
    const expectedVideoId = trackId;
    const initialPosMs = getLivePositionMs();
    getPlaybackState()
      .then((fresh) => {
        if (cancelled) return;
        if (
          expectedVideoId &&
          fresh.currentTrack?.videoId &&
          fresh.currentTrack.videoId !== expectedVideoId
        ) {
          return;
        }
        if (Math.abs(fresh.positionMs - initialPosMs) > 1500) {
          hasInitialScrolledRef.current = false;
        }
        usePlayerStore.getState().applyStateChanged(fresh);
      })
      .catch(() => {
        // Ignore in non-Tauri browser preview.
      });

    return () => {
      cancelled = true;
      if (scrollResetTimer !== null) {
        window.clearTimeout(scrollResetTimer);
      }
    };
  }, [trackId, isLyricsOpen]);

  // Reset initial-scroll flag and scroll container to top whenever a new lyric document loads.
  useLayoutEffect(() => {
    hasInitialScrolledRef.current = false;
    if (containerRef.current) {
      isAutoScrollingRef.current = true;
      containerRef.current.scrollTop = 0;
      const clear = window.setTimeout(() => {
        isAutoScrollingRef.current = false;
      }, 80);
      return () => window.clearTimeout(clear);
    }
  }, [doc]);

  // Only update React state when activeLineIndex, activeWordIndex, or interlude changes.
  useEffect(() => {
    if (!isSynced || lines.length === 0 || status === 'stopped') {
      setSyncState((prev) =>
        prev.activeLineIndex === -1 && prev.activeWordIndex === -1 && !prev.showInterlude
          ? prev
          : INITIAL_SYNC,
      );
      return;
    }

    const evaluate = () => {
      const next = computeSyncState(
        lines,
        effectiveSyllablesByLine,
        isSynced,
        hasWordTokens,
        status,
        Math.max(0, getLivePositionMs() + offsetMs),
      );
      setSyncState((prev) => {
        if (
          prev.activeLineIndex === next.activeLineIndex &&
          prev.activeWordIndex === next.activeWordIndex &&
          prev.showInterlude === next.showInterlude
        ) {
          return prev;
        }
        return next;
      });
    };

    evaluate();
    const unsubscribe = subscribePlaybackClock(evaluate);

    // Low-frequency polling (50ms when word tokens exist, 100ms for plain line-sync), strictly stopped when not playing.
    let timerId: number | null = null;
    const intervalMs = hasWordTokens ? 50 : 100;

    const stopTimer = () => {
      if (timerId !== null) {
        window.clearInterval(timerId);
        timerId = null;
      }
    };

    const startTimer = () => {
      if (timerId !== null || status !== 'playing' || document.hidden) return;
      timerId = window.setInterval(evaluate, intervalMs);
    };

    const onVisibility = () => {
      if (document.hidden) {
        stopTimer();
      } else {
        evaluate();
        startTimer();
      }
    };

    document.addEventListener('visibilitychange', onVisibility);
    startTimer();

    return () => {
      stopTimer();
      unsubscribe();
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [isSynced, hasWordTokens, effectiveSyllablesByLine, lines, status, offsetMs]);

  // Synchronous active state on the very first render after lyrics load (before effect runs).
  const effectiveSync =
    isSynced && lines.length > 0 && syncState.activeLineIndex === -1 && !hasInitialScrolledRef.current
      ? computeSyncState(
          lines,
          effectiveSyllablesByLine,
          isSynced,
          hasWordTokens,
          status,
          Math.max(0, getLivePositionMs() + offsetMs),
        )
      : syncState;
  const { activeLineIndex, activeWordIndex, showInterlude } = effectiveSync;

  // Auto-scroll active line into center: instant ('auto') on initial open/load,
  // then smooth ('smooth') for subsequent line transitions, unless user manually scrolled.
  useLayoutEffect(() => {
    if (isUserScrolling || activeLineIndex < 0) return;
    const target = lineRefs.current[activeLineIndex];
    if (!target) return;

    const isInitial = !hasInitialScrolledRef.current;
    hasInitialScrolledRef.current = true;
    isAutoScrollingRef.current = true;

    target.scrollIntoView({
      behavior: isInitial ? 'auto' : 'smooth',
      block: 'center',
    });

    const clearDelayMs = isInitial ? 80 : 600;
    const clear = window.setTimeout(() => {
      isAutoScrollingRef.current = false;
    }, clearDelayMs);
    return () => window.clearTimeout(clear);
  }, [activeLineIndex, isUserScrolling, doc]);

  const handleManualScroll = () => {
    if (isAutoScrollingRef.current) return;
    setIsUserScrolling(true);
    if (resumeTimerRef.current !== null) {
      window.clearTimeout(resumeTimerRef.current);
      resumeTimerRef.current = null;
    }
    if (status !== 'playing') return;

    const container = containerRef.current;
    const activeEl = activeLineIndex >= 0 ? lineRefs.current[activeLineIndex] : null;
    let activeInViewport = false;
    if (container && activeEl) {
      const cRect = container.getBoundingClientRect();
      const aRect = activeEl.getBoundingClientRect();
      activeInViewport = aRect.top >= cRect.top && aRect.bottom <= cRect.bottom;
    }

    const delayMs = activeInViewport ? 600 : 5000;
    resumeTimerRef.current = window.setTimeout(() => {
      setIsUserScrolling(false);
    }, delayMs);
  };

  useEffect(() => {
    return () => {
      if (resumeTimerRef.current !== null) {
        window.clearTimeout(resumeTimerRef.current);
      }
    };
  }, []);

  if (!trackId) {
    return (
      <div className="flex h-full flex-col items-center justify-center px-6 text-center text-[var(--systemTertiary)]">
        <Mic2 className="mb-3 h-8 w-8 opacity-50" />
        <div className="text-[14px] font-semibold text-[var(--systemSecondary)]">
          {t('lyricsNoTrackTitle')}
        </div>
        <div className="mt-1 text-[12px]">{t('lyricsNoTrackDesc')}</div>
      </div>
    );
  }

  if (isMusicVideo) {
    return (
      <div className="flex h-full flex-col items-center justify-center px-6 text-center text-[var(--systemTertiary)]">
        <Mic2 className="mb-3 h-8 w-8 opacity-50" />
        <div className="text-[15px] font-semibold text-[var(--systemSecondary)]">
          {t('lyricsUnavailableTitle')}
        </div>
        <div className="mt-1 text-[12px]">{t('lyricsVideoUnavailableDesc')}</div>
      </div>
    );
  }

  if (isLoading) {
    return (
      <div className="space-y-4 px-5 py-10">
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <div
            key={i}
            className="h-6 animate-pulse rounded bg-white/10"
            style={{ width: `${55 + ((i * 17) % 38)}%` }}
          />
        ))}
      </div>
    );
  }

  if (!doc || lines.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center px-6 text-center text-[var(--systemTertiary)]">
        <Mic2 className="mb-3 h-8 w-8 opacity-50" />
        <div className="text-[15px] font-semibold text-[var(--systemSecondary)]">
          {t('lyricsUnavailableTitle')}
        </div>
        <div className="mt-1 text-[12px]">{t('lyricsUnavailableDesc')}</div>
      </div>
    );
  }

  const isFullscreen = variant === 'fullscreen';

  return (
    <div className="relative flex h-full flex-col overflow-hidden">
      <div
        ref={containerRef}
        onScroll={handleManualScroll}
        className={`lyrics-fade-mask no-scrollbar flex-1 overflow-y-auto will-change-transform ${
          isFullscreen ? 'px-6 py-[22vh]' : 'px-4 py-14'
        }`}
        style={{
          fontFamily: 'var(--font-lyrics)',
          willChange: 'transform',
          transform: 'translateZ(0)',
        }}
      >
        <div className={isFullscreen ? 'space-y-6' : 'space-y-4'}>
          {lines.map((line, idx) => {
            const isActive = idx === activeLineIndex;
            const distance = activeLineIndex >= 0 ? Math.min(4, Math.abs(idx - activeLineIndex)) : 0;
            const opacity = !isSynced
              ? 0.9
              : isUserScrolling
                ? 0.85
                : isActive
                  ? 1
                  : DISTANCE_OPACITY[distance];

            const isRightDuet = line.agent === 'v2' || line.agent === 'v2000';
            const fontSizeClass = isFullscreen
              ? line.isBacking
                ? 'text-[15px] md:text-[18px] xl:text-[21px]'
                : 'text-[26px] md:text-[30px] xl:text-[36px] 2xl:text-[42px]'
              : line.isBacking
                ? 'text-[12px]'
                : 'text-[19px]';

            const blurPx =
              blurUnfocusedLyrics &&
              isSynced &&
              !isUserScrolling &&
              activeLineIndex >= 0 &&
              !isActive &&
              distance <= 3 // distant lines rely on opacity only (no compositor blur layer)
                ? DISTANCE_BLUR_PX[distance]
                : 0;
            const syllables = effectiveSyllablesByLine[idx] ?? [];

            return (
              <div key={`${idx}-${line.startMs ?? 'p'}`}>
                <button
                  ref={(el) => {
                    lineRefs.current[idx] = el;
                  }}
                  type="button"
                  onClick={() => {
                    if (line.startMs != null) {
                      setIsUserScrolling(false);
                      seek(Math.max(0, line.startMs - offsetMs));
                    }
                  }}
                  className={`block w-full leading-[1.22] font-bold tracking-[-0.015em] transition-[opacity,transform,filter] duration-250 ${
                    isRightDuet ? 'text-right' : 'text-left'
                  } ${fontSizeClass} ${line.startMs != null ? 'cursor-pointer hover:opacity-100 hover:[filter:none]' : 'cursor-default'}`}
                  style={{
                    opacity,
                    filter: blurPx > 0 ? `blur(${blurPx}px)` : undefined,
                    transform: isActive && isSynced ? 'scale(1.03)' : 'scale(1)',
                    transformOrigin: isRightDuet ? 'right center' : 'left center',
                    color: isFullscreen ? '#ffffff' : 'var(--systemPrimary)',
                  }}
                >
                  {syllables.length > 0 && isSynced ? (
                    <span>
                      {syllables.map((syl, sIdx) => {
                        const isPast = isActive
                          ? sIdx < activeWordIndex
                          : activeLineIndex >= 0 && idx < activeLineIndex;
                        const isSinging = isActive && sIdx === activeWordIndex;
                        return (
                          <span
                            key={sIdx}
                            className="inline-block whitespace-pre-wrap transition-[opacity,transform] duration-150"
                            style={{
                              opacity: isPast || isSinging ? 1 : 0.45,
                              transform: isSinging ? 'translateY(-1.5px)' : 'translateY(0)',
                            }}
                          >
                            {syl.text}
                          </span>
                        );
                      })}
                    </span>
                  ) : (
                    line.text
                  )}
                </button>

                {isActive && showInterlude && (
                  <div className="mt-4 flex items-center gap-2 pl-1">
                    <span className="interlude-dot h-2 w-2 rounded-full bg-white/80" />
                    <span className="interlude-dot h-2 w-2 rounded-full bg-white/80" />
                    <span className="interlude-dot h-2 w-2 rounded-full bg-white/80" />
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>

      {/* Sync Offset & Provider Pills: semi-transparent without backdrop-filter */}
      <div className="pointer-events-none absolute right-3 bottom-3 flex items-center gap-1.5">
        {isSynced && (
          <div
            className="pointer-events-auto inline-flex items-center rounded-full border border-white/15 bg-black/55 p-0.5 text-[10px] font-semibold text-white/85"
            title="Lyrics sync offset"
          >
            <button
              type="button"
              onClick={() => updateOffsetMs(offsetMs - LYRICS_OFFSET_STEP_MS)}
              disabled={offsetMs <= LYRICS_OFFSET_MIN_MS}
              aria-label="Delay lyrics by 0.5 seconds"
              className="flex h-5 w-5 items-center justify-center rounded-full text-white/80 transition-colors hover:bg-white/15 hover:text-white disabled:cursor-not-allowed disabled:opacity-35"
            >
              <Minus className="h-2.5 w-2.5" />
            </button>
            <button
              type="button"
              onClick={() => updateOffsetMs(0)}
              title="Reset lyrics sync offset"
              aria-label={`Lyrics sync offset ${formatOffsetSeconds(offsetMs)}, click to reset`}
              className={`min-w-[38px] px-1 text-center font-mono text-[10px] tabular-nums transition-colors hover:text-white ${
                offsetMs !== 0 ? 'text-[var(--keyColor)]' : 'text-white/80'
              }`}
            >
              {formatOffsetSeconds(offsetMs)}
            </button>
            <button
              type="button"
              onClick={() => updateOffsetMs(offsetMs + LYRICS_OFFSET_STEP_MS)}
              disabled={offsetMs >= LYRICS_OFFSET_MAX_MS}
              aria-label="Advance lyrics by 0.5 seconds"
              className="flex h-5 w-5 items-center justify-center rounded-full text-white/80 transition-colors hover:bg-white/15 hover:text-white disabled:cursor-not-allowed disabled:opacity-35"
            >
              <Plus className="h-2.5 w-2.5" />
            </button>
          </div>
        )}
        <span className="pointer-events-auto inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-black/50 px-2.5 py-1 text-[10px] font-semibold text-white/85">
          <Sparkles className="h-3 w-3 text-[var(--keyColor)]" />
          <span>{doc.provider}</span>
          <span className="opacity-60">·</span>
          <span className="uppercase">{doc.syncType === 'wordSynced' ? 'Word Sync' : doc.syncType}</span>
        </span>
      </div>
    </div>
  );
});
</file>

<file path="ui/src/components/Sidebar.tsx">
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  Check,
  ChevronsUpDown,
  HardDrive,
  Heart,
  ListMusic,
  Loader2,
  LogIn,
  LogOut,
  Puzzle,
  Settings,
  User,
  UserPlus,
} from 'lucide-react';
import { LogoMark } from '@/components/icons/LogoMark';
import {
  AlbumsIcon,
  AllPlaylistsIcon,
  ArtistsIcon,
  HomeIcon,
  MadeForYouIcon,
  NewIcon,
  RecentlyAddedIcon,
  SearchIcon,
  SongsIcon,
  SpotifyIcon,
  type NavIconProps,
} from '@/components/icons/NavIcons';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import {
  useAddonsQuery,
  useLikedSongsQuery,
  useLocalPlaylistsQuery,
  useLocalTracksQuery,
  useSpotifyAuthMutations,
  useSpotifyAuthQuery,
  useUserPlaylistsQuery,
  useYouTubeAccountsQuery,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { useI18n, type I18nKey } from '@/lib/i18n';
import { usePlayerStore, type NavSection } from '@/stores/usePlayerStore';

interface SidebarProps {
  addonCount: number;
}

interface NavItem {
  id: NavSection;
  labelKey: I18nKey;
  Icon: (props: NavIconProps) => React.ReactNode;
}

const PRIMARY: NavItem[] = [
  { id: 'search', labelKey: 'navSearch', Icon: SearchIcon },
  { id: 'home', labelKey: 'navHome', Icon: HomeIcon },
  { id: 'new', labelKey: 'navNew', Icon: NewIcon },
];

const LIBRARY: NavItem[] = [
  { id: 'library-recent', labelKey: 'navRecentlyPlayed', Icon: RecentlyAddedIcon },
  { id: 'library-artists', labelKey: 'navArtists', Icon: ArtistsIcon },
  { id: 'library-albums', labelKey: 'navAlbums', Icon: AlbumsIcon },
  { id: 'library-songs', labelKey: 'navSongs', Icon: SongsIcon },
  { id: 'library-made-for-you', labelKey: 'navMadeForYou', Icon: MadeForYouIcon },
];

const itemClass =
  'group flex h-9 w-full items-center gap-2.5 mb-0.5 px-2.5 py-1 rounded-[11px] type-body-reduced text-[var(--systemPrimary)] text-left transition-[background-color] duration-150 hover:bg-[var(--systemQuinary)] aria-[current=page]:bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)]';
const iconClass =
  'inline-grid size-6 flex-none place-items-center transition-colors duration-200 text-[var(--systemPrimary)] group-aria-[current=page]:text-[var(--keyColor)]';
const sectionHeaderClass = 'mt-4 px-2 py-1 type-callout-emphasized text-[var(--systemSecondary)]';

export function Sidebar({ addonCount }: SidebarProps) {
  const { t } = useI18n();
  const activeSection = usePlayerStore((s) => s.activeSection);
  const detailStack = usePlayerStore((s) => s.detailStack);
  const currentDetail = detailStack[detailStack.length - 1] ?? null;
  const hasDetailOpen = detailStack.length > 0;
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const openPlaylist = usePlayerStore((s) => s.openPlaylist);
  const toggleSettings = usePlayerStore((s) => s.toggleSettings);
  const setAddonModalOpen = usePlayerStore((s) => s.setAddonModalOpen);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const currentSource = usePlayerStore((s) => s.playback.currentTrack?.playbackSource ?? null);
  const isPlaying = usePlayerStore(
    (s) => s.playback.status === 'playing' || s.playback.status === 'buffering',
  );

  const { data: addons } = useAddonsQuery();
  const { data: authStatus } = useYouTubeAuthQuery();
  const { data: accounts = [] } = useYouTubeAccountsQuery();
  const { signIn, switchAccount, removeAccount } = useYouTubeAuthMutations();
  const signedIn = Boolean(authStatus?.signedIn);
  const { data: userPlaylists = [] } = useUserPlaylistsQuery(signedIn);
  const { data: likedSongs = [] } = useLikedSongsQuery(signedIn);
  const { data: localTracks = [] } = useLocalTracksQuery();
  const { data: spotifyAuth } = useSpotifyAuthQuery();
  const { signIn: signInSpotify, signOut: signOutSpotify } = useSpotifyAuthMutations();
  const spotifySignedIn = Boolean(spotifyAuth?.signedIn);
  const { data: localPlaylists = [] } = useLocalPlaylistsQuery();

  const [switcherOpen, setSwitcherOpen] = useState(false);
  const [switcherPos, setSwitcherPos] = useState<{ left: number; bottom: number } | null>(null);
  const profileBtnRef = useRef<HTMLButtonElement>(null);
  const switcherMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!switcherOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (
        switcherMenuRef.current &&
        !switcherMenuRef.current.contains(target) &&
        profileBtnRef.current &&
        !profileBtnRef.current.contains(target)
      ) {
        setSwitcherOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setSwitcherOpen(false);
    };
    const onResize = () => setSwitcherOpen(false);
    window.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
  }, [switcherOpen]);

  const toggleSwitcher = () => {
    if (switcherOpen) {
      setSwitcherOpen(false);
      return;
    }
    const rect = profileBtnRef.current?.getBoundingClientRect();
    if (rect) {
      setSwitcherPos({
        left: Math.max(12, rect.left),
        bottom: Math.max(12, window.innerHeight - rect.top + 8),
      });
    }
    setSwitcherOpen(true);
  };

  const sidebarPlaylists = userPlaylists.filter((pl) => pl.id !== 'VLLM');
  const likedCount = signedIn && likedSongs.length > 0 ? likedSongs.length : favoriteTracks.length;

  const activeAddonCount = addons
    ? addons.filter((a) => a.enabled).length
    : addonCount;

  const handleNav = (id: NavSection) => {
    const samePage = !hasDetailOpen && activeSection === id;
    if (samePage) {
      document.getElementById('scrollable-page')?.scrollTo({ top: 0, behavior: 'smooth' });
      if (id === 'search') {
        window.dispatchEvent(new Event('bitchord:focus-search'));
      }
      return;
    }
    setActiveSection(id);
    if (id === 'search') {
      window.setTimeout(() => window.dispatchEvent(new Event('bitchord:focus-search')), 30);
    }
  };

  const renderNavItem = ({ id, labelKey, Icon }: NavItem) => {
    const selected = !hasDetailOpen && activeSection === id;
    return (
      <li key={id}>
        <button
          type="button"
          onClick={() => handleNav(id)}
          aria-current={selected ? 'page' : undefined}
          className={itemClass}
        >
          <Icon size={24} className={iconClass} />
          <span className="min-w-0 truncate">{t(labelKey)}</span>
        </button>
      </li>
    );
  };

  const inSettings = !hasDetailOpen && activeSection === 'settings';
  const favoritesPlaying = currentSource === 'Liked Music' || currentSource === 'Favorite Songs';

  return (
    <nav
      aria-label="Main"
      className="glass-pill absolute inset-y-0 left-0 z-30 flex w-[var(--web-navigation-width)] flex-col overflow-hidden rounded-none shadow-none! after:shadow-[inset_-1px_0_0_var(--glassMaterialInnerStroke)]!"
    >
      {/* Brand Wordmark */}
      <div className="relative z-1 mt-1 flex h-[56px] shrink-0 items-center px-[18px]">
        <button
          type="button"
          onClick={() => handleNav('home')}
          aria-label="BitChord, Home"
          className="inline-flex items-center gap-2 rounded-[6px] text-[var(--systemPrimary)]"
        >
          <LogoMark size={22} className="text-[var(--systemPrimary)]" />
          <span className="text-[19px] leading-[24px] font-bold tracking-[-0.01em]">
            BitChord
          </span>
        </button>
      </div>

      {/* Scrollable Navigation Sections */}
      <div className="relative z-1 min-h-0 flex-1 overflow-y-auto overscroll-contain px-3 py-1 [mask-image:linear-gradient(180deg,transparent_0%,#000_10px,#000_calc(100%-12px),transparent_100%)]">
        <ul className="flex flex-col">{PRIMARY.map(renderNavItem)}</ul>

        <h2 className={sectionHeaderClass}>{t('navLibrary')}</h2>
        <ul className="flex flex-col">
          {LIBRARY.map(renderNavItem)}
          <li>
            <button
              type="button"
              onClick={() => handleNav('library-local')}
              aria-current={!hasDetailOpen && activeSection === 'library-local' ? 'page' : undefined}
              className={itemClass}
            >
              <span className={iconClass}>
                <HardDrive size={17} strokeWidth={1.9} />
              </span>
              <span className="min-w-0 flex-1 truncate">{t('navLocalMusic')}</span>
              {localTracks.length > 0 && (
                <span className="tabular-nums ml-auto text-[11px] text-[var(--systemTertiary)]">
                  {localTracks.length}
                </span>
              )}
            </button>
          </li>
        </ul>

        <h2 className={sectionHeaderClass}>{t('navPlaylists')}</h2>
        <ul className="flex flex-col">
          <li>
            <button
              type="button"
              onClick={() => handleNav('library-playlists')}
              aria-current={!hasDetailOpen && activeSection === 'library-playlists' ? 'page' : undefined}
              className={itemClass}
            >
              <AllPlaylistsIcon size={24} className={iconClass} />
              <span className="min-w-0 truncate">{t('navAllPlaylists')}</span>
            </button>
          </li>
          <li>
            <button
              type="button"
              onClick={() => handleNav('playlist-favorites')}
              aria-current={!hasDetailOpen && activeSection === 'playlist-favorites' ? 'page' : undefined}
              className={itemClass}
            >
              <span className={iconClass}>
                <Heart size={16} strokeWidth={1.9} />
              </span>
              <span className="min-w-0 flex-1 truncate">
                {signedIn ? t('navLikedMusic') : t('navFavoriteSongs')}
              </span>
              {favoritesPlaying ? (
                <PlayingIndicator
                  playing={isPlaying}
                  plate={false}
                  className="ml-auto shrink-0 text-[var(--keyColor)]"
                />
              ) : likedCount > 0 ? (
                <span className="tabular-nums ml-auto text-[11px] text-[var(--systemTertiary)]">
                  {likedCount}
                </span>
              ) : null}
            </button>
          </li>

          {spotifySignedIn && (
            <li>
              <button
                type="button"
                onClick={() => handleNav('library-spotify')}
                aria-current={
                  !hasDetailOpen && activeSection === 'library-spotify' ? 'page' : undefined
                }
                className={itemClass}
              >
                <span className="inline-grid size-6 flex-none place-items-center text-[#1db954]">
                  <SpotifyIcon size={17} />
                </span>
                <span className="min-w-0 flex-1 truncate">{t('navSpotifyPlaylists')}</span>
              </button>
            </li>
          )}

          {localPlaylists.map((playlist) => {
            const selected =
              currentDetail?.kind === 'playlist' && currentDetail.browseId === playlist.id;
            const playlistPlaying = currentSource === playlist.title;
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
                  aria-current={selected ? 'page' : undefined}
                  className={itemClass}
                >
                  <span
                    className={
                      isSpotifySynced
                        ? 'inline-grid size-6 flex-none place-items-center text-[#1db954]'
                        : iconClass
                    }
                  >
                    {isSpotifySynced ? (
                      <SpotifyIcon size={15} />
                    ) : (
                      <ListMusic size={16} strokeWidth={1.8} />
                    )}
                  </span>
                  <span className="min-w-0 flex-1 truncate">{playlist.title}</span>
                  {playlistPlaying ? (
                    <PlayingIndicator
                      playing={isPlaying}
                      plate={false}
                      className="ml-auto shrink-0 text-[var(--keyColor)]"
                    />
                  ) : playlist.trackCount > 0 ? (
                    <span className="tabular-nums ml-auto text-[11px] text-[var(--systemTertiary)]">
                      {playlist.trackCount}
                    </span>
                  ) : null}
                </button>
              </li>
            );
          })}

          {signedIn &&
            sidebarPlaylists.map((playlist) => {
              const selected =
                currentDetail?.kind === 'playlist' && currentDetail.browseId === playlist.id;
              const playlistPlaying = currentSource === playlist.title;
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
                    aria-current={selected ? 'page' : undefined}
                    className={itemClass}
                  >
                    <span className={iconClass}>
                      <ListMusic size={16} strokeWidth={1.8} />
                    </span>
                    <span className="min-w-0 flex-1 truncate">{playlist.title}</span>
                    {playlistPlaying && (
                      <PlayingIndicator
                        playing={isPlaying}
                        plate={false}
                        className="ml-auto shrink-0 text-[var(--keyColor)]"
                      />
                    )}
                  </button>
                </li>
              );
            })}
        </ul>
      </div>

      {/* Bottom Desktop Controls: Account Profile Card + Add-on Manager Trigger + Footer/Settings */}
      <div className="relative z-1 flex shrink-0 flex-col gap-2 border-t border-[var(--labelDivider)]/50 px-3 pt-2.5 pb-4">
        {signedIn ? (
          <button
            ref={profileBtnRef}
            type="button"
            onClick={toggleSwitcher}
            aria-expanded={switcherOpen}
            aria-haspopup="menu"
            title="Switch YouTube Music account"
            className="flex w-full items-center gap-2.5 rounded-[11px] border border-[var(--labelDivider)]/70 bg-[var(--systemQuinary)] px-2.5 py-2 text-left transition-colors hover:bg-[var(--systemQuaternary)]/70"
          >
            {authStatus?.avatarUrl ? (
              <img
                src={authStatus.avatarUrl}
                alt={authStatus.displayName ?? 'YouTube Music'}
                referrerPolicy="no-referrer"
                className="size-7 shrink-0 rounded-full object-cover"
              />
            ) : (
              <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/20 text-[var(--keyColor)]">
                <User size={14} strokeWidth={2.2} />
              </div>
            )}
            <div className="min-w-0 flex-1">
              <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                {authStatus?.displayName || 'YouTube Music'}
              </div>
              <div className="truncate text-[10.5px] leading-[13px] text-[var(--systemSecondary)]">
                {authStatus?.email || t('navSwitchAccountLower')}
              </div>
            </div>
            <ChevronsUpDown
              size={14}
              strokeWidth={2}
              className="shrink-0 text-[var(--systemSecondary)]"
            />
          </button>
        ) : (
          <button
            type="button"
            onClick={() => signIn.mutate(false)}
            disabled={signIn.isPending}
            className="flex h-9 w-full items-center justify-center gap-2 rounded-[11px] bg-[var(--keyColor)]/15 px-3 text-[12.5px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25 disabled:opacity-50"
          >
            <LogIn size={15} strokeWidth={2.1} />
            <span className="truncate">{t('navSignInYtm')}</span>
          </button>
        )}

        <button
          type="button"
          onClick={() => setAddonModalOpen(true)}
          className={itemClass}
        >
          <span className="inline-grid size-6 flex-none place-items-center text-[var(--keyColor)]">
            <Puzzle size={17} strokeWidth={1.9} />
          </span>
          <span className="min-w-0 flex-1 truncate">{t('navAddons')}</span>
          <span
            className={`tabular-nums ml-auto rounded-full px-1.5 py-0.5 text-[10px] leading-[12px] font-semibold ${
              activeAddonCount > 0
                ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)]'
                : 'bg-[var(--systemQuaternary)] text-[var(--systemSecondary)]'
            }`}
            title={t('navActiveAddonsTitle', { count: activeAddonCount })}
          >
            {activeAddonCount}
          </span>
        </button>

        <div className="flex items-center justify-between gap-2 px-1">
          <span className="truncate type-callout text-[var(--systemTertiary)]">
            WASAPI Hi-Res Audio
          </span>
          <button
            type="button"
            onClick={toggleSettings}
            aria-label={inSettings ? t('navCloseSettings') : t('navSettings')}
            title={inSettings ? t('navCloseSettings') : t('navSettings')}
            aria-current={inSettings ? 'page' : undefined}
            className="grid size-7 flex-none place-items-center rounded-[8px] text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)] aria-[current=page]:bg-[var(--systemQuinary)] aria-[current=page]:text-[var(--keyColor)]"
          >
            <Settings size={17} strokeWidth={1.9} />
          </button>
        </div>
      </div>

      {switcherOpen &&
        switcherPos &&
        createPortal(
          <div
            ref={switcherMenuRef}
            role="menu"
            aria-label="Switch Account"
            style={{ left: `${switcherPos.left}px`, bottom: `${switcherPos.bottom}px` }}
            className="glass-pill animate-menu-in fixed z-50 w-[264px] rounded-[14px] text-[12.5px] text-[var(--systemPrimary)]"
          >
            <div className="relative max-h-[calc(100vh-24px)] overflow-y-auto rounded-[14px] p-1.5">
            <div className="px-2.5 pt-1.5 pb-1 text-[10.5px] font-semibold tracking-[0.08em] text-[var(--systemTertiary)] uppercase">
              {t('navSwitchAccount')}
            </div>

            <div className="max-h-[200px] space-y-0.5 overflow-y-auto">
              {accounts.map((acc) => {
                const isSwitchingThis =
                  switchAccount.isPending && switchAccount.variables === acc.accountId;
                const isRemovingThis =
                  removeAccount.isPending && removeAccount.variables === acc.accountId;
                return (
                  <div
                    key={acc.accountId}
                    className={`flex items-center gap-2 rounded-[9px] px-2 py-1.5 transition-colors ${
                      acc.isActive ? 'bg-white/10' : 'hover:bg-white/8'
                    }`}
                  >
                    <button
                      type="button"
                      role="menuitem"
                      disabled={switchAccount.isPending || removeAccount.isPending}
                      onClick={() => {
                        if (!acc.isActive) {
                          switchAccount.mutate(acc.accountId, {
                            onSuccess: () => setSwitcherOpen(false),
                          });
                        } else {
                          setSwitcherOpen(false);
                        }
                      }}
                      className="flex min-w-0 flex-1 items-center gap-2.5 text-left disabled:opacity-60"
                    >
                      {acc.avatarUrl ? (
                        <img
                          src={acc.avatarUrl}
                          alt={acc.displayName ?? 'YouTube Music'}
                          referrerPolicy="no-referrer"
                          className="size-7 shrink-0 rounded-full object-cover"
                        />
                      ) : (
                        <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/20 text-[var(--keyColor)]">
                          <User size={13} strokeWidth={2.2} />
                        </div>
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                          {acc.displayName || 'YouTube Music'}
                        </div>
                        <div className="truncate text-[10.5px] leading-[13px] text-[var(--systemSecondary)]">
                          {acc.email || `AuthUser ${acc.authUser}`}
                        </div>
                      </div>
                      {isSwitchingThis ? (
                        <Loader2 size={14} className="shrink-0 animate-spin text-[var(--keyColor)]" />
                      ) : acc.isActive ? (
                        <Check size={14} strokeWidth={2.5} className="shrink-0 text-[var(--keyColor)]" />
                      ) : null}
                    </button>

                    <button
                      type="button"
                      disabled={removeAccount.isPending || switchAccount.isPending}
                      onClick={(e) => {
                        e.stopPropagation();
                        removeAccount.mutate(acc.accountId, {
                          onSuccess: (next) => {
                            if (!next.signedIn) setSwitcherOpen(false);
                          },
                        });
                      }}
                      title={`Sign out ${acc.displayName || 'account'}`}
                      aria-label={`Remove ${acc.displayName || 'account'}`}
                      className="grid size-6 shrink-0 place-items-center rounded-[6px] text-[var(--systemTertiary)] transition-colors hover:bg-white/10 hover:text-[#ff6961] disabled:opacity-50"
                    >
                      {isRemovingThis ? (
                        <Loader2 size={12} className="animate-spin" />
                      ) : (
                        <LogOut size={12} strokeWidth={2} />
                      )}
                    </button>
                  </div>
                );
              })}
            </div>

            <div className="my-1 border-t border-[var(--vibrantDivider)]" />

            <button
              type="button"
              role="menuitem"
              disabled={signIn.isPending}
              onClick={() => {
                setSwitcherOpen(false);
                signIn.mutate(true);
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left font-semibold text-[var(--keyColor)] transition-colors hover:bg-white/10 disabled:opacity-50"
            >
              <UserPlus size={14} strokeWidth={2.2} />
              <span>{t('navAddAnotherAccount')}</span>
            </button>

            <div className="my-1.5 border-t border-[var(--labelDivider)]" />

            <div className="px-2.5 pt-0.5 pb-1 text-[10.5px] font-semibold tracking-[0.08em] text-[var(--systemTertiary)] uppercase">
              {t('navConnectedServices')}
            </div>

            {spotifySignedIn ? (
              <div className="flex items-center gap-2 rounded-[9px] px-2 py-1.5 transition-colors hover:bg-white/8">
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setSwitcherOpen(false);
                    setActiveSection('library-spotify');
                  }}
                  className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                >
                  {spotifyAuth?.avatarUrl ? (
                    <div className="relative size-7 shrink-0">
                      <img
                        src={spotifyAuth.avatarUrl}
                        alt={spotifyAuth.displayName ?? 'Spotify'}
                        referrerPolicy="no-referrer"
                        className="size-7 rounded-full object-cover"
                      />
                      <span className="absolute -right-0.5 -bottom-0.5 grid size-3.5 place-items-center rounded-full bg-black text-[#1db954]">
                        <SpotifyIcon size={11} />
                      </span>
                    </div>
                  ) : (
                    <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
                      <SpotifyIcon size={15} />
                    </div>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                      {spotifyAuth?.displayName || t('navSpotifyConnected')}
                    </div>
                    <div className="truncate text-[10.5px] leading-[13px] text-[#1db954]">
                      {t('navSpotifyConnected')}
                    </div>
                  </div>
                </button>

                <button
                  type="button"
                  disabled={signOutSpotify.isPending}
                  onClick={(e) => {
                    e.stopPropagation();
                    signOutSpotify.mutate();
                  }}
                  title={t('navDisconnectSpotify')}
                  aria-label={t('navDisconnectSpotify')}
                  className="grid size-6 shrink-0 place-items-center rounded-[6px] text-[var(--systemTertiary)] transition-colors hover:bg-white/10 hover:text-[#ff6961] disabled:opacity-50"
                >
                  {signOutSpotify.isPending ? (
                    <Loader2 size={12} className="animate-spin" />
                  ) : (
                    <LogOut size={12} strokeWidth={2} />
                  )}
                </button>
              </div>
            ) : (
              <button
                type="button"
                role="menuitem"
                disabled={signInSpotify.isPending}
                onClick={() => {
                  setSwitcherOpen(false);
                  signInSpotify.mutate();
                }}
                className="flex w-full items-center gap-2.5 rounded-[9px] px-2 py-1.5 text-left transition-colors hover:bg-white/10 disabled:opacity-50"
              >
                <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
                  {signInSpotify.isPending ? (
                    <Loader2 size={14} className="animate-spin" />
                  ) : (
                    <SpotifyIcon size={15} />
                  )}
                </div>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                    {t('navConnectSpotify')}
                  </div>
                  <div className="truncate text-[10.5px] leading-[13px] text-[var(--systemSecondary)]">
                    {t('navImportPlaylists')}
                  </div>
                </div>
              </button>
            )}
            </div>
          </div>,
          document.body,
        )}
    </nav>
  );
}
</file>

<file path="ui/src/components/PlayerBar.tsx">
import { useEffect, useRef, useState } from 'react';
import {
  AudioWaveform,
  Disc3,
  Heart,
  Loader2,
  Maximize2,
  Users,
  X,
} from 'lucide-react';
import { ClickableArtists } from '@/components/CatalogShelfView';
import { LogoMark } from '@/components/icons/LogoMark';
import { TrackActionMenu } from '@/components/TrackActionMenu';
import {
  BackwardIcon,
  ExplicitBadge,
  ForwardIcon,
  LyricsActiveIcon,
  LyricsIcon,
  PlayPauseIcon,
  RepeatIcon,
  RepeatOneIcon,
  ShuffleIcon,
  UpNextIcon,
  VolumeIcon,
} from '@/components/icons/Transport';
import {
  useLikedSongsQuery,
  useListenTogetherState,
  useToggleLikedTrackMutation,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { useProgressRefs } from '@/hooks/useProgressRefs';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatAudioBadge } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const VOLUME_LEAVE_GRACE_MS = 450;

const controlBtn =
  'inline-flex items-center justify-center rounded-[6px] leading-none transition-colors disabled:opacity-40';
const toggleBtn = `${controlBtn} size-7 text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)] aria-pressed:bg-[var(--systemQuinary)] aria-pressed:text-[var(--systemPrimary)]`;
const transportBtn = `${controlBtn} size-7 text-[var(--systemPrimary)]`;
const actionBtnBase =
  'h-7 w-6 items-center justify-center rounded-[6px] leading-none text-[var(--systemSecondary)] transition-colors hover:text-[var(--systemPrimary)] aria-pressed:bg-[var(--systemQuinary)] aria-pressed:text-[var(--systemPrimary)]';
const actionBtn = `inline-flex ${actionBtnBase}`;

export function PlayerBar() {
  const { t } = useI18n();
  const playback = usePlayerStore((s) => s.playback);
  const volume = usePlayerStore((s) => s.volume);
  const muted = usePlayerStore((s) => s.muted);
  const queue = usePlayerStore((s) => s.queue);
  const isShuffled = usePlayerStore((s) => s.isShuffled);
  const sidePanel = usePlayerStore((s) => s.sidePanel);
  const nowPlayingOpen = usePlayerStore((s) => s.nowPlayingOpen);
  const toggleSidePanel = usePlayerStore((s) => s.toggleSidePanel);
  const setNowPlayingOpen = usePlayerStore((s) => s.setNowPlayingOpen);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);
  const setListenTogetherModalOpen = usePlayerStore((s) => s.setListenTogetherModalOpen);
  const { data: listenTogether } = useListenTogetherState();
  const listenTogetherActive =
    listenTogether?.status === 'hosting' || listenTogether?.status === 'joined';
  const playbackNotice = usePlayerStore((s) => s.playbackNotice);
  const clearPlaybackNotice = usePlayerStore((s) => s.clearPlaybackNotice);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const prevPulse = usePlayerStore((s) => s.prevPulse);
  const nextPulse = usePlayerStore((s) => s.nextPulse);
  const { data: authStatus } = useYouTubeAuthQuery();
  const signedIn = Boolean(authStatus?.signedIn);
  const { data: remoteLikedSongs = [] } = useLikedSongsQuery(signedIn);
  const toggleLikedMutation = useToggleLikedTrackMutation();

  const togglePlayPause = usePlayerStore((s) => s.togglePlayPause);
  const nextTrack = usePlayerStore((s) => s.nextTrack);
  const previousTrack = usePlayerStore((s) => s.previousTrack);
  const seek = usePlayerStore((s) => s.seek);
  const setScrubbing = usePlayerStore((s) => s.setScrubbing);
  const isScrubbing = usePlayerStore((s) => s.isScrubbing);
  const changeVolume = usePlayerStore((s) => s.changeVolume);
  const toggleMute = usePlayerStore((s) => s.toggleMute);
  const cycleRepeat = usePlayerStore((s) => s.cycleRepeat);
  const toggleShuffle = usePlayerStore((s) => s.toggleShuffle);
  const openAlbum = usePlayerStore((s) => s.openAlbum);

  const [volumeOpen, setVolumeOpen] = useState(false);
  const [draggingVolume, setDraggingVolume] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [pressed, setPressed] = useState(false);
  const [shufflePulse, setShufflePulse] = useState(0);
  const [repeatPulse, setRepeatPulse] = useState(0);

  const volumeLeaveTimer = useRef<number | null>(null);
  const actionsRowRef = useRef<HTMLDivElement>(null);
  const scrubberRef = useRef<HTMLDivElement>(null);

  const track = playback.currentTrack;
  const isPlaying = playback.status === 'playing';
  const isLoading = playback.status === 'buffering';
  const durationMs = playback.durationMs || track?.durationMs || 0;
  const volumeLevel = muted ? 0 : volume;
  const qualityBadge = formatAudioBadge(playback.audioFormat);
  const isLossless = Boolean(playback.audioFormat?.isLossless);
  const isHiRes = Boolean(playback.audioFormat?.isHiRes);
  const isLiked = Boolean(
    track &&
      (signedIn
        ? remoteLikedSongs.some((t) => t.videoId === track.videoId)
        : favoriteTracks.some((t) => t.videoId === track.videoId)),
  );
  const handleToggleLike = () => {
    if (!track) return;
    toggleLikedMutation.mutate({ track, nextLiked: !isLiked, signedIn });
  };

  const { barRef, elapsedRef, remainingRef } = useProgressRefs({
    playing: isPlaying,
    enabled: Boolean(track) && !nowPlayingOpen,
    fallbackDurationMs: durationMs,
  });

  const openVolume = () => {
    if (volumeLeaveTimer.current !== null) {
      window.clearTimeout(volumeLeaveTimer.current);
      volumeLeaveTimer.current = null;
    }
    setMenuOpen(false);
    setVolumeOpen(true);
  };

  const scheduleCloseVolume = () => {
    if (draggingVolume) return;
    if (volumeLeaveTimer.current !== null) {
      window.clearTimeout(volumeLeaveTimer.current);
    }
    volumeLeaveTimer.current = window.setTimeout(() => {
      setVolumeOpen(false);
      volumeLeaveTimer.current = null;
    }, VOLUME_LEAVE_GRACE_MS);
  };

  useEffect(() => {
    return () => {
      if (volumeLeaveTimer.current !== null) {
        window.clearTimeout(volumeLeaveTimer.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!draggingVolume) return;
    const stop = () => setDraggingVolume(false);
    window.addEventListener('pointerup', stop);
    window.addEventListener('pointercancel', stop);
    return () => {
      window.removeEventListener('pointerup', stop);
      window.removeEventListener('pointercancel', stop);
    };
  }, [draggingVolume]);

  useEffect(() => {
    const el = actionsRowRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!volumeOpen && !(e.target as HTMLElement | null)?.closest('[data-volume-trigger]')) {
        return;
      }
      e.preventDefault();
      openVolume();
      const step = e.deltaY < 0 ? 0.05 : -0.05;
      const current = usePlayerStore.getState().volume;
      usePlayerStore.getState().changeVolume(Math.min(1, Math.max(0, current + step)));
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [volumeOpen]);

  const ratioFromClientX = (clientX: number) => {
    const rect = scrubberRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return 0;
    return Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
  };

  const handleScrubPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (durationMs <= 0) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    const ratio = ratioFromClientX(e.clientX);
    setScrubbing(true, ratio * durationMs);
  };

  const handleScrubPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isScrubbing || durationMs <= 0) return;
    const ratio = ratioFromClientX(e.clientX);
    setScrubbing(true, ratio * durationMs);
  };

  const handleScrubPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isScrubbing || durationMs <= 0) return;
    const ratio = ratioFromClientX(e.clientX);
    seek(ratio * durationMs);
  };

  const fadeOnVolume = volumeOpen
    ? 'pointer-events-none opacity-0 transition-opacity'
    : 'opacity-100 transition-opacity';

  return (
    <div
      data-panel-open={sidePanel !== null}
      className="pointer-events-none absolute right-0 bottom-[var(--player-bottom-offset)] left-[var(--web-navigation-width)] z-30 flex justify-center px-5 duration-[var(--duration-panel)] ease-[var(--ease-out-panel)] transition-[padding-inline-end] data-[panel-open=true]:pe-[calc(var(--side-panel-width)+20px)]"
    >
      <div className="relative h-[var(--player-pill-height)] w-fit min-w-[min(520px,100%)] max-w-[min(668px,100%)] rounded-full">
        {playbackNotice && (
          <div
            role="status"
            aria-live="polite"
            onPointerDown={(e) => e.stopPropagation()}
            onClick={(e) => e.stopPropagation()}
            className="liquid-glass pointer-events-auto absolute bottom-[calc(100%+10px)] left-1/2 z-10 flex w-max max-w-[min(640px,calc(100vw-32px))] -translate-x-1/2 items-center gap-2.5 rounded-full border border-white/10 px-3.5 py-2 text-[12px] text-[var(--systemPrimary)] shadow-[0_10px_30px_rgba(0,0,0,0.32)]"
          >
            <AudioWaveform
              className="h-3.5 w-3.5 shrink-0 text-[var(--keyColor)]"
              aria-hidden="true"
            />
            <span className="truncate text-[var(--systemPrimary)]">
              {t('playerAddonFallbackNotice')}
            </span>
            <button
              type="button"
              onClick={() => {
                clearPlaybackNotice();
                setStatsOpen(true);
              }}
              className="shrink-0 rounded-full bg-[var(--keyColor)]/18 px-2.5 py-1 text-[11px] font-semibold text-[var(--keyColor)] ring-1 ring-[var(--keyColor)]/35 transition-colors hover:bg-[var(--keyColor)]/28"
            >
              {t('playerSwitchAudioQuality')}
            </button>
            <button
              type="button"
              onClick={clearPlaybackNotice}
              aria-label={t('commonClose')}
              className="shrink-0 rounded-full p-1 text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
        )}
        <div
          role="region"
          aria-label="Player"
          onPointerDown={(e) => {
            if (!track) return;
            if ((e.target as HTMLElement).closest('button, a, input, [data-scrubber]')) return;
            setPressed(true);
          }}
          onPointerUp={() => setPressed(false)}
          onPointerCancel={() => setPressed(false)}
          onPointerLeave={() => setPressed(false)}
          onClick={(e) => {
            if (!track) return;
            if ((e.target as HTMLElement).closest('button, a, input, [data-scrubber]')) return;
            setPressed(false);
            setNowPlayingOpen(true);
          }}
          style={
            pressed
              ? { transform: 'scale(0.986)', transition: 'transform 0.24s var(--spring-soft)' }
              : undefined
          }
          className={`glass-pill group/pill pointer-events-auto relative size-full rounded-full px-3 min-[840px]:px-4 ${
            track ? 'cursor-pointer' : ''
          }`}
        >
          <div className="grid size-full grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-2">
            {/* Left: Apple Music Transport Controls */}
            <div className="flex h-full shrink-0 -translate-y-px items-center gap-0.5 min-[840px]:gap-3">
              <button
                type="button"
                className={`${controlBtn} pointer-events-auto relative size-7 ${
                  isShuffled
                    ? 'bg-[#fa2d48]/15 text-[#fa2d48] hover:text-[#fa2d48]'
                    : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
                }`}
                aria-label={t('playerShuffle')}
                aria-pressed={isShuffled}
                onPointerDown={(e) => e.stopPropagation()}
                onClick={(e) => {
                  e.stopPropagation();
                  setShufflePulse((n) => n + 1);
                  void toggleShuffle();
                }}
              >
                <ShuffleIcon size={28} pulse={shufflePulse} />
                {isShuffled && (
                  <span
                    className="pointer-events-none absolute bottom-0.5 left-1/2 h-1 w-1 -translate-x-1/2 rounded-full bg-[#fa2d48]"
                    aria-hidden="true"
                  />
                )}
              </button>

              <div className="flex items-center gap-0.5 min-[840px]:gap-1.5">
                <button
                  type="button"
                  className={transportBtn}
                  disabled={!track}
                  aria-label={t('playerPrevious')}
                  onClick={previousTrack}
                >
                  <BackwardIcon size={26} pulse={prevPulse} />
                </button>
                <button
                  type="button"
                  className={transportBtn}
                  disabled={!track}
                  aria-label={isLoading ? t('playerLoading') : isPlaying ? t('playerPause') : t('playerPlay')}
                  onClick={togglePlayPause}
                >
                  {isLoading ? (
                    <Loader2 size={20} strokeWidth={2.4} className="animate-spin" aria-hidden="true" />
                  ) : (
                    <PlayPauseIcon playing={isPlaying} size={28} />
                  )}
                </button>
                <button
                  type="button"
                  className={transportBtn}
                  disabled={!track}
                  aria-label={t('playerNext')}
                  onClick={nextTrack}
                >
                  <ForwardIcon size={26} pulse={nextPulse} />
                </button>
              </div>

              <button
                type="button"
                className={toggleBtn}
                aria-label={
                  queue.repeatMode === 'one'
                    ? t('playerRepeatOne')
                    : queue.repeatMode === 'all'
                      ? t('playerRepeatAll')
                      : t('playerRepeat')
                }
                aria-pressed={queue.repeatMode !== 'off'}
                onClick={() => {
                  setRepeatPulse((n) => n + 1);
                  cycleRepeat();
                }}
              >
                {queue.repeatMode === 'one' ? (
                  <RepeatOneIcon size={28} pulse={repeatPulse} />
                ) : (
                  <RepeatIcon size={28} pulse={repeatPulse} />
                )}
              </button>
            </div>

            {/* Center: Upstream LCD (Artwork + Metadata + Dynamic Audio Quality Pill + Scrubber) */}
            <div className="h-full min-w-0 overflow-hidden px-1 min-[840px]:px-2">
              {!track ? (
                <div className="grid h-full place-items-center text-[var(--systemTertiary)]">
                  <LogoMark size={26} />
                </div>
              ) : (
                <div className="group/lcd relative grid h-full grid-cols-[34px_minmax(0,1fr)] items-center gap-x-2 pb-1">
                  <button
                    type="button"
                    onClick={() => setNowPlayingOpen(true)}
                    aria-label={t('playerOpenFullScreen')}
                    className="group/art relative block size-[34px] overflow-hidden rounded-[6px] bg-[var(--genericJoeColor)]"
                  >
                    {track.thumbnailUrl ? (
                      <img
                        key={track.thumbnailUrl}
                        src={sizedArtwork(track.thumbnailUrl, 48) ?? track.thumbnailUrl}
                        alt={track.title}
                        referrerPolicy="no-referrer"
                        decoding="async"
                        className="size-full object-cover"
                      />
                    ) : (
                      <div className="grid size-full place-items-center text-[var(--systemSecondary)]">
                        <Disc3 size={16} />
                      </div>
                    )}
                    <span
                      className="absolute inset-0 grid place-items-center bg-black/50 text-white opacity-0 transition-opacity duration-200 group-hover/pill:opacity-100"
                      aria-hidden="true"
                    >
                      <Maximize2 size={14} strokeWidth={2.25} />
                    </span>
                  </button>

                  <div
                    className={`flex min-w-0 flex-col transition-[filter,opacity] group-has-[[data-scrubber]:hover]/lcd:opacity-30 group-has-[[data-scrubber]:hover]/lcd:blur-[3px] ${
                      isScrubbing ? 'opacity-30 blur-[3px]' : ''
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => {
                          if (track.albumId) {
                            openAlbum(track.albumId, {
                              title: track.albumName ?? undefined,
                              thumbnailUrl: track.thumbnailUrl,
                            });
                          } else {
                            setNowPlayingOpen(true);
                          }
                        }}
                        className="min-w-0 truncate text-left type-body-emphasized text-[var(--systemPrimary)] hover:underline"
                      >
                        {track.title}
                      </button>
                      {track.isExplicit && <ExplicitBadge size={11} />}
                      {playback.audioFormat && (
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            setStatsOpen(true);
                          }}
                          title="Audio Pipeline • Stats for Nerds"
                          className={`hidden min-[840px]:inline-flex items-center tabular-nums shrink-0 rounded-full px-1.5 py-px text-[9.5px] leading-[13px] font-semibold transition-colors ${
                            isHiRes
                              ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)] ring-1 ring-[var(--keyColor)]/35 hover:bg-[var(--keyColor)]/30'
                              : isLossless
                                ? 'bg-[var(--systemGreen)]/15 text-[var(--systemGreen)] ring-1 ring-[var(--systemGreen)]/30 hover:bg-[var(--systemGreen)]/25'
                                : 'bg-[var(--systemQuinary)] text-[var(--systemSecondary)] ring-1 ring-[var(--labelDivider)] hover:text-[var(--systemPrimary)]'
                          }`}
                        >
                          {qualityBadge}
                        </button>
                      )}
                    </div>

                    <div className="truncate type-callout-medium text-[var(--systemSecondary)]">
                      <ClickableArtists artists={track.artists} fallback={track.artist} />
                    </div>
                  </div>

                  {/* Scrubber along bottom of LCD (DOM-ref driven, zero React setState per frame) */}
                  <div
                    ref={scrubberRef}
                    data-scrubber
                    data-dragging={isScrubbing || undefined}
                    role="slider"
                    aria-label="Playback progress"
                    aria-valuemin={0}
                    aria-valuemax={durationMs}
                    tabIndex={0}
                    onPointerDown={handleScrubPointerDown}
                    onPointerMove={handleScrubPointerMove}
                    onPointerUp={handleScrubPointerUp}
                    onPointerCancel={() => setScrubbing(false)}
                    className="group/scrub absolute inset-x-0 bottom-0 h-3.5 cursor-pointer touch-none"
                  >
                    <span
                      ref={elapsedRef}
                      className={`pointer-events-none absolute bottom-[11px] left-0 text-[11px] leading-[13px] font-semibold tabular-nums text-[var(--systemPrimary)] transition-opacity ${
                        isScrubbing ? 'opacity-100' : 'opacity-0 group-hover/scrub:opacity-100'
                      }`}
                    >
                      0:00
                    </span>
                    <span
                      ref={remainingRef}
                      className={`pointer-events-none absolute right-0 bottom-[11px] text-[11px] leading-[13px] font-semibold tabular-nums text-[var(--systemPrimary)] transition-opacity ${
                        isScrubbing ? 'opacity-100' : 'opacity-0 group-hover/scrub:opacity-100'
                      }`}
                    >
                      -0:00
                    </span>
                    <div
                      className={`absolute inset-x-0 overflow-hidden rounded-[1px] bg-[var(--systemQuaternary)] transition-[height,bottom] duration-100 ease-in ${
                        isScrubbing
                          ? 'bottom-[5px] h-1'
                          : 'bottom-1.5 h-0.5 group-hover/scrub:bottom-[5px] group-hover/scrub:h-1'
                      }`}
                      aria-hidden="true"
                    >
                      <div
                        ref={barRef}
                        className="relative size-full origin-left bg-[var(--systemSecondary)] will-change-transform"
                        style={{ transform: 'scaleX(0)' }}
                      />
                    </div>
                  </div>
                </div>
              )}
            </div>

            {/* Right: Actions Row + Inline Hover Volume Control */}
            <div
              ref={actionsRowRef}
              onPointerEnter={() => {
                if (volumeLeaveTimer.current !== null) {
                  window.clearTimeout(volumeLeaveTimer.current);
                  volumeLeaveTimer.current = null;
                }
              }}
              onPointerLeave={scheduleCloseVolume}
              className="relative flex h-full shrink-0 -translate-y-px items-center justify-end gap-1 min-[840px]:gap-[9px]"
            >
              {/* Inline Volume Slider */}
              <div
                data-volume-trigger
                onPointerEnter={openVolume}
                className={`group/volhit absolute top-1/2 right-7 -mt-4 flex h-8 w-20 items-center transition-[opacity,transform] duration-150 min-[760px]:w-24 min-[840px]:right-[33px] ${
                  volumeOpen
                    ? 'pointer-events-auto translate-x-0 opacity-100'
                    : 'pointer-events-none translate-x-2 opacity-0'
                }`}
              >
                <div
                  className={`relative w-full overflow-hidden rounded-full bg-[var(--systemQuaternary)] transition-[height] duration-120 ease-in ${
                    draggingVolume ? 'h-2' : 'h-1 group-hover/volhit:h-2'
                  }`}
                  aria-hidden="true"
                >
                  <div
                    className={`size-full origin-left transition-[background-color] duration-120 ease-in ${
                      draggingVolume
                        ? 'bg-[var(--systemPrimary)]'
                        : 'bg-[var(--systemSecondary)] group-hover/volhit:bg-[var(--systemPrimary)]'
                    }`}
                    style={{ transform: `scaleX(${volumeLevel})` }}
                  />
                </div>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={volumeLevel}
                  aria-label="Volume"
                  tabIndex={volumeOpen ? 0 : -1}
                  onPointerDown={() => setDraggingVolume(true)}
                  onChange={(e) => changeVolume(Number(e.currentTarget.value))}
                  className="absolute inset-0 size-full cursor-pointer opacity-0"
                />
              </div>

              {track && (
                <>
                  <button
                    type="button"
                    onClick={handleToggleLike}
                    aria-label={isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}
                    title={isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}
                    aria-pressed={isLiked}
                    className={`hidden min-[760px]:inline-flex ${actionBtnBase} ${fadeOnVolume} ${
                      isLiked ? 'text-[var(--keyColor)] hover:text-[var(--keyColor)]' : ''
                    }`}
                  >
                    <Heart
                      size={16}
                      strokeWidth={2}
                      className={isLiked ? 'fill-current' : undefined}
                    />
                  </button>

                  <TrackActionMenu
                    track={track}
                    alwaysShowStats
                    preferredVertical="up"
                    open={menuOpen}
                    onOpenChange={setMenuOpen}
                    iconSize={17}
                    ariaLabel={t('playerMoreActions')}
                    triggerClassName={`${actionBtn} ${fadeOnVolume}`}
                  />
                </>
              )}

              <button
                type="button"
                onClick={() => setListenTogetherModalOpen(true)}
                aria-label={t('ltOpen')}
                title={t('ltOpen')}
                aria-pressed={listenTogetherActive}
                className={`hidden min-[760px]:inline-flex ${actionBtnBase} ${fadeOnVolume} ${
                  listenTogetherActive ? 'text-[var(--keyColor)] hover:text-[var(--keyColor)]' : ''
                }`}
              >
                <Users size={16} strokeWidth={2} />
              </button>

              <button
                type="button"
                onClick={() => toggleSidePanel('lyrics')}
                aria-label={t('playerLyrics')}
                aria-pressed={sidePanel === 'lyrics'}
                className={`${actionBtn} ${fadeOnVolume}`}
              >
                {sidePanel === 'lyrics' ? <LyricsActiveIcon size={18} /> : <LyricsIcon size={18} />}
              </button>

              <button
                type="button"
                onClick={() => toggleSidePanel('queue')}
                aria-label={t('playerUpNext')}
                aria-pressed={sidePanel === 'queue'}
                className={`${actionBtn} ${fadeOnVolume}`}
              >
                <UpNextIcon size={18} />
              </button>

              <button
                type="button"
                data-volume-trigger
                onClick={toggleMute}
                onPointerEnter={openVolume}
                onFocus={openVolume}
                aria-label={muted ? t('playerUnmute') : t('playerMute')}
                aria-pressed={muted}
                className={actionBtn}
              >
                <VolumeIcon level={volumeLevel} size={20} />
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
</file>

<file path="ui/src/stores/usePlayerStore.ts">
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
</file>

<file path="ui/src/components/SettingsView.tsx">
import { useEffect, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  AudioLines,
  Check,
  ChevronDown,
  Database,
  Download,
  Eye,
  Filter,
  FolderOpen,
  FolderPlus,
  Gamepad2,
  Globe,
  HardDrive,
  Languages,
  Loader2,
  LogIn,
  LogOut,
  Mic2,
  Monitor,
  Moon,
  Music,
  Puzzle,
  RefreshCw,
  RotateCcw,
  Server,
  Sliders,
  Sparkles,
  Speaker,
  Sun,
  Users,
  Trash2,
  Upload,
  User,
  UserPlus,
  Volume2,
  ZoomIn,
} from 'lucide-react';
import { SpotifyIcon } from '@/components/icons/NavIcons';
import { ListenTogetherPanel } from '@/components/ListenTogetherModal';
import {
  useAddonResolutionModeQuery,
  useAppInfoQuery,
  useAudioOutputDevicesQuery,
  useDiscordRpcSettingsQuery,
  useDiscordRpcStatusQuery,
  useDspSettingsQuery,
  useExportBackupMutation,
  useImportBackupMutation,
  useLocalFoldersQuery,
  useLocalLibraryMutations,
  useLocalLibrarySettingsQuery,
  useLyricsSourcesConfigQuery,
  useReplayStatsQuery,
  useSetAddonResolutionModeMutation,
  useSetAudioOutputDeviceMutation,
  useSetUiZoomLevelMutation,
  useSpotifyAuthMutations,
  useSpotifyAuthQuery,
  useUiContentPreferencesQuery,
  useUpdateDiscordRpcSettingsMutation,
  useUpdateDspSettingsMutation,
  useUpdateLyricsSourcesConfigMutation,
  useUpdateUiContentPreferencesMutation,
  useYouTubeAccountsQuery,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import { ArrowDownCircle as UpdateArrowIcon, Loader2 as UpdateSpinnerIcon } from 'lucide-react';
import { useUpdaterStore } from '@/stores/useUpdaterStore';
import {
  DEFAULT_DISCORD_CLIENT_ID,
  DEFAULT_DSP_SETTINGS,
  DEFAULT_LYRICS_SOURCES_CONFIG,
  DEFAULT_UI_CONTENT_PREFERENCES,
  EQ_BAND_LABELS,
  EQ_PRESET_GAINS,
  VALID_UI_ZOOM_LEVELS,
  extractErrorMessage,
  pickLocalFolder,
  type AddonResolutionMode,
  type AppLanguage,
  type DiscordRpcSettings,
  type DspSettings,
  type EqPreset,
  type LocalScanSummary,
  type LocalSourceKind,
  type LyricsSourceId,
  type UiContentPreferences,
} from '@/lib/tauri';
import { usePlayerStore, type ThemeMode } from '@/stores/usePlayerStore';

function PrefSwitchRow({
  title,
  description,
  checked,
  disabled,
  onToggle,
  icon: Icon,
}: {
  title: string;
  description: string;
  checked: boolean;
  disabled?: boolean;
  onToggle: () => void;
  icon: typeof Music;
}) {
  return (
    <div className="flex items-center justify-between gap-4 px-5 py-4">
      <div className="flex items-start gap-3">
        <Icon className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
        <div>
          <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">{title}</div>
          <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">{description}</p>
        </div>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={title}
        disabled={disabled}
        onClick={onToggle}
        className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors disabled:opacity-50 ${checked ? 'bg-[var(--keyColor)]' : 'bg-[var(--systemQuaternary)]'}`}
      >
        <span
          className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
            checked ? 'translate-x-5.5' : 'translate-x-0.5'
          }`}
        />
      </button>
    </div>
  );
}

const EQ_PRESET_OPTIONS: Array<{
  id: Exclude<EqPreset, 'custom'>;
  labelKey: 'dspEqFlat' | 'dspEqBassBoost' | 'dspEqVocal' | 'dspEqTreble';
}> = [
  { id: 'flat', labelKey: 'dspEqFlat' },
  { id: 'bassBoost', labelKey: 'dspEqBassBoost' },
  { id: 'vocal', labelKey: 'dspEqVocal' },
  { id: 'treble', labelKey: 'dspEqTreble' },
];

const THEME_OPTIONS: Array<{ id: ThemeMode; labelKey: 'themeDark' | 'themeLight' | 'themeSystem'; icon: typeof Moon }> = [
  { id: 'dark', labelKey: 'themeDark', icon: Moon },
  { id: 'light', labelKey: 'themeLight', icon: Sun },
  { id: 'system', labelKey: 'themeSystem', icon: Monitor },
];

const LYRICS_SOURCE_META: Record<
  LyricsSourceId,
  { name: string; subtitle: string; syncBadge: 'word' | 'line' | 'plain' }
> = {
  LRC_RED: { name: 'LRC.red', subtitle: 'Apple TTML · ISRC direct', syncBadge: 'word' },
  BINI_LYRICS: { name: 'BiniLyrics', subtitle: 'Apple TTML · ISRC pre-race', syncBadge: 'word' },
  BETTER_LYRICS: { name: 'BetterLyrics', subtitle: 'Apple TTML syllable sync', syncBadge: 'word' },
  BETTER_LYRICS_PORTATO: {
    name: 'BetterLyrics (Portato)',
    subtitle: 'QQ Music word-synced',
    syncBadge: 'word',
  },
  LYRICS_PLUS: { name: 'LyricsPlus', subtitle: 'Dual-mirror syllable aggregator', syncBadge: 'word' },
  UNISON: { name: 'Unison', subtitle: 'Community TTML / LRC', syncBadge: 'word' },
  YOUTUBE_TRANSCRIPT: {
    name: 'YouTube Transcript',
    subtitle: 'Official timed captions',
    syncBadge: 'line',
  },
  YOUTUBE_MUSIC: {
    name: 'YouTube Music',
    subtitle: 'InnerTube mobile timed lyrics',
    syncBadge: 'line',
  },
  KUGOU: { name: 'KuGou', subtitle: 'Line-synced LRC catalog', syncBadge: 'line' },
  LRCLIB: { name: 'LRCLIB', subtitle: 'Open synced LRC database', syncBadge: 'line' },
  GENIUS: { name: 'Genius', subtitle: 'Plain-text lazy fallback', syncBadge: 'plain' },
};

function ZoomLayoutPreview({
  variant,
  active,
}: {
  variant: 'dense' | 'default' | 'spacious';
  active: boolean;
}) {
  const cardCount = variant === 'dense' ? 4 : variant === 'default' ? 3 : 2;
  const gridClass =
    variant === 'dense'
      ? 'grid-cols-4 gap-1'
      : variant === 'default'
        ? 'grid-cols-3 gap-1.5'
        : 'grid-cols-2 gap-2';
  const sidebarWidth = variant === 'dense' ? 'w-[22%]' : variant === 'default' ? 'w-[26%]' : 'w-[30%]';
  const pillHeight = variant === 'dense' ? 'h-2' : variant === 'default' ? 'h-2.5' : 'h-3';

  return (
    <div
      className={`relative flex h-[74px] w-full overflow-hidden rounded-[9px] border p-1.5 transition-colors ${
        active
          ? 'border-[var(--keyColor)]/60 bg-[var(--keyColor)]/10'
          : 'border-[var(--labelDivider)] bg-black/25'
      }`}
    >
      {/* Mini frosted sidebar */}
      <div className={`${sidebarWidth} flex shrink-0 flex-col gap-1 border-r border-white/10 pr-1.5`}>
        <div className="h-1.5 w-3/4 rounded-full bg-white/30" />
        <div className="h-1 w-full rounded-full bg-[var(--keyColor)]/70" />
        <div className="h-1 w-4/5 rounded-full bg-white/15" />
        <div className="h-1 w-2/3 rounded-full bg-white/15" />
      </div>
      {/* Mini content area + floating player pill */}
      <div className="flex min-w-0 flex-1 flex-col justify-between pl-1.5">
        <div className={`grid ${gridClass}`}>
          {Array.from({ length: cardCount }).map((_, idx) => (
            <div key={idx} className="space-y-0.5">
              <div
                className={`aspect-square w-full rounded-[3px] ${
                  idx === 0 && active ? 'bg-[var(--keyColor)]/55' : 'bg-white/18'
                }`}
              />
              <div className="h-[2.5px] w-4/5 rounded-full bg-white/20" />
            </div>
          ))}
        </div>
        <div className={`${pillHeight} mx-auto w-3/4 rounded-full bg-white/25`} />
      </div>
    </div>
  );
}

const ADDON_RESOLUTION_OPTIONS: Array<{
  id: AddonResolutionMode;
  labelKey: 'runtimeModeBeforePlay' | 'runtimeModeManual' | 'runtimeModeDisabled';
  descKey: 'runtimeModeBeforePlayDesc' | 'runtimeModeManualDesc' | 'runtimeModeDisabledDesc';
}> = [
  {
    id: 'beforePlay',
    labelKey: 'runtimeModeBeforePlay',
    descKey: 'runtimeModeBeforePlayDesc',
  },
  {
    id: 'manualOnDemand',
    labelKey: 'runtimeModeManual',
    descKey: 'runtimeModeManualDesc',
  },
  {
    id: 'disabled',
    labelKey: 'runtimeModeDisabled',
    descKey: 'runtimeModeDisabledDesc',
  },
];

export function SettingsView() {
  const { t } = useI18n();
  const crossfadeSeconds = usePlayerStore((s) => s.playback.crossfadeSeconds);
  const changeCrossfade = usePlayerStore((s) => s.changeCrossfade);
  const theme = usePlayerStore((s) => s.theme);
  const setTheme = usePlayerStore((s) => s.setTheme);
  const setAddonModalOpen = usePlayerStore((s) => s.setAddonModalOpen);
  const setReplayModalOpen = usePlayerStore((s) => s.setReplayModalOpen);
  const { data: appInfo } = useAppInfoQuery();
  const updStatus = useUpdaterStore((s) => s.status);
  const updInfo = useUpdaterStore((s) => s.updateInfo);
  const updProgress = useUpdaterStore((s) => s.progress);
  const updError = useUpdaterStore((s) => s.error);
  const checkUpdate = useUpdaterStore((s) => s.check);
  const installUpdate = useUpdaterStore((s) => s.installUpdate);
  const updBusy =
    updStatus === 'downloading' || updStatus === 'verifying' || updStatus === 'installing';
  const { data: uiPrefsData } = useUiContentPreferencesQuery();
  const updateUiPrefsMutation = useUpdateUiContentPreferencesMutation();
  const setUiZoomMutation = useSetUiZoomLevelMutation();
  const { data: lyricsSourcesData } = useLyricsSourcesConfigQuery();
  const updateLyricsSourcesMutation = useUpdateLyricsSourcesConfigMutation();
  const { data: authStatus } = useYouTubeAuthQuery();
  const { data: accounts = [] } = useYouTubeAccountsQuery();
  const { signIn, switchAccount, removeAccount, signOut } = useYouTubeAuthMutations();
  const { data: spotifyAuth } = useSpotifyAuthQuery();
  const { signIn: spotifySignIn, signOut: spotifySignOut } = useSpotifyAuthMutations();
  const { data: resolutionMode = 'beforePlay' } = useAddonResolutionModeQuery();
  const setResolutionModeMutation = useSetAddonResolutionModeMutation();
  const { data: discordSettings } = useDiscordRpcSettingsQuery();
  const { data: discordStatus = 'disconnected' } = useDiscordRpcStatusQuery();
  const updateDiscordMutation = useUpdateDiscordRpcSettingsMutation();
  const {
    data: outputDevices = [],
    isFetching: isRefreshingDevices,
    refetch: refetchOutputDevices,
  } = useAudioOutputDevicesQuery();
  const setOutputDeviceMutation = useSetAudioOutputDeviceMutation();
  const { data: dspSettings } = useDspSettingsQuery();
  const updateDspMutation = useUpdateDspSettingsMutation();
  const currentYear = new Date().getFullYear();
  const { data: replayStats } = useReplayStatsQuery(currentYear, true);
  const { data: localFolders = [] } = useLocalFoldersQuery();
  const { data: localLibSettings } = useLocalLibrarySettingsQuery();
  const localLibMutations = useLocalLibraryMutations();
  const exportBackupMutation = useExportBackupMutation();
  const importBackupMutation = useImportBackupMutation();
  const importFileInputRef = useRef<HTMLInputElement>(null);
  const [includeAddonsInBackup, setIncludeAddonsInBackup] = useState(false);
  const [backupNotice, setBackupNotice] = useState<{ kind: 'success' | 'error'; text: string } | null>(
    null,
  );
  const [localFolderPathDraft, setLocalFolderPathDraft] = useState('');
  const [isPickingFolder, setIsPickingFolder] = useState(false);
  const [networkKind, setNetworkKind] = useState<Exclude<LocalSourceKind, 'local'>>('smb');
  const [networkPathDraft, setNetworkPathDraft] = useState('');
  const [networkNameDraft, setNetworkNameDraft] = useState('');
  const [networkUserDraft, setNetworkUserDraft] = useState('');
  const [networkPassDraft, setNetworkPassDraft] = useState('');
  const [localNotice, setLocalNotice] = useState<{ kind: 'success' | 'error'; text: string } | null>(
    null,
  );
  const [lastScanSummary, setLastScanSummary] = useState<LocalScanSummary | null>(null);
  const [switcherOpen, setSwitcherOpen] = useState(false);
  const [clientIdDraft, setClientIdDraft] = useState('');
  const signedIn = Boolean(authStatus?.signedIn);
  const spotifySignedIn = Boolean(spotifyAuth?.signedIn);

  const effectiveUiPrefs: UiContentPreferences = uiPrefsData ?? DEFAULT_UI_CONTENT_PREFERENCES;
  const effectiveLyricsSources = lyricsSourcesData ?? DEFAULT_LYRICS_SOURCES_CONFIG;

  const patchUiPrefs = (patch: Partial<UiContentPreferences>) => {
    updateUiPrefsMutation.mutate({
      ...effectiveUiPrefs,
      ...patch,
    });
  };

  const handleSetZoom = (zoomPercent: number) => {
    setUiZoomMutation.mutate(zoomPercent);
  };

  const handleMoveLyricsSource = (index: number, delta: -1 | 1) => {
    const nextIdx = index + delta;
    if (nextIdx < 0 || nextIdx >= effectiveLyricsSources.sources.length) return;
    const nextList = [...effectiveLyricsSources.sources];
    const [moved] = nextList.splice(index, 1);
    nextList.splice(nextIdx, 0, moved);
    updateLyricsSourcesMutation.mutate({ sources: nextList });
  };

  const handleToggleLyricsSource = (id: LyricsSourceId) => {
    const nextList = effectiveLyricsSources.sources.map((src) =>
      src.id === id ? { ...src, enabled: !src.enabled } : src,
    );
    updateLyricsSourcesMutation.mutate({ sources: nextList });
  };

  const handleResetLyricsSources = () => {
    updateLyricsSourcesMutation.mutate({
      sources: DEFAULT_LYRICS_SOURCES_CONFIG.sources.map((s) => ({ ...s })),
    });
  };

  const currentZoomIndex = Math.max(
    0,
    VALID_UI_ZOOM_LEVELS.findIndex((lvl) => lvl === effectiveUiPrefs.uiZoomPercent),
  );
  const enabledLyricsCount = effectiveLyricsSources.sources.filter((s) => s.enabled).length;

  const effectiveDiscordSettings: DiscordRpcSettings = discordSettings ?? {
    enabled: true,
    showLosslessBadge: true,
    clearOnPause: true,
    clientId: null,
  };

  const effectiveDspSettings: DspSettings = dspSettings ?? {
    ...DEFAULT_DSP_SETTINGS,
    crossfadeSeconds,
  };

  const [dspDraft, setDspDraft] = useState<DspSettings>(effectiveDspSettings);

  useEffect(() => {
    if (dspSettings) {
      setDspDraft(dspSettings);
    }
  }, [dspSettings]);

  const commitDspSettings = (next: DspSettings) => {
    setDspDraft(next);
    updateDspMutation.mutate(next);
  };

  const patchDspSettings = (patch: Partial<DspSettings>) => {
    commitDspSettings({
      ...dspDraft,
      ...patch,
    });
  };

  const handleSelectEqPreset = (preset: Exclude<EqPreset, 'custom'>) => {
    const gains = [...EQ_PRESET_GAINS[preset]];
    commitDspSettings({
      ...dspDraft,
      eqEnabled: preset === 'flat' ? dspDraft.eqEnabled : true,
      eqPreset: preset,
      eqBandsDb: gains,
    });
  };

  const handleBandChange = (index: number, gainDb: number) => {
    const nextBands = [...(dspDraft.eqBandsDb.length === 7 ? dspDraft.eqBandsDb : DEFAULT_DSP_SETTINGS.eqBandsDb)];
    nextBands[index] = gainDb;
    const isAllFlat = nextBands.every((g) => Math.abs(g) < 0.01);
    commitDspSettings({
      ...dspDraft,
      eqEnabled: true,
      eqPreset: isAllFlat ? 'flat' : 'custom',
      eqBandsDb: nextBands,
    });
  };

  const activeCrossfade = dspSettings ? dspDraft.crossfadeSeconds : crossfadeSeconds;
  const hasActiveEq = dspDraft.eqEnabled && dspDraft.eqBandsDb.some((g) => Math.abs(g) > 0.01);
  const isZeroTouchBypass =
    activeCrossfade === 0 &&
    !dspDraft.loudnessNormalizationEnabled &&
    !dspDraft.skipSilenceEnabled &&
    Math.abs(dspDraft.balance) < 0.005 &&
    !hasActiveEq;

  const formatBalanceLabel = (bal: number) => {
    if (Math.abs(bal) < 0.01) return t('commonCenter');
    const pct = Math.round(Math.abs(bal) * 100);
    return bal < 0 ? `${pct}% L` : `${pct}% R`;
  };

  useEffect(() => {
    setClientIdDraft(discordSettings?.clientId ?? '');
  }, [discordSettings?.clientId]);

  const saveDiscordSettings = (patch: Partial<DiscordRpcSettings>) => {
    updateDiscordMutation.mutate({
      ...effectiveDiscordSettings,
      ...patch,
    });
  };

  const handleExportBackup = async () => {
    setBackupNotice(null);
    try {
      const jsonStr = await exportBackupMutation.mutateAsync(includeAddonsInBackup);
      const blob = new Blob([jsonStr], { type: 'application/json;charset=utf-8' });
      const url = URL.createObjectURL(blob);
      const dateStamp = new Date().toISOString().slice(0, 10);
      const link = document.createElement('a');
      link.href = url;
      link.download = `bitchord-backup-${dateStamp}.json`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      setBackupNotice({
        kind: 'success',
        text: t('backupExportedNotice', { file: `bitchord-backup-${dateStamp}.json` }),
      });
    } catch (err) {
      setBackupNotice({
        kind: 'error',
        text: extractErrorMessage(err),
      });
    }
  };

  const handleImportFileSelected = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;

    setBackupNotice(null);
    try {
      const text = await file.text();
      const summary = await importBackupMutation.mutateAsync(text);
      setBackupNotice({
        kind: 'success',
        text: t('backupImportedNotice', {
          history: summary.playbackHistoryCount,
          playlists: summary.playlistsCount,
          addons: summary.addonsCount,
          settings: summary.appSettingsCount,
        }),
      });
    } catch (err) {
      setBackupNotice({
        kind: 'error',
        text: extractErrorMessage(err),
      });
    }
  };

  const filterNonMusicEnabled = localLibSettings?.filterNonMusicAudio ?? true;

  const handleBrowseLocalFolder = async () => {
    setLocalNotice(null);
    setIsPickingFolder(true);
    try {
      const picked = await pickLocalFolder();
      if (picked) {
        setLocalFolderPathDraft(picked);
      }
    } catch (err) {
      setLocalNotice({ kind: 'error', text: extractErrorMessage(err) });
    } finally {
      setIsPickingFolder(false);
    }
  };

  const handleAddLocalFolder = async () => {
    setLocalNotice(null);
    let targetPath = localFolderPathDraft.trim();

    if (!targetPath) {
      setIsPickingFolder(true);
      try {
        const picked = await pickLocalFolder();
        if (!picked) return;
        targetPath = picked;
      } catch (err) {
        setLocalNotice({ kind: 'error', text: extractErrorMessage(err) });
        return;
      } finally {
        setIsPickingFolder(false);
      }
    }

    try {
      const added = await localLibMutations.addFolder.mutateAsync({
        path: targetPath,
        name: null,
      });
      setLocalFolderPathDraft('');
      const summary = await localLibMutations.scan.mutateAsync(added.id);
      setLastScanSummary(summary);
      setLocalNotice({
        kind: summary.errors.length > 0 && summary.tracksIndexed === 0 ? 'error' : 'success',
        text: t('localNoticeAdded', {
          name: added.name,
          count: summary.tracksIndexed,
          filtered:
            summary.tracksFilteredOut > 0
              ? t('localNoticeFilteredSuffix', { count: summary.tracksFilteredOut })
              : '',
        }),
      });
    } catch (err) {
      setLocalNotice({ kind: 'error', text: extractErrorMessage(err) });
    }
  };

  const handleConfigureNetworkShare = async () => {
    const trimmed = networkPathDraft.trim();
    if (!trimmed) return;
    setLocalNotice(null);
    try {
      const saved = await localLibMutations.configureShare.mutateAsync({
        kind: networkKind,
        name: networkNameDraft.trim() || null,
        path: trimmed,
        username: networkUserDraft.trim() || null,
        password: networkPassDraft || null,
      });
      setNetworkPathDraft('');
      setNetworkNameDraft('');
      setNetworkUserDraft('');
      setNetworkPassDraft('');
      setLocalNotice({
        kind: 'success',
        text: t('localNoticeConfigured', {
          kind: networkKind === 'webDav' ? 'WebDAV' : 'SMB',
          name: saved.name,
        }),
      });
    } catch (err) {
      setLocalNotice({ kind: 'error', text: extractErrorMessage(err) });
    }
  };

  const handleScanLocalLibrary = async () => {
    setLocalNotice(null);
    try {
      const summary = await localLibMutations.scan.mutateAsync(null);
      setLastScanSummary(summary);
      setLocalNotice({
        kind: summary.errors.length > 0 && summary.tracksIndexed === 0 ? 'error' : 'success',
        text: t('localNoticeScanned', {
          folders: summary.foldersScanned,
          count: summary.tracksIndexed,
          filtered:
            summary.tracksFilteredOut > 0
              ? t('localNoticeFilteredSuffix', { count: summary.tracksFilteredOut })
              : '',
        }),
      });
    } catch (err) {
      setLocalNotice({ kind: 'error', text: extractErrorMessage(err) });
    }
  };

  const trimmedDraft = clientIdDraft.trim();
  const currentSavedClientId = effectiveDiscordSettings.clientId ?? '';
  const clientIdDirty = trimmedDraft !== currentSavedClientId;

  const effectiveStatus = effectiveDiscordSettings.enabled ? discordStatus : 'disabled';
  const discordStatusMeta =
    effectiveStatus === 'connected'
      ? {
          label: t('discordConnected'),
          dotClass: 'bg-[#30d158]',
          badgeClass: 'bg-[#30d158]/15 text-[#30d158]',
        }
      : effectiveStatus === 'disabled'
        ? {
            label: t('discordDisabled'),
            dotClass: 'bg-[var(--systemTertiary)]',
            badgeClass: 'bg-[var(--systemQuaternary)] text-[var(--systemSecondary)]',
          }
        : {
            label: t('discordNotDetected'),
            dotClass: 'bg-[#ff9f0a]',
            badgeClass: 'bg-[#ff9f0a]/15 text-[#ff9f0a]',
          };

  return (
    <div className="mx-[var(--body-gutter)] max-w-2xl space-y-8 pt-4">
      <div className="border-b border-[var(--labelDivider)] pb-4">
        <h1 className="text-[34px] leading-[40px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
          {t('settingsTitle')}
        </h1>
        <p className="mt-1 text-[13px] text-[var(--systemSecondary)]">{t('settingsSubtitle')}</p>
      </div>

      {/* YouTube Music Account */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionAccount')}
        </div>
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          {signedIn ? (
            <div className="space-y-4">
              <div className="flex items-center justify-between gap-4">
                <button
                  type="button"
                  onClick={() => setSwitcherOpen((v) => !v)}
                  aria-expanded={switcherOpen}
                  className="flex min-w-0 flex-1 items-center gap-3.5 rounded-[10px] p-1 -m-1 text-left transition-colors hover:bg-[var(--systemQuaternary)]/50"
                >
                  {authStatus?.avatarUrl ? (
                    <img
                      src={authStatus.avatarUrl}
                      alt={authStatus.displayName ?? 'YouTube Music'}
                      referrerPolicy="no-referrer"
                      className="size-11 shrink-0 rounded-full object-cover"
                    />
                  ) : (
                    <div className="grid size-11 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/20 text-[var(--keyColor)]">
                      <User className="h-5 w-5" />
                    </div>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-[15px] font-semibold text-[var(--systemPrimary)]">
                        {authStatus?.displayName || t('accountYtmTitle')}
                      </span>
                      <ChevronDown
                        className={`h-4 w-4 shrink-0 text-[var(--systemSecondary)] transition-transform ${
                          switcherOpen ? 'rotate-180' : ''
                        }`}
                      />
                    </div>
                    <div className="truncate text-[12px] text-[var(--systemSecondary)]">
                      {authStatus?.email
                        ? `${authStatus.email} · ${t('accountSavedCount', { count: accounts.length })}`
                        : t('accountSignedInSummary', { count: accounts.length })}
                    </div>
                  </div>
                </button>

                <button
                  type="button"
                  onClick={() => signIn.mutate(true)}
                  disabled={signIn.isPending}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-3.5 py-1.5 text-[12px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25 disabled:opacity-50"
                >
                  <UserPlus className="h-3.5 w-3.5" />
                  <span>{t('accountAddBtn')}</span>
                </button>
              </div>

              {switcherOpen && (
                <div className="space-y-1.5 border-t border-[var(--labelDivider)] pt-3.5">
                  <div className="text-[11px] font-semibold tracking-[0.08em] text-[var(--systemTertiary)] uppercase">
                    {t('accountSwitchTitle')}
                  </div>
                  <div className="space-y-1">
                    {accounts.map((acc) => {
                      const isSwitchingThis =
                        switchAccount.isPending && switchAccount.variables === acc.accountId;
                      const isRemovingThis =
                        removeAccount.isPending && removeAccount.variables === acc.accountId;
                      return (
                        <div
                          key={acc.accountId}
                          className={`flex items-center gap-2 rounded-[10px] border px-3 py-2 transition-colors ${
                            acc.isActive
                              ? 'border-[var(--keyColor)]/40 bg-[var(--keyColor)]/10'
                              : 'border-[var(--labelDivider)] bg-transparent hover:bg-[var(--systemQuaternary)]/40'
                          }`}
                        >
                          <button
                            type="button"
                            disabled={switchAccount.isPending || removeAccount.isPending}
                            onClick={() => {
                              if (!acc.isActive) {
                                switchAccount.mutate(acc.accountId);
                              }
                            }}
                            className="flex min-w-0 flex-1 items-center gap-3 text-left disabled:opacity-60"
                          >
                            {acc.avatarUrl ? (
                              <img
                                src={acc.avatarUrl}
                                alt={acc.displayName ?? 'YouTube Music'}
                                referrerPolicy="no-referrer"
                                className="size-8 shrink-0 rounded-full object-cover"
                              />
                            ) : (
                              <div className="grid size-8 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/20 text-[var(--keyColor)]">
                                <User className="h-4 w-4" />
                              </div>
                            )}
                            <div className="min-w-0 flex-1">
                              <div className="truncate text-[13px] font-semibold text-[var(--systemPrimary)]">
                                {acc.displayName || 'YouTube Music'}
                              </div>
                              <div className="truncate text-[11px] text-[var(--systemSecondary)]">
                                {acc.email || `AuthUser ${acc.authUser}`}
                              </div>
                            </div>
                            {isSwitchingThis ? (
                              <Loader2 className="h-4 w-4 shrink-0 animate-spin text-[var(--keyColor)]" />
                            ) : acc.isActive ? (
                              <Check className="h-4 w-4 shrink-0 text-[var(--keyColor)]" />
                            ) : null}
                          </button>

                          <button
                            type="button"
                            disabled={removeAccount.isPending || switchAccount.isPending}
                            onClick={() => removeAccount.mutate(acc.accountId)}
                            title={`Sign out ${acc.displayName || 'account'}`}
                            aria-label={`Remove ${acc.displayName || 'account'}`}
                            className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--labelDivider)] px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:border-[#ff6961]/50 hover:text-[#ff6961] disabled:opacity-50"
                          >
                            {isRemovingThis ? (
                              <Loader2 className="h-3 w-3 animate-spin" />
                            ) : (
                              <LogOut className="h-3 w-3" />
                            )}
                            <span>{t('commonRemove')}</span>
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          ) : (
            <div className="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  {t('accountYtmTitle')}
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {t('accountSignInDesc')}
                </p>
              </div>
              <button
                type="button"
                onClick={() => signIn.mutate(false)}
                disabled={signIn.isPending}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-50"
              >
                <LogIn className="h-3.5 w-3.5" />
                <span>{t('navSignInYtm')}</span>
              </button>
            </div>
          )}
          {(signIn.isError || switchAccount.isError || removeAccount.isError || signOut.isError) && (
            <p className="mt-3 text-[11px] text-[#ff6961]">
              {extractErrorMessage(
                signIn.error ?? switchAccount.error ?? removeAccount.error ?? signOut.error,
              )}
            </p>
          )}
        </div>

        {/* Spotify Account Card */}
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          {spotifySignedIn ? (
            <div className="flex items-center justify-between gap-4">
              <div className="flex min-w-0 flex-1 items-center gap-3.5">
                {spotifyAuth?.avatarUrl ? (
                  <img
                    src={spotifyAuth.avatarUrl}
                    alt={spotifyAuth.displayName ?? 'Spotify'}
                    referrerPolicy="no-referrer"
                    className="size-11 shrink-0 rounded-full object-cover"
                  />
                ) : (
                  <div className="grid size-11 shrink-0 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
                    <SpotifyIcon size={22} />
                  </div>
                )}
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[15px] font-semibold text-[var(--systemPrimary)]">
                      {spotifyAuth?.displayName || t('accountSpotifyTitle')}
                    </span>
                    <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-[#1db954]/15 px-2 py-0.5 text-[10.5px] font-semibold text-[#1db954]">
                      <SpotifyIcon size={11} />
                      <span>Spotify</span>
                    </span>
                  </div>
                  <div className="truncate text-[12px] text-[var(--systemSecondary)]">
                    {spotifyAuth?.email || t('accountSpotifyConnected')}
                  </div>
                </div>
              </div>

              <button
                type="button"
                onClick={() => spotifySignOut.mutate()}
                disabled={spotifySignOut.isPending}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--labelDivider)] px-3.5 py-1.5 text-[12px] font-semibold text-[var(--systemSecondary)] transition-colors hover:border-[#ff6961]/50 hover:text-[#ff6961] disabled:opacity-50"
              >
                {spotifySignOut.isPending ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <LogOut className="h-3.5 w-3.5" />
                )}
                <span>{t('accountSpotifySignOut')}</span>
              </button>
            </div>
          ) : (
            <div className="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
              <div className="flex items-start gap-3">
                <div className="mt-0.5 grid size-9 shrink-0 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
                  <SpotifyIcon size={19} />
                </div>
                <div>
                  <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                    {t('accountSpotifyTitle')}
                  </div>
                  <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                    {t('accountSpotifyDesc')}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => spotifySignIn.mutate()}
                disabled={spotifySignIn.isPending}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[#1db954] px-4 py-2 text-[12px] font-semibold text-black transition-opacity hover:opacity-90 active:scale-95 disabled:opacity-50"
              >
                {spotifySignIn.isPending ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <LogIn className="h-3.5 w-3.5" />
                )}
                <span>{t('accountSpotifySignIn')}</span>
              </button>
            </div>
          )}
          {(spotifySignIn.isError || spotifySignOut.isError) && (
            <p className="mt-3 text-[11px] text-[#ff6961]">
              {extractErrorMessage(spotifySignIn.error ?? spotifySignOut.error)}
            </p>
          )}
        </div>
      </section>

      {/* Audio Pipeline */}
      <section className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
            {t('sectionAudioDsp')}
          </div>
          <span
            className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
              isZeroTouchBypass
                ? 'bg-[#30d158]/15 text-[#30d158]'
                : 'bg-[var(--keyColor)]/15 text-[var(--keyColor)]'
            }`}
          >
            <span
              className={`size-1.5 rounded-full ${
                isZeroTouchBypass ? 'bg-[#30d158]' : 'bg-[var(--keyColor)]'
              }`}
            />
            <span>{isZeroTouchBypass ? t('dspZeroTouchBadge') : t('dspActiveBadge')}</span>
          </span>
        </div>

        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          {/* Output Device (WASAPI) */}
          <div className="space-y-3 p-5">
            <div className="flex items-start justify-between gap-4">
              <div className="flex items-start gap-3">
                <Speaker className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
                <div>
                  <label
                    htmlFor="audio-output-device-select"
                    className="text-[14px] font-semibold text-[var(--systemPrimary)]"
                  >
                    {t('dspOutputDeviceTitle')}
                  </label>
                  <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                    {t('dspOutputDeviceDesc')}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => refetchOutputDevices()}
                disabled={isRefreshingDevices}
                title={t('commonRefresh')}
                aria-label={t('commonRefresh')}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--labelDivider)] px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3 w-3 ${isRefreshingDevices ? 'animate-spin' : ''}`}
                />
                <span>{t('commonRefresh')}</span>
              </button>
            </div>

            <div className="relative">
              <select
                id="audio-output-device-select"
                value={dspDraft.outputDeviceName ?? ''}
                disabled={setOutputDeviceMutation.isPending}
                onChange={(e) => {
                  const nextName = e.target.value === '' ? null : e.target.value;
                  setDspDraft((prev) => ({ ...prev, outputDeviceName: nextName }));
                  setOutputDeviceMutation.mutate(nextName);
                }}
                className="w-full appearance-none rounded-[10px] border border-[var(--labelDivider)] bg-black/20 px-3.5 py-2.5 pr-9 text-[13px] font-medium text-[var(--systemPrimary)] focus:border-[var(--keyColor)] focus:outline-none disabled:opacity-50"
              >
                <option value="" className="bg-[#1c1c1e] text-white">
                  {t('dspSystemDefault')}
                </option>
                {outputDevices.map((dev) => {
                  const rateLabel = dev.sampleRateHz
                    ? `${(dev.sampleRateHz / 1000).toFixed(dev.sampleRateHz % 1000 === 0 ? 0 : 1)}kHz`
                    : null;
                  const chLabel = dev.channels ? `${dev.channels}ch` : null;
                  const meta = [dev.isDefault ? t('commonDefault') : null, rateLabel, chLabel]
                    .filter(Boolean)
                    .join(' · ');
                  return (
                    <option key={dev.name} value={dev.name} className="bg-[#1c1c1e] text-white">
                      {meta ? `${dev.name} (${meta})` : dev.name}
                    </option>
                  );
                })}
                {dspDraft.outputDeviceName &&
                  !outputDevices.some((d) => d.name === dspDraft.outputDeviceName) && (
                    <option
                      value={dspDraft.outputDeviceName}
                      className="bg-[#1c1c1e] text-white"
                    >
                      {dspDraft.outputDeviceName} ({t('dspDisconnected')})
                    </option>
                  )}
              </select>
              <ChevronDown className="pointer-events-none absolute top-1/2 right-3 h-4 w-4 -translate-y-1/2 text-[var(--systemSecondary)]" />
            </div>

            {setOutputDeviceMutation.isError && (
              <p className="text-[11px] text-[#ff6961]">
                {extractErrorMessage(setOutputDeviceMutation.error)}
              </p>
            )}
          </div>

          {/* Equal-Power Crossfade */}
          <div className="space-y-3 p-5">
            <div className="flex items-center justify-between gap-4">
              <div className="flex items-start gap-3">
                <Sliders className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
                <div>
                  <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                    {t('dspCrossfadeTitle')}
                  </div>
                  <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                    {t('dspCrossfadeDesc')}
                  </p>
                </div>
              </div>
              <span className="tabular-nums shrink-0 rounded-full bg-[var(--systemQuaternary)] px-2.5 py-1 text-[12px] font-semibold text-[var(--systemPrimary)]">
                {activeCrossfade === 0 ? t('commonOff') : `${activeCrossfade.toFixed(1)}s`}
              </span>
            </div>

            <div className="flex items-center gap-3 pt-1">
              <span className="tabular-nums text-[11px] text-[var(--systemTertiary)]">0s</span>
              <input
                type="range"
                min={0}
                max={12}
                step={0.5}
                value={activeCrossfade}
                onChange={(e) => {
                  const secs = parseFloat(e.target.value);
                  changeCrossfade(secs);
                  setDspDraft((prev) => ({ ...prev, crossfadeSeconds: secs }));
                }}
                aria-label="Equal-Power Crossfade duration in seconds"
                className="h-1.5 flex-1 cursor-pointer accent-[var(--keyColor)]"
              />
              <span className="tabular-nums text-[11px] text-[var(--systemTertiary)]">12s</span>
            </div>
          </div>

          {/* Loudness Normalization */}
          <div className="flex items-center justify-between gap-4 px-5 py-4">
            <div className="flex items-start gap-3">
              <Volume2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                  {t('dspLoudnessTitle')}
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  {t('dspLoudnessDesc')}
                </p>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={dspDraft.loudnessNormalizationEnabled}
              aria-label={t('dspLoudnessTitle')}
              onClick={() =>
                patchDspSettings({
                  loudnessNormalizationEnabled: !dspDraft.loudnessNormalizationEnabled,
                })
              }
              className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
                dspDraft.loudnessNormalizationEnabled
                  ? 'bg-[var(--keyColor)]'
                  : 'bg-[var(--systemQuaternary)]'
              }`}
            >
              <span
                className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                  dspDraft.loudnessNormalizationEnabled ? 'translate-x-5.5' : 'translate-x-0.5'
                }`}
              />
            </button>
          </div>

          {/* Skip Silence */}
          <div className="flex items-center justify-between gap-4 px-5 py-4">
            <div className="flex items-start gap-3">
              <AudioLines className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                  {t('dspSkipSilenceTitle')}
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  {t('dspSkipSilenceDesc')}
                </p>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={dspDraft.skipSilenceEnabled}
              aria-label={t('dspSkipSilenceTitle')}
              onClick={() =>
                patchDspSettings({ skipSilenceEnabled: !dspDraft.skipSilenceEnabled })
              }
              className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
                dspDraft.skipSilenceEnabled
                  ? 'bg-[var(--keyColor)]'
                  : 'bg-[var(--systemQuaternary)]'
              }`}
            >
              <span
                className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                  dspDraft.skipSilenceEnabled ? 'translate-x-5.5' : 'translate-x-0.5'
                }`}
              />
            </button>
          </div>

          {/* Stereo Balance */}
          <div className="space-y-3 p-5">
            <div className="flex items-center justify-between gap-4">
              <div>
                <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                  {t('dspBalanceTitle')}
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  {t('dspBalanceDesc')}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-2">
                <span className="tabular-nums rounded-full bg-[var(--systemQuaternary)] px-2.5 py-1 text-[12px] font-semibold text-[var(--systemPrimary)]">
                  {formatBalanceLabel(dspDraft.balance)}
                </span>
                {Math.abs(dspDraft.balance) >= 0.01 && (
                  <button
                    type="button"
                    onClick={() => patchDspSettings({ balance: 0 })}
                    title={t('dspBalanceResetTitle')}
                    aria-label={t('dspBalanceResetTitle')}
                    className="inline-flex items-center gap-1 rounded-full border border-[var(--labelDivider)] px-2 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)]"
                  >
                    <RotateCcw className="h-3 w-3" />
                    <span>{t('commonCenter')}</span>
                  </button>
                )}
              </div>
            </div>

            <div className="flex items-center gap-3 pt-0.5">
              <span className="text-[11px] font-semibold text-[var(--systemTertiary)]">L</span>
              <input
                type="range"
                min={-1}
                max={1}
                step={0.05}
                value={dspDraft.balance}
                onChange={(e) => patchDspSettings({ balance: parseFloat(e.target.value) })}
                aria-label="Stereo left right balance"
                className="h-1.5 flex-1 cursor-pointer accent-[var(--keyColor)]"
              />
              <span className="text-[11px] font-semibold text-[var(--systemTertiary)]">R</span>
            </div>
          </div>

          {/* 7-Band Equalizer */}
          <div className="space-y-4 p-5">
            <div className="flex items-center justify-between gap-4">
              <div>
                <div className="flex items-center gap-2">
                  <span className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                    {t('dspEqTitle')}
                  </span>
                  {dspDraft.eqEnabled && dspDraft.eqPreset === 'custom' && (
                    <span className="rounded-full bg-[var(--keyColor)]/15 px-2 py-0.5 text-[10.5px] font-semibold text-[var(--keyColor)]">
                      {t('commonCustom')}
                    </span>
                  )}
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {t('dspEqDesc')}
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={dspDraft.eqEnabled}
                aria-label={t('dspEqTitle')}
                onClick={() => patchDspSettings({ eqEnabled: !dspDraft.eqEnabled })}
                className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
                  dspDraft.eqEnabled ? 'bg-[var(--keyColor)]' : 'bg-[var(--systemQuaternary)]'
                }`}
              >
                <span
                  className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                    dspDraft.eqEnabled ? 'translate-x-5.5' : 'translate-x-0.5'
                  }`}
                />
              </button>
            </div>

            {/* Preset Selector */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                {EQ_PRESET_OPTIONS.map((preset) => {
                  const active = dspDraft.eqPreset === preset.id;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() => handleSelectEqPreset(preset.id)}
                      className={`rounded-full border px-3 py-1 text-[12px] font-semibold transition-colors ${
                        active
                          ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/15 text-[var(--systemPrimary)]'
                          : 'border-[var(--labelDivider)] bg-transparent text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)]/50 hover:text-[var(--systemPrimary)]'
                      }`}
                    >
                      {t(preset.labelKey)}
                    </button>
                  );
                })}
              </div>

              <button
                type="button"
                onClick={() => handleSelectEqPreset('flat')}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--labelDivider)] px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)]"
              >
                <RotateCcw className="h-3 w-3" />
                <span>{t('commonReset')}</span>
              </button>
            </div>

            {/* 7-Band Sliders */}
            <div
              className={`grid grid-cols-7 gap-2 rounded-[12px] border border-[var(--labelDivider)] bg-black/15 px-3 py-4 transition-opacity ${
                dspDraft.eqEnabled ? 'opacity-100' : 'opacity-55'
              }`}
            >
              {EQ_BAND_LABELS.map((label, idx) => {
                const gain = dspDraft.eqBandsDb[idx] ?? 0;
                const formatted =
                  Math.abs(gain) < 0.05
                    ? '0dB'
                    : `${gain > 0 ? '+' : ''}${gain.toFixed(gain % 1 === 0 ? 0 : 1)}`;
                return (
                  <div key={label} className="flex flex-col items-center gap-2.5">
                    <span className="tabular-nums text-[10.5px] font-semibold text-[var(--systemPrimary)]">
                      {formatted}
                    </span>
                    <div className="flex h-32 items-center justify-center">
                      <input
                        type="range"
                        min={-12}
                        max={12}
                        step={0.5}
                        value={gain}
                        onChange={(e) => handleBandChange(idx, parseFloat(e.target.value))}
                        aria-label={`${label} equalizer band gain in dB`}
                        style={{
                          writingMode: 'vertical-lr',
                          direction: 'rtl',
                        }}
                        className="h-28 w-1.5 cursor-pointer accent-[var(--keyColor)]"
                      />
                    </div>
                    <span className="tabular-nums text-[10.5px] font-medium text-[var(--systemSecondary)]">
                      {label}
                    </span>
                  </div>
                );
              })}
            </div>

            {updateDspMutation.isError && (
              <p className="text-[11px] text-[#ff6961]">
                {extractErrorMessage(updateDspMutation.error)}
              </p>
            )}
          </div>
        </div>
      </section>

      {/* Integrations */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionIntegrations')}
        </div>
        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          {/* Header + Main Toggle + Live Status */}
          <div className="flex items-start justify-between gap-4 p-5">
            <div className="flex items-start gap-3">
              <Gamepad2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                    {t('discordTitle')}
                  </span>
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${discordStatusMeta.badgeClass}`}
                  >
                    <span className={`size-1.5 rounded-full ${discordStatusMeta.dotClass}`} />
                    <span>{discordStatusMeta.label}</span>
                  </span>
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {t('discordDesc')}
                </p>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={effectiveDiscordSettings.enabled}
              aria-label="Enable Discord Rich Presence"
              disabled={updateDiscordMutation.isPending}
              onClick={() => saveDiscordSettings({ enabled: !effectiveDiscordSettings.enabled })}
              className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors disabled:opacity-50 ${
                effectiveDiscordSettings.enabled
                  ? 'bg-[var(--keyColor)]'
                  : 'bg-[var(--systemQuaternary)]'
              }`}
            >
              <span
                className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                  effectiveDiscordSettings.enabled ? 'translate-x-5.5' : 'translate-x-0.5'
                }`}
              />
            </button>
          </div>

          {/* Show Hi-Res / Lossless quality toggle */}
          <div className="flex items-center justify-between gap-4 px-5 py-3.5">
            <div>
              <div className="text-[13px] font-semibold text-[var(--systemPrimary)]">
                {t('discordLosslessTitle')}
              </div>
              <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                {t('discordLosslessDesc')}
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={effectiveDiscordSettings.showLosslessBadge}
              aria-label="Show Hi-Res / Lossless quality in status"
              disabled={!effectiveDiscordSettings.enabled || updateDiscordMutation.isPending}
              onClick={() =>
                saveDiscordSettings({
                  showLosslessBadge: !effectiveDiscordSettings.showLosslessBadge,
                })
              }
              className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
                effectiveDiscordSettings.showLosslessBadge
                  ? 'bg-[var(--keyColor)]'
                  : 'bg-[var(--systemQuaternary)]'
              }`}
            >
              <span
                className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                  effectiveDiscordSettings.showLosslessBadge ? 'translate-x-5.5' : 'translate-x-0.5'
                }`}
              />
            </button>
          </div>

          {/* Clear presence when paused toggle */}
          <div className="flex items-center justify-between gap-4 px-5 py-3.5">
            <div>
              <div className="text-[13px] font-semibold text-[var(--systemPrimary)]">
                {t('discordClearOnPauseTitle')}
              </div>
              <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                {t('discordClearOnPauseDesc')}
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={effectiveDiscordSettings.clearOnPause}
              aria-label="Clear presence when paused"
              disabled={!effectiveDiscordSettings.enabled || updateDiscordMutation.isPending}
              onClick={() =>
                saveDiscordSettings({ clearOnPause: !effectiveDiscordSettings.clearOnPause })
              }
              className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
                effectiveDiscordSettings.clearOnPause
                  ? 'bg-[var(--keyColor)]'
                  : 'bg-[var(--systemQuaternary)]'
              }`}
            >
              <span
                className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                  effectiveDiscordSettings.clearOnPause ? 'translate-x-5.5' : 'translate-x-0.5'
                }`}
              />
            </button>
          </div>

          {/* Optional Custom Application Client ID */}
          <div className="space-y-2.5 px-5 py-4">
            <div>
              <label
                htmlFor="discord-client-id-input"
                className="text-[13px] font-semibold text-[var(--systemPrimary)]"
              >
                {t('discordClientIdTitle')}
              </label>
              <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                {t('discordClientIdDesc', { defaultId: DEFAULT_DISCORD_CLIENT_ID })}
              </p>
            </div>
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
              <input
                id="discord-client-id-input"
                type="text"
                inputMode="numeric"
                placeholder={DEFAULT_DISCORD_CLIENT_ID}
                value={clientIdDraft}
                disabled={updateDiscordMutation.isPending}
                onChange={(e) => setClientIdDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && clientIdDirty) {
                    saveDiscordSettings({ clientId: trimmedDraft || null });
                  }
                }}
                className="min-w-0 flex-1 rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 font-mono text-[12.5px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none disabled:opacity-50"
              />
              <div className="flex shrink-0 items-center gap-2">
                <button
                  type="button"
                  disabled={!clientIdDirty || updateDiscordMutation.isPending}
                  onClick={() => saveDiscordSettings({ clientId: trimmedDraft || null })}
                  className="rounded-full bg-[var(--button-pill-bg)] px-3.5 py-1.5 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-45"
                >
                  {t('commonSave')}
                </button>
                <button
                  type="button"
                  disabled={
                    updateDiscordMutation.isPending ||
                    (!effectiveDiscordSettings.clientId && !trimmedDraft)
                  }
                  onClick={() => {
                    setClientIdDraft('');
                    saveDiscordSettings({ clientId: null });
                  }}
                  title={t('commonReset')}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--labelDivider)] px-3 py-1.5 text-[12px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-45"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  <span>{t('commonReset')}</span>
                </button>
              </div>
            </div>
            {updateDiscordMutation.isError && (
              <p className="text-[11px] text-[#ff6961]">
                {extractErrorMessage(updateDiscordMutation.error)}
              </p>
            )}
          </div>
        </div>
      </section>

      {/* Appearance, Zoom Level & Language */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionAppearance')}
        </div>

        {/* Theme Card */}
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
            {t('themeTitle')}
          </div>
          <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">{t('themeDesc')}</p>

          <div className="mt-4 grid grid-cols-3 gap-2.5">
            {THEME_OPTIONS.map(({ id, labelKey, icon: Icon }) => {
              const active = theme === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setTheme(id)}
                  className={`flex items-center justify-center gap-2 rounded-[10px] border px-3 py-2.5 text-[13px] font-semibold transition-colors ${
                    active
                      ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/15 text-[var(--systemPrimary)]'
                      : 'border-[var(--labelDivider)] bg-transparent text-[var(--systemSecondary)] hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]'
                  }`}
                >
                  <Icon className={`h-4 w-4 ${active ? 'text-[var(--keyColor)]' : ''}`} />
                  <span>{t(labelKey)}</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Zoom Level Card (Spotify / Apple Music frosted-glass style) */}
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]/90 p-5 shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] backdrop-blur-md">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="flex items-start gap-3">
              <ZoomIn className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                    {t('zoomTitle')}
                  </span>
                  <span className="tabular-nums rounded-full bg-[var(--keyColor)]/15 px-2.5 py-0.5 text-[11px] font-semibold text-[var(--keyColor)]">
                    {effectiveUiPrefs.uiZoomPercent}%
                  </span>
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {t('zoomSubtitle')}
                </p>
              </div>
            </div>

            <div className="flex items-center gap-2">
              <div className="hidden items-center gap-1.5 text-[11px] text-[var(--systemSecondary)] sm:flex">
                <kbd className="rounded-[5px] border border-[var(--labelDivider)] bg-black/25 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--systemPrimary)]">
                  Ctrl -
                </kbd>
                <kbd className="rounded-[5px] border border-[var(--labelDivider)] bg-black/25 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--systemPrimary)]">
                  Ctrl +
                </kbd>
              </div>
              <button
                type="button"
                disabled={effectiveUiPrefs.uiZoomPercent === 100 || setUiZoomMutation.isPending}
                onClick={() => handleSetZoom(100)}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--labelDivider)] px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-45"
              >
                <RotateCcw className="h-3 w-3" />
                <span>{t('zoomReset')}</span>
              </button>
            </div>
          </div>

          {/* 3 Layout Preview Illustrations: Dense (70%), Default (100%), Spacious (130%) */}
          <div className="mt-4 grid grid-cols-3 gap-3">
            {(
              [
                { variant: 'dense', zoom: 70, label: t('zoomDense') },
                { variant: 'default', zoom: 100, label: t('zoomDefault') },
                { variant: 'spacious', zoom: 130, label: t('zoomSpacious') },
              ] as const
            ).map(({ variant, zoom, label }) => {
              const active = effectiveUiPrefs.uiZoomPercent === zoom;
              return (
                <button
                  key={variant}
                  type="button"
                  onClick={() => handleSetZoom(zoom)}
                  className={`group flex flex-col items-center gap-2 rounded-[12px] border p-2.5 text-center transition-all ${
                    active
                      ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/10'
                      : 'border-[var(--labelDivider)] bg-black/15 hover:border-white/20 hover:bg-black/25'
                  }`}
                >
                  <ZoomLayoutPreview variant={variant} active={active} />
                  <div className="flex items-center gap-1.5 text-[12px] font-semibold">
                    <span
                      className={
                        active ? 'text-[var(--systemPrimary)]' : 'text-[var(--systemSecondary)]'
                      }
                    >
                      {label}
                    </span>
                    <span className="tabular-nums text-[10.5px] text-[var(--systemTertiary)]">
                      {zoom}%
                    </span>
                  </div>
                </button>
              );
            })}
          </div>

          {/* Stepped Dot Slider (70% - 130%) */}
          <div className="mt-5 px-1">
            <div className="relative flex h-6 items-center">
              <div className="absolute inset-x-1.5 h-1 rounded-full bg-[var(--systemQuaternary)]" />
              <div
                className="absolute left-1.5 h-1 rounded-full bg-[var(--keyColor)] transition-all duration-150"
                style={{
                  width: `calc(${(currentZoomIndex / (VALID_UI_ZOOM_LEVELS.length - 1)) * 100}% - 6px)`,
                }}
              />
              <div className="relative z-10 flex w-full items-center justify-between">
                {VALID_UI_ZOOM_LEVELS.map((step, idx) => {
                  const isSelected = step === effectiveUiPrefs.uiZoomPercent;
                  const isPassed = idx <= currentZoomIndex;
                  return (
                    <button
                      key={step}
                      type="button"
                      onClick={() => handleSetZoom(step)}
                      aria-label={`Set zoom to ${step}%`}
                      aria-pressed={isSelected}
                      className="group flex size-5 items-center justify-center focus:outline-none"
                    >
                      <span
                        className={`block rounded-full transition-all ${
                          isSelected
                            ? 'size-3.5 bg-white ring-3 ring-[var(--keyColor)] shadow'
                            : isPassed
                              ? 'size-2 bg-[var(--keyColor)] group-hover:scale-125'
                              : 'size-2 bg-[var(--systemTertiary)]/60 group-hover:scale-125 group-hover:bg-white/70'
                        }`}
                      />
                    </button>
                  );
                })}
              </div>
              <input
                type="range"
                min={0}
                max={VALID_UI_ZOOM_LEVELS.length - 1}
                step={1}
                value={currentZoomIndex}
                onChange={(e) => {
                  const next = VALID_UI_ZOOM_LEVELS[Number(e.target.value)] ?? 100;
                  handleSetZoom(next);
                }}
                aria-label={t('zoomTitle')}
                className="sr-only"
              />
            </div>

            <div className="mt-1.5 flex items-center justify-between">
              {VALID_UI_ZOOM_LEVELS.map((step) => {
                const isSelected = step === effectiveUiPrefs.uiZoomPercent;
                return (
                  <button
                    key={step}
                    type="button"
                    onClick={() => handleSetZoom(step)}
                    className={`tabular-nums text-[10.5px] font-semibold transition-colors ${
                      isSelected
                        ? 'text-[var(--keyColor)]'
                        : 'text-[var(--systemTertiary)] hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    {step}%
                  </button>
                );
              })}
            </div>
          </div>

          {setUiZoomMutation.isError && (
            <p className="mt-2 text-[11px] text-[#ff6961]">
              {extractErrorMessage(setUiZoomMutation.error)}
            </p>
          )}
        </div>

        {/* Language Card */}
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          <div className="flex items-start gap-3">
            <Languages className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
            <div>
              <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                {t('languageTitle')}
              </div>
              <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                {t('languageDesc')}
              </p>
            </div>
          </div>

          <div className="mt-4 grid grid-cols-2 gap-2.5">
            {(
              [
                { id: 'en', label: t('languageEnglish'), code: 'EN' },
                { id: 'id', label: t('languageIndonesian'), code: 'ID' },
              ] as Array<{ id: AppLanguage; label: string; code: string }>
            ).map(({ id, label, code }) => {
              const active = effectiveUiPrefs.appLanguage === id;
              return (
                <button
                  key={id}
                  type="button"
                  disabled={updateUiPrefsMutation.isPending}
                  onClick={() => patchUiPrefs({ appLanguage: id })}
                  className={`flex items-center justify-between gap-2 rounded-[10px] border px-3.5 py-2.5 text-[13px] font-semibold transition-colors ${
                    active
                      ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/15 text-[var(--systemPrimary)]'
                      : 'border-[var(--labelDivider)] bg-transparent text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)]/40 hover:text-[var(--systemPrimary)]'
                  }`}
                >
                  <span className="flex items-center gap-2 truncate">
                    <span className="rounded bg-black/25 px-1.5 py-0.5 font-mono text-[10px] text-[var(--systemSecondary)]">
                      {code}
                    </span>
                    <span className="truncate">{label}</span>
                  </span>
                  {active && <Check className="h-4 w-4 shrink-0 text-[var(--keyColor)]" />}
                </button>
              );
            })}
          </div>
        </div>
      </section>

      {/* Content Preferences */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionContentPrefs')}
        </div>
        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          {(
            [
              {
                key: 'preferMusicOnly',
                title: t('prefMusicOnlyTitle'),
                description: t('prefMusicOnlyDesc'),
                Icon: Music,
              },
              {
                key: 'hideRecents',
                title: t('prefHideRecentsTitle'),
                description: t('prefHideRecentsDesc'),
                Icon: Eye,
              },
              {
                key: 'hideVideosFromHome',
                title: t('prefHideVideosTitle'),
                description: t('prefHideVideosDesc'),
                Icon: Eye,
              },
              {
                key: 'hideTopPicks',
                title: t('prefHideTopPicksTitle'),
                description: t('prefHideTopPicksDesc'),
                Icon: Eye,
              },
              {
                key: 'hideMoods',
                title: t('prefHideMoodsTitle'),
                description: t('prefHideMoodsDesc'),
                Icon: Eye,
              },
              {
                key: 'blurUnfocusedLyrics',
                title: t('prefBlurLyricsTitle'),
                description: t('prefBlurLyricsDesc'),
                Icon: Mic2,
              },
              {
                key: 'shareListeningActivity',
                title: t('prefShareActivityTitle'),
                description: t('prefShareActivityDesc'),
                Icon: Globe,
              },
            ] as const
          ).map(({ key, title, description, Icon }) => {
            const checked = effectiveUiPrefs[key];
            return (
              <div key={key} className="flex items-center justify-between gap-4 px-5 py-4">
                <div className="flex items-start gap-3">
                  <Icon className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
                  <div>
                    <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                      {title}
                    </div>
                    <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                      {description}
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={checked}
                  aria-label={title}
                  disabled={updateUiPrefsMutation.isPending}
                  onClick={() => patchUiPrefs({ [key]: !checked })}
                  className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors disabled:opacity-50 ${
                    checked ? 'bg-[var(--keyColor)]' : 'bg-[var(--systemQuaternary)]'
                  }`}
                >
                  <span
                    className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                      checked ? 'translate-x-5.5' : 'translate-x-0.5'
                    }`}
                  />
                </button>
              </div>
            );
          })}
        </div>
      </section>

      {/* Apple Music */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionAppleMusic')}
        </div>
        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          <PrefSwitchRow
            icon={User}
            title={t('prefAppleArtistArtTitle')}
            description={t('prefAppleArtistArtDesc')}
            checked={effectiveUiPrefs.appleArtistArt}
            disabled={updateUiPrefsMutation.isPending}
            onToggle={() => patchUiPrefs({ appleArtistArt: !effectiveUiPrefs.appleArtistArt })}
          />
          <PrefSwitchRow
            icon={Sparkles}
            title={t('prefAppleAnimatedTitle')}
            description={t('prefAppleAnimatedDesc')}
            checked={effectiveUiPrefs.appleAnimatedArtwork}
            disabled={updateUiPrefsMutation.isPending}
            onToggle={() =>
              patchUiPrefs({ appleAnimatedArtwork: !effectiveUiPrefs.appleAnimatedArtwork })
            }
          />
        </div>
      </section>

      {/* Listen Together */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionListenTogether')}
        </div>
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-5 py-4">
          <div className="mb-3 flex items-center gap-2 text-[13.5px] font-semibold text-[var(--systemPrimary)]">
            <Users className="h-4 w-4 text-[var(--keyColor)]" />
            <span>{t('sectionListenTogether')}</span>
          </div>
          <ListenTogetherPanel />
        </div>
      </section>

      {/* Lyrics Sources Priority & Toggles */}
      <section className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
            {t('sectionLyricsSources')}
          </div>
          <div className="flex items-center gap-2">
            <span className="tabular-nums rounded-full bg-[var(--systemQuaternary)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--systemSecondary)]">
              {enabledLyricsCount}/{effectiveLyricsSources.sources.length}{' '}
              {t('lyricsSourcesEnabledCount')}
            </span>
            <button
              type="button"
              disabled={updateLyricsSourcesMutation.isPending}
              onClick={handleResetLyricsSources}
              className="inline-flex items-center gap-1 rounded-full border border-[var(--labelDivider)] px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-45"
            >
              <RotateCcw className="h-3 w-3" />
              <span>{t('lyricsSourcesReset')}</span>
            </button>
          </div>
        </div>

        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          <div className="flex items-start gap-3">
            <Mic2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
            <div>
              <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                {t('lyricsSourcesTitle')}
              </div>
              <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                {t('lyricsSourcesDesc')}
              </p>
            </div>
          </div>

          <div className="mt-4 space-y-1.5">
            {effectiveLyricsSources.sources.map((src, idx) => {
              const meta = LYRICS_SOURCE_META[src.id] ?? {
                name: src.id,
                subtitle: '',
                syncBadge: 'line' as const,
              };
              const badgeLabel =
                meta.syncBadge === 'word'
                  ? t('lyricsWordSync')
                  : meta.syncBadge === 'plain'
                    ? t('lyricsPlainText')
                    : t('lyricsLineSync');
              const badgeClass =
                meta.syncBadge === 'word'
                  ? 'bg-[var(--keyColor)]/15 text-[var(--keyColor)]'
                  : meta.syncBadge === 'plain'
                    ? 'bg-[var(--systemQuaternary)] text-[var(--systemSecondary)]'
                    : 'bg-[#30d158]/15 text-[#30d158]';

              return (
                <div
                  key={src.id}
                  className={`flex items-center justify-between gap-3 rounded-[10px] border px-3 py-2.5 transition-colors ${
                    src.enabled
                      ? 'border-[var(--labelDivider)] bg-black/15'
                      : 'border-[var(--labelDivider)]/60 bg-black/5 opacity-60'
                  }`}
                >
                  <div className="flex min-w-0 flex-1 items-center gap-3">
                    <span className="tabular-nums grid size-6 shrink-0 place-items-center rounded-[6px] bg-[var(--systemQuaternary)] text-[11px] font-bold text-[var(--systemSecondary)]">
                      {idx + 1}
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-[13px] font-semibold text-[var(--systemPrimary)]">
                          {meta.name}
                        </span>
                        <span
                          className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold ${badgeClass}`}
                        >
                          {badgeLabel}
                        </span>
                      </div>
                      <div className="truncate text-[11px] text-[var(--systemSecondary)]">
                        {meta.subtitle}
                      </div>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      disabled={idx === 0 || updateLyricsSourcesMutation.isPending}
                      onClick={() => handleMoveLyricsSource(idx, -1)}
                      title={t('lyricsSourcesMoveUp')}
                      aria-label={`${t('lyricsSourcesMoveUp')} ${meta.name}`}
                      className="grid size-7 place-items-center rounded-[7px] border border-[var(--labelDivider)] text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-30"
                    >
                      <ArrowUp className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      disabled={
                        idx === effectiveLyricsSources.sources.length - 1 ||
                        updateLyricsSourcesMutation.isPending
                      }
                      onClick={() => handleMoveLyricsSource(idx, 1)}
                      title={t('lyricsSourcesMoveDown')}
                      aria-label={`${t('lyricsSourcesMoveDown')} ${meta.name}`}
                      className="grid size-7 place-items-center rounded-[7px] border border-[var(--labelDivider)] text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-30"
                    >
                      <ArrowDown className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={src.enabled}
                      aria-label={meta.name}
                      disabled={updateLyricsSourcesMutation.isPending}
                      onClick={() => handleToggleLyricsSource(src.id)}
                      className={`relative ml-1 inline-flex h-5.5 w-10 shrink-0 cursor-pointer items-center rounded-full transition-colors disabled:opacity-50 ${
                        src.enabled ? 'bg-[var(--keyColor)]' : 'bg-[var(--systemQuaternary)]'
                      }`}
                    >
                      <span
                        className={`inline-block size-4.5 transform rounded-full bg-white shadow transition-transform ${
                          src.enabled ? 'translate-x-5' : 'translate-x-0.5'
                        }`}
                      />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>

          {updateLyricsSourcesMutation.isError && (
            <p className="mt-2.5 text-[11px] text-[#ff6961]">
              {extractErrorMessage(updateLyricsSourcesMutation.error)}
            </p>
          )}
        </div>
      </section>

      {/* Local Music & Network Sources (SMB / WebDAV) */}
      <section className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
            {t('sectionLocalSources')}
          </div>
          <button
            type="button"
            onClick={handleScanLocalLibrary}
            disabled={localLibMutations.scan.isPending || localFolders.length === 0}
            className="inline-flex items-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-3 py-1 text-[11px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25 disabled:opacity-45"
          >
            <RefreshCw
              className={`h-3 w-3 ${localLibMutations.scan.isPending ? 'animate-spin' : ''}`}
            />
            <span>
              {localLibMutations.scan.isPending ? t('libraryScanning') : t('libraryScanLibrary')}
            </span>
          </button>
        </div>

        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          {/* Configured Folders & Network Shares */}
          <div className="space-y-3 p-5">
            <div className="flex items-start gap-3">
              <HardDrive className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  {t('localIndexedTitle')}
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {t('localIndexedDesc')}
                </p>
              </div>
            </div>

            {localFolders.length === 0 ? (
              <div className="rounded-[10px] border border-dashed border-[var(--labelDivider)] px-4 py-4 text-center text-[12px] text-[var(--systemSecondary)]">
                {t('localEmptyList')}
              </div>
            ) : (
              <div className="space-y-2">
                {localFolders.map((folder) => {
                  const isRemoving =
                    localLibMutations.removeFolder.isPending &&
                    localLibMutations.removeFolder.variables === folder.id;
                  const kindBadge =
                    folder.kind === 'webDav'
                      ? { label: 'WebDAV', Icon: Globe }
                      : folder.kind === 'smb'
                        ? { label: 'SMB', Icon: Server }
                        : { label: t('commonLocal'), Icon: FolderOpen };
                  const KindIcon = kindBadge.Icon;
                  return (
                    <div
                      key={folder.id}
                      className="flex items-center justify-between gap-3 rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3.5 py-2.5"
                    >
                      <div className="flex min-w-0 flex-1 items-center gap-3">
                        <div className="grid size-8 shrink-0 place-items-center rounded-[8px] bg-[var(--keyColor)]/15 text-[var(--keyColor)]">
                          <KindIcon className="h-4 w-4" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-[13px] font-semibold text-[var(--systemPrimary)]">
                              {folder.name}
                            </span>
                            <span className="shrink-0 rounded-full bg-[var(--systemQuaternary)] px-2 py-0.5 text-[10px] font-semibold text-[var(--systemSecondary)]">
                              {kindBadge.label}
                            </span>
                            <span className="tabular-nums shrink-0 text-[11px] text-[var(--systemTertiary)]">
                              {t('localTrackCount', { count: folder.trackCount })}
                            </span>
                          </div>
                          <div
                            className="truncate font-mono text-[11px] text-[var(--systemSecondary)]"
                            title={folder.path}
                          >
                            {folder.path}
                          </div>
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={isRemoving}
                        onClick={() => localLibMutations.removeFolder.mutate(folder.id)}
                        title={`Remove ${folder.name}`}
                        aria-label={`Remove ${folder.name}`}
                        className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--labelDivider)] px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:border-[#ff6961]/50 hover:text-[#ff6961] disabled:opacity-50"
                      >
                        {isRemoving ? (
                          <Loader2 className="h-3 w-3 animate-spin" />
                        ) : (
                          <Trash2 className="h-3 w-3" />
                        )}
                        <span>{t('commonRemove')}</span>
                      </button>
                    </div>
                  );
                })}
              </div>
            )}

            {localNotice && (
              <p
                className={`text-[12px] ${
                  localNotice.kind === 'error' ? 'text-[#ff6961]' : 'text-[#30d158]'
                }`}
              >
                {localNotice.text}
              </p>
            )}
            {lastScanSummary && lastScanSummary.errors.length > 0 && (
              <div className="space-y-1 rounded-[10px] border border-[#ff6961]/30 bg-[#ff6961]/10 px-3 py-2 text-[11px] text-[#ff6961]">
                {lastScanSummary.errors.slice(0, 3).map((err, i) => (
                  <div key={i} className="truncate" title={err}>
                    {err}
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Add Local Folder */}
          <div className="space-y-3 p-5">
            <div className="flex items-start gap-3">
              <FolderPlus className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                  {t('localAddFolderTitle')}
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  {t('localAddFolderDesc')}
                </p>
              </div>
            </div>
            <div className="flex flex-col gap-2 sm:flex-row">
              <input
                type="text"
                placeholder="C:\Users\You\Music"
                value={localFolderPathDraft}
                onChange={(e) => setLocalFolderPathDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && localFolderPathDraft.trim()) handleAddLocalFolder();
                }}
                aria-label="Local music folder path"
                className="min-w-0 flex-1 rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 font-mono text-[12px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none"
              />
              <button
                type="button"
                disabled={isPickingFolder || localLibMutations.addFolder.isPending}
                onClick={handleBrowseLocalFolder}
                title="Browse Windows folder"
                className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-full border border-[var(--labelDivider)] bg-transparent px-3.5 py-2 text-[12px] font-semibold text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 disabled:opacity-45"
              >
                {isPickingFolder ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <FolderOpen className="h-3.5 w-3.5" />
                )}
                <span>{t('localBrowseBtn')}</span>
              </button>
              <button
                type="button"
                disabled={isPickingFolder || localLibMutations.addFolder.isPending}
                onClick={handleAddLocalFolder}
                className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-45"
              >
                {localLibMutations.addFolder.isPending || isPickingFolder ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <FolderPlus className="h-3.5 w-3.5" />
                )}
                <span>{t('localAddFolderBtn')}</span>
              </button>
            </div>
          </div>

          {/* Filter Non-Music Audio Toggle */}
          <div className="flex items-center justify-between gap-4 px-5 py-4">
            <div className="flex items-start gap-3">
              <Filter className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                  {t('localFilterNonMusicTitle')}
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  {t('localFilterNonMusicDesc')}
                </p>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={filterNonMusicEnabled}
              aria-label="Filter non-music audio"
              disabled={localLibMutations.setFilterNonMusic.isPending}
              onClick={() =>
                localLibMutations.setFilterNonMusic.mutate(!filterNonMusicEnabled)
              }
              className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors disabled:opacity-50 ${
                filterNonMusicEnabled ? 'bg-[var(--keyColor)]' : 'bg-[var(--systemQuaternary)]'
              }`}
            >
              <span
                className={`inline-block size-5 transform rounded-full bg-white shadow transition-transform ${
                  filterNonMusicEnabled ? 'translate-x-5.5' : 'translate-x-0.5'
                }`}
              />
            </button>
          </div>

          {/* Configure SMB / WebDAV Network Share */}
          <div className="space-y-3.5 p-5">
            <div className="flex items-start gap-3">
              <Server className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                  {t('localNetworkTitle')}
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  {t('localNetworkDesc')}
                </p>
              </div>
            </div>

            <div className="flex gap-2">
              {(
                [
                  { id: 'smb', label: 'SMB (\\\\server\\share)', Icon: Server },
                  { id: 'webDav', label: 'WebDAV (http / https)', Icon: Globe },
                ] as const
              ).map(({ id, label, Icon }) => {
                const active = networkKind === id;
                return (
                  <button
                    key={id}
                    type="button"
                    onClick={() => setNetworkKind(id)}
                    className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-[12px] font-semibold transition-colors ${
                      active
                        ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/15 text-[var(--systemPrimary)]'
                        : 'border-[var(--labelDivider)] bg-transparent text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)]/50 hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    <Icon className="h-3.5 w-3.5" />
                    <span>{label}</span>
                  </button>
                );
              })}
            </div>

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <input
                type="text"
                placeholder={
                  networkKind === 'webDav'
                    ? 'https://nas.local/webdav/Music'
                    : '\\\\192.168.1.10\\Music'
                }
                value={networkPathDraft}
                onChange={(e) => setNetworkPathDraft(e.target.value)}
                aria-label="Network share path or URL"
                className="rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 font-mono text-[12px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none sm:col-span-2"
              />
              <input
                type="text"
                placeholder={t('localDisplayNamePlaceholder')}
                value={networkNameDraft}
                onChange={(e) => setNetworkNameDraft(e.target.value)}
                aria-label={t('localDisplayNamePlaceholder')}
                className="rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 text-[12px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none sm:col-span-2"
              />
              <input
                type="text"
                placeholder={t('localUsernamePlaceholder')}
                value={networkUserDraft}
                onChange={(e) => setNetworkUserDraft(e.target.value)}
                aria-label={t('localUsernamePlaceholder')}
                className="rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 text-[12px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none"
              />
              <input
                type="password"
                placeholder={t('localPasswordPlaceholder')}
                value={networkPassDraft}
                onChange={(e) => setNetworkPassDraft(e.target.value)}
                aria-label={t('localPasswordPlaceholder')}
                className="rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 text-[12px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none"
              />
            </div>

            <div className="flex justify-end">
              <button
                type="button"
                disabled={!networkPathDraft.trim() || localLibMutations.configureShare.isPending}
                onClick={handleConfigureNetworkShare}
                className="inline-flex items-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-45"
              >
                {localLibMutations.configureShare.isPending ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Server className="h-3.5 w-3.5" />
                )}
                <span>{t('localSaveShareBtn')}</span>
              </button>
            </div>
          </div>
        </div>
      </section>

      {/* App Updates */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('updateSectionTitle')}
        </div>
        <div className="space-y-3 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-4">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-3">
              <UpdateArrowIcon className="h-4 w-4 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  {t('updateCurrentVersion')}
                </div>
                <div className="tabular-nums text-[12px] text-[var(--systemSecondary)]">
                  v{appInfo?.coreVersion ?? '0.1.0'}
                </div>
              </div>
            </div>
            <button
              type="button"
              disabled={updStatus === 'checking' || updBusy}
              onClick={() => void checkUpdate(false)}
              className="rounded-full bg-[var(--button-pill-bg)] px-4 py-1.5 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-60"
            >
              {updStatus === 'checking' ? t('updateChecking') : t('updateCheckBtn')}
            </button>
          </div>

          {updStatus === 'upToDate' && (
            <span className="inline-block rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-500">
              {t('updateUpToDate')}
            </span>
          )}

          {(updStatus === 'available' || updBusy) && updInfo && (
            <div className="space-y-3">
              <span className="inline-block rounded-full bg-[#1d7afc]/15 px-2.5 py-0.5 text-[11px] font-semibold text-[#1d7afc]">
                {t('updateAvailableBadge', { version: updInfo.latestVersion })}
              </span>
              {updInfo.releaseNotes && (
                <details className="text-[12px] text-[var(--systemSecondary)]">
                  <summary className="cursor-pointer font-semibold text-[var(--systemPrimary)]">
                    {t('updateReleaseNotes')}
                  </summary>
                  <pre className="mt-2 max-h-48 overflow-auto whitespace-pre-wrap font-sans">
                    {updInfo.releaseNotes}
                  </pre>
                </details>
              )}
              {!updInfo.installerUrl && (
                <p className="text-[11px] text-[#ff6961]">{t('updateNoInstaller')}</p>
              )}
              <button
                type="button"
                disabled={updBusy || !updInfo.installerUrl}
                onClick={() => void installUpdate()}
                className="flex items-center gap-2 rounded-full bg-[#1d7afc] px-4 py-1.5 text-[12px] font-bold text-white transition-transform active:scale-95 disabled:opacity-60"
              >
                {updBusy && <UpdateSpinnerIcon className="h-3.5 w-3.5 animate-spin" />}
                {updStatus === 'downloading'
                  ? t('updateDownloading', { percent: Math.round(updProgress?.percent ?? 0) })
                  : updStatus === 'verifying'
                    ? t('updateVerifying')
                    : updStatus === 'installing'
                      ? t('updateInstalling')
                      : t('updateInstallBtn')}
              </button>
              {updBusy && (
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--labelDivider)]">
                  <div
                    className="h-full rounded-full bg-[#1d7afc] transition-[width] duration-150"
                    style={{
                      width: `${updStatus === 'downloading' ? (updProgress?.percent ?? 0) : 100}%`,
                    }}
                  />
                </div>
              )}
            </div>
          )}

          {updError && (
            <p className="text-[11px] text-[#ff6961]">
              {updStatus === 'error' ? `${t('updateCheckFailed')}: ` : ''}
              {updError === 'NO_INSTALLER' ? t('updateNoInstaller') : updError}
            </p>
          )}
        </div>
      </section>

      {/* Add-ons & Engine Info */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionSourcesRuntime')}
        </div>
        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          <div className="flex items-center justify-between p-4">
            <div className="flex items-center gap-3">
              <Puzzle className="h-4 w-4 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  {t('runtimeAddonsTitle')}
                </div>
                <div className="text-[12px] text-[var(--systemSecondary)]">
                  {t('runtimeAddonsCount', { count: appInfo?.installedAddons ?? 0 })}
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setAddonModalOpen(true)}
              className="rounded-full bg-[var(--button-pill-bg)] px-4 py-1.5 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95"
            >
              {t('runtimeManageAddonsBtn')}
            </button>
          </div>

          <div className="space-y-3 p-4">
            <div className="flex items-start gap-3">
              <Sparkles className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  {t('runtimeModeTitle')}
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {t('runtimeModeDesc')}
                </p>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              {ADDON_RESOLUTION_OPTIONS.map((opt) => {
                const active = resolutionMode === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    disabled={setResolutionModeMutation.isPending}
                    onClick={() => setResolutionModeMutation.mutate(opt.id)}
                    className={`flex flex-col items-start rounded-[10px] border p-3 text-left transition-colors ${
                      active
                        ? 'border-[var(--keyColor)] bg-[var(--keyColor)]/15 text-[var(--systemPrimary)]'
                        : 'border-[var(--labelDivider)] bg-transparent text-[var(--systemSecondary)] hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    <span className="text-[12.5px] font-semibold leading-tight text-[var(--systemPrimary)]">
                      {t(opt.labelKey)}
                    </span>
                    <span className="mt-1 text-[11px] leading-snug text-[var(--systemSecondary)]">
                      {t(opt.descKey)}
                    </span>
                  </button>
                );
              })}
            </div>

            {setResolutionModeMutation.isError && (
              <p className="text-[11px] text-[#ff6961]">
                {extractErrorMessage(setResolutionModeMutation.error)}
              </p>
            )}
          </div>

          <div className="grid grid-cols-2 gap-4 p-4 text-[12px]">
            <div>
              <div className="text-[var(--systemTertiary)]">{t('runtimeCoreEngine')}</div>
              <div className="tabular-nums mt-0.5 font-semibold text-[var(--systemPrimary)]">
                bitchord-core v{appInfo?.coreVersion ?? '0.1.0'}
              </div>
            </div>
            <div>
              <div className="text-[var(--systemTertiary)]">{t('runtimeInnertubeClient')}</div>
              <div className="tabular-nums mt-0.5 font-semibold text-[var(--systemPrimary)]">
                WEB_REMIX {appInfo?.innertubeClientVersion ?? '1.20250101.01.00'}
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* Backup and Restore + Replay */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          {t('sectionBackupRestore')}
        </div>
        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          {/* Replay Progress Entry */}
          <div className="flex flex-col justify-between gap-3 p-5 sm:flex-row sm:items-center">
            <div className="flex items-start gap-3">
              <Sparkles className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  Replay {replayStats?.year ?? currentYear}
                </div>
                <p className="tabular-nums mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {replayStats?.hasHistory
                    ? t('backupReplaySummary', {
                        minutes: replayStats.totalMinutesListened.toLocaleString(),
                        plays: replayStats.totalPlays.toLocaleString(),
                      })
                    : t('backupReplayEmpty')}
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setReplayModalOpen(true)}
              className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-4 py-1.5 text-[12px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25"
            >
              <Sparkles className="h-3.5 w-3.5" />
              <span>{t('backupOpenReplay')}</span>
            </button>
          </div>

          {/* Export / Import JSON Backup */}
          <div className="space-y-3.5 p-5">
            <div className="flex items-start gap-3">
              <Database className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  {t('backupJsonTitle')}
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  {t('backupJsonDesc')}
                </p>
              </div>
            </div>

            <div className="space-y-1.5 rounded-lg border border-[var(--labelDivider)]/70 bg-[var(--systemQuaternary)]/25 px-3 py-2.5">
              <label className="flex cursor-pointer items-center gap-2 text-[12px] font-medium text-[var(--systemPrimary)]">
                <input
                  type="checkbox"
                  checked={includeAddonsInBackup}
                  onChange={(e) => setIncludeAddonsInBackup(e.target.checked)}
                  className="h-3.5 w-3.5 rounded border-[var(--labelDivider)] accent-[var(--keyColor)]"
                />
                <span>{t('backupIncludeAddonsLabel')}</span>
              </label>
              <p className="text-[11px] leading-relaxed text-[var(--systemSecondary)]">
                {t('backupAddonsPrivacyNote')}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5 pt-0.5">
              <button
                type="button"
                onClick={handleExportBackup}
                disabled={exportBackupMutation.isPending || importBackupMutation.isPending}
                className="inline-flex items-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-50"
              >
                {exportBackupMutation.isPending ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Download className="h-3.5 w-3.5" />
                )}
                <span>{t('backupExportBtn')}</span>
              </button>

              <button
                type="button"
                onClick={() => importFileInputRef.current?.click()}
                disabled={exportBackupMutation.isPending || importBackupMutation.isPending}
                className="inline-flex items-center gap-1.5 rounded-full border border-[var(--labelDivider)] bg-transparent px-4 py-2 text-[12px] font-semibold text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 disabled:opacity-50"
              >
                {importBackupMutation.isPending ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Upload className="h-3.5 w-3.5" />
                )}
                <span>{t('backupImportBtn')}</span>
              </button>

              <input
                ref={importFileInputRef}
                type="file"
                accept=".json,application/json"
                onChange={handleImportFileSelected}
                aria-label="Import backup JSON file"
                className="hidden"
              />
            </div>

            {backupNotice && (
              <p
                className={`text-[12px] ${
                  backupNotice.kind === 'error' ? 'text-[#ff6961]' : 'text-[#30d158]'
                }`}
              >
                {backupNotice.text}
              </p>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
</file>

<file path="ui/src/hooks/useMusicQueries.ts">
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

export function useAppInfoQuery() {
  return useQuery({
    queryKey: ['app-info'],
    queryFn: getAppInfo,
    staleTime: 60_000,
  });
}

export function useHomeFeedQuery() {
  return useInfiniteQuery({
    queryKey: ['home-feed'],
    initialPageParam: null as string | null,
    queryFn: ({ pageParam }) =>
      pageParam ? getHomeFeedContinuation(pageParam) : getHomeFeed(),
    getNextPageParam: (lastPage) =>
      lastPage.continuation && lastPage.continuation.trim().length > 0
        ? lastPage.continuation
        : undefined,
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
    retry: 1,
  });
}

export function useLikedSongsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['liked-songs'],
    queryFn: getLikedSongs,
    enabled,
    staleTime: 5 * 60_000,
    retry: 1,
  });
}

export function useLibraryAlbumsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['library-albums'],
    queryFn: getLibraryAlbums,
    enabled,
    staleTime: 5 * 60_000,
    retry: 1,
  });
}

export function useLibraryArtistsQuery(enabled: boolean) {
  return useQuery({
    queryKey: ['library-artists'],
    queryFn: getLibraryArtists,
    enabled,
    staleTime: 5 * 60_000,
    retry: 1,
  });
}

export function usePlaylistTracksQuery(browseId: string | null) {
  return useQuery({
    queryKey: ['playlist-tracks', browseId],
    queryFn: () => getPlaylistTracks(browseId!),
    enabled: Boolean(browseId && browseId.trim().length > 0),
    staleTime: 5 * 60_000,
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

const APPLE_STALE_MS = 24 * 60 * 60 * 1000;

export function useAppleArtistArtQuery(artistName: string | null | undefined, enabled: boolean) {
  return useQuery({
    queryKey: ['apple-artist-art', artistName?.trim().toLowerCase() ?? ''],
    queryFn: () => getAppleArtistArt(artistName as string),
    enabled: enabled && Boolean(artistName?.trim()),
    staleTime: APPLE_STALE_MS,
    gcTime: APPLE_STALE_MS,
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
    staleTime: APPLE_STALE_MS,
    gcTime: APPLE_STALE_MS,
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
</file>

<file path="ui/src/App.tsx">
import { useEffect, useRef } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AlertCircle, X } from 'lucide-react';
import { AddonManagerModal } from '@/components/AddonManagerModal';
import { AlbumView } from '@/components/AlbumView';
import { ArtistView } from '@/components/ArtistView';
import { BrowseCategoryView } from '@/components/BrowseCategoryView';
import { HomeView } from '@/components/HomeView';
import { LibraryView } from '@/components/LibraryView';
import { NewView } from '@/components/NewView';
import { NowPlayingView } from '@/components/NowPlayingView';
import { PlayerBar } from '@/components/PlayerBar';
import { PlaylistView } from '@/components/PlaylistView';
import { ListenTogetherModal } from '@/components/ListenTogetherModal';
import { ReplayModal } from '@/components/ReplayModal';
import { RightSidePanel } from '@/components/RightSidePanel';
import { SearchView } from '@/components/SearchView';
import { SettingsView } from '@/components/SettingsView';
import { Sidebar } from '@/components/Sidebar';
import { StatsForNerdsPopover } from '@/components/StatsForNerdsPopover';
import { TitleBar } from '@/components/TitleBar';
import { useUpdaterStore } from '@/stores/useUpdaterStore';
import { TopSearchBar } from '@/components/TopSearchBar';
import {
  useAppInfoQuery,
  useSetUiZoomLevelMutation,
  useUiContentPreferencesQuery,
} from '@/hooks/useMusicQueries';
import {
  DEFAULT_UI_CONTENT_PREFERENCES,
  VALID_UI_ZOOM_LEVELS,
  isTauriRuntime,
  listenAudioFormatChanged,
  listenDiscordRpcStatusChanged,
  listenPaletteChanged,
  listenPlaybackNotice,
  listenPlaybackState,
  listenProgress,
  listenQueueChanged,
  listenSpotifyAuthChanged,
  listenTrackChanged,
  listenVolumeChanged,
  listenYouTubeAuthChanged,
} from '@/lib/tauri';
import { applyThemeToDocument, usePlayerStore, type NavSection } from '@/stores/usePlayerStore';

function isLibraryNav(section: NavSection): boolean {
  return (
    section === 'library-recent' ||
    section === 'library-artists' ||
    section === 'library-albums' ||
    section === 'library-songs' ||
    section === 'library-local' ||
    section === 'library-made-for-you' ||
    section === 'library-playlists' ||
    section === 'library-spotify' ||
    section === 'playlist-favorites'
  );
}

export function App() {
  const activeSection = usePlayerStore((s) => s.activeSection);
  const detailStack = usePlayerStore((s) => s.detailStack);
  const currentDetail = detailStack[detailStack.length - 1] ?? null;
  const theme = usePlayerStore((s) => s.theme);
  const playbackError = usePlayerStore((s) => s.playbackError);
  const clearPlaybackError = usePlayerStore((s) => s.clearPlaybackError);
  const mainRef = useRef<HTMLElement>(null);
  const queryClient = useQueryClient();

  const { data: appInfo } = useAppInfoQuery();
  const { data: uiPrefs } = useUiContentPreferencesQuery();
  const setZoomMutation = useSetUiZoomLevelMutation();
  const zoomRef = useRef<number>(DEFAULT_UI_CONTENT_PREFERENCES.uiZoomPercent);

  // Silent update check shortly after launch (offline / rate-limit errors are ignored)
  useEffect(() => {
    const timer = window.setTimeout(() => {
      void useUpdaterStore.getState().check(true);
    }, 4000);
    return () => window.clearTimeout(timer);
  }, []);
  const setZoomMutateRef = useRef(setZoomMutation.mutate);

  useEffect(() => {
    zoomRef.current = uiPrefs?.uiZoomPercent ?? DEFAULT_UI_CONTENT_PREFERENCES.uiZoomPercent;
  }, [uiPrefs?.uiZoomPercent]);

  useEffect(() => {
    document.documentElement.lang = uiPrefs?.appLanguage === 'id' ? 'id' : 'en';
  }, [uiPrefs?.appLanguage]);

  useEffect(() => {
    setZoomMutateRef.current = setZoomMutation.mutate;
  }, [setZoomMutation.mutate]);

  // Scroll content area to top when switching sections or opening detail pages
  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0, behavior: 'instant' as ScrollBehavior });
  }, [activeSection, currentDetail?.kind, currentDetail?.browseId]);

  // Apply theme & listen to system theme changes
  useEffect(() => {
    applyThemeToDocument(theme);
    if (theme !== 'system') return;
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => applyThemeToDocument('system');
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, [theme]);

  // Reveal the native window once React has mounted.
  // Calls the Rust `reveal_main_window` command directly so maximize/show/DWM dark styling run atomically.
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;

    const timer = window.setTimeout(() => {
      if (cancelled) return;
      void (async () => {
        try {
          await invoke('reveal_main_window');
          return;
        } catch (err) {
          console.warn('[BitChord] reveal_main_window IPC failed, falling back to window API:', err);
        }
        const win = getCurrentWindow();
        try {
          if (!(await win.isMaximized())) {
            await win.maximize();
          }
          await win.show();
          await win.setFocus();
        } catch (err) {
          console.warn('[BitChord] fallback window reveal failed:', err);
        }
      })();
    }, 32);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, []);

  // Hydrate state + subscribe to all Tauri EngineEvent channels
  useEffect(() => {
    const store = usePlayerStore.getState();
    store.hydrate();

    const cleanups: Array<() => void> = [];
    let cancelled = false;

    Promise.all([
      listenPlaybackState((next) => usePlayerStore.getState().applyStateChanged(next)),
      listenTrackChanged((track) => usePlayerStore.getState().applyTrackChanged(track)),
      listenProgress(({ positionMs, durationMs }) =>
        usePlayerStore.getState().applyProgress(positionMs, durationMs),
      ),
      listenVolumeChanged(({ volume, muted }) =>
        usePlayerStore.getState().applyVolumeChanged(volume, muted),
      ),
      listenAudioFormatChanged((fmt) => usePlayerStore.getState().applyAudioFormatChanged(fmt)),
      listenPaletteChanged((pal) => usePlayerStore.getState().applyPaletteChanged(pal)),
      listenQueueChanged((q) => usePlayerStore.getState().applyQueueChanged(q)),
      listenPlaybackNotice((notice) => usePlayerStore.getState().applyPlaybackNotice(notice)),
      listenYouTubeAuthChanged((status) => {
        queryClient.setQueryData(['youtube-auth'], status);
        queryClient.invalidateQueries({ queryKey: ['youtube-accounts'] });
        queryClient.invalidateQueries({ queryKey: ['home-feed'] });
        queryClient.invalidateQueries({ queryKey: ['user-playlists'] });
        queryClient.invalidateQueries({ queryKey: ['liked-songs'] });
        queryClient.invalidateQueries({ queryKey: ['library-albums'] });
        queryClient.invalidateQueries({ queryKey: ['library-artists'] });
        queryClient.invalidateQueries({ queryKey: ['playlist-tracks'] });
      }),
      listenSpotifyAuthChanged((status) => {
        queryClient.setQueryData(['spotify-auth'], status);
        queryClient.invalidateQueries({ queryKey: ['spotify-playlists'] });
        queryClient.invalidateQueries({ queryKey: ['local-playlists'] });
      }),
      listenDiscordRpcStatusChanged((status) => {
        queryClient.setQueryData(['discord-rpc-status'], status);
      }),
    ]).then((unlisteners) => {
      if (cancelled) {
        unlisteners.forEach((fn) => fn());
      } else {
        cleanups.push(...unlisteners);
      }
    });

    return () => {
      cancelled = true;
      cleanups.forEach((fn) => fn());
    };
  }, [queryClient]);

  // Desktop keyboard shortcuts (Zoom Ctrl+/-/0, Space, Ctrl+Arrows, Ctrl+F / '/', Alt+Left, Escape)
  useEffect(() => {
    const stepZoom = (delta: -1 | 1) => {
      const current = zoomRef.current;
      const idx = VALID_UI_ZOOM_LEVELS.findIndex((lvl) => lvl === current);
      const safeIdx =
        idx >= 0
          ? idx
          : VALID_UI_ZOOM_LEVELS.reduce(
              (bestIdx, lvl, i) =>
                Math.abs(lvl - current) < Math.abs(VALID_UI_ZOOM_LEVELS[bestIdx] - current)
                  ? i
                  : bestIdx,
              3,
            );
      const nextIdx = Math.min(VALID_UI_ZOOM_LEVELS.length - 1, Math.max(0, safeIdx + delta));
      const nextZoom = VALID_UI_ZOOM_LEVELS[nextIdx];
      if (nextZoom !== current) {
        zoomRef.current = nextZoom;
        setZoomMutateRef.current(nextZoom);
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      // Intercept Ctrl + '=', '+', '-', '0' globally to prevent unsynchronized native browser zoom
      if ((e.ctrlKey || e.metaKey) && !e.altKey) {
        if (e.key === '=' || e.key === '+' || e.code === 'NumpadAdd') {
          e.preventDefault();
          stepZoom(1);
          return;
        }
        if (e.key === '-' || e.key === '_' || e.code === 'NumpadSubtract') {
          e.preventDefault();
          stepZoom(-1);
          return;
        }
        if (e.key === '0' || e.code === 'Numpad0') {
          e.preventDefault();
          if (zoomRef.current !== 100) {
            zoomRef.current = 100;
            setZoomMutateRef.current(100);
          }
          return;
        }
      }

      const target = e.target as HTMLElement | null;
      const inInput =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        target?.isContentEditable;

      const store = usePlayerStore.getState();

      if (e.key === 'Escape') {
        if (store.statsOpen) {
          store.setStatsOpen(false);
        } else if (store.listenTogetherModalOpen) {
          store.setListenTogetherModalOpen(false);
        } else if (store.replayModalOpen) {
          store.setReplayModalOpen(false);
        } else if (store.addonModalOpen) {
          store.setAddonModalOpen(false);
        } else if (store.nowPlayingOpen) {
          store.setNowPlayingOpen(false);
        } else if (store.sidePanel) {
          store.setSidePanel(null);
        } else if (store.detailStack.length > 0) {
          store.goBackDetail();
        }
        return;
      }

      if (e.altKey && e.key === 'ArrowLeft' && store.detailStack.length > 0) {
        e.preventDefault();
        store.goBackDetail();
        return;
      }

      if ((e.ctrlKey && e.key.toLowerCase() === 'f') || (!inInput && e.key === '/')) {
        e.preventDefault();
        store.setNowPlayingOpen(false);
        window.dispatchEvent(new Event('bitchord:focus-search'));
        return;
      }

      if (inInput) return;

      if (e.code === 'Space') {
        e.preventDefault();
        store.togglePlayPause();
        return;
      }

      if (e.ctrlKey && e.key === 'ArrowRight') {
        e.preventDefault();
        store.nextTrack();
      } else if (e.ctrlKey && e.key === 'ArrowLeft') {
        e.preventDefault();
        store.previousTrack();
      } else if (e.ctrlKey && e.key === 'ArrowUp') {
        e.preventDefault();
        store.changeVolume(Math.min(1, store.volume + 0.05));
      } else if (e.ctrlKey && e.key === 'ArrowDown') {
        e.preventDefault();
        store.changeVolume(Math.max(0, store.volume - 0.05));
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  return (
    <div className="flex h-full w-full flex-col bg-[var(--pageBG)] text-[var(--systemPrimary)]">
      {/* Preserved Custom Windows 11 TitleBar (36px) */}
      <TitleBar />

      {/* Main Frame matching upstream AppShell.tsx: glass Sidebar + full-bleed scrolling page + RightSidePanel + Floating PlayerBar */}
      <div className="relative min-h-0 flex-1 overflow-hidden bg-[var(--pageBG)]">
        <Sidebar addonCount={appInfo?.installedAddons ?? 0} />

        <main
          ref={mainRef}
          id="scrollable-page"
          className="absolute inset-0 overflow-x-hidden overflow-y-auto overscroll-contain pl-[var(--web-navigation-width)]"
        >
          {/* Permanent Global Top Search Bar with frosted-glass autocomplete dropdown */}
          <TopSearchBar />

          <div className="min-h-full pb-[calc(var(--player-pill-height)+var(--player-bottom-offset)+44px)]">
            {playbackError && (
              <div className="mx-[var(--body-gutter)] mt-3 mb-2 flex items-center justify-between rounded-[10px] border border-[var(--systemRed)]/35 bg-[var(--systemRed)]/10 px-4 py-2.5 type-body">
                <div className="flex items-center gap-2">
                  <AlertCircle className="h-4 w-4 shrink-0 text-[var(--systemRed)]" />
                  <span>{playbackError}</span>
                </div>
                <button
                  type="button"
                  onClick={clearPlaybackError}
                  aria-label="Dismiss error"
                  className="rounded p-1 hover:bg-white/10"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            )}

            {currentDetail ? (
              currentDetail.kind === 'album' ? (
                <AlbumView
                  key={`album-${currentDetail.browseId}`}
                  browseId={currentDetail.browseId}
                  initialTitle={currentDetail.title}
                  initialThumbnail={currentDetail.thumbnailUrl}
                />
              ) : currentDetail.kind === 'artist' ? (
                <ArtistView
                  key={`artist-${currentDetail.browseId}`}
                  browseId={currentDetail.browseId}
                  initialName={currentDetail.name}
                  initialThumbnail={currentDetail.thumbnailUrl}
                />
              ) : currentDetail.kind === 'playlist' ? (
                <PlaylistView
                  key={`playlist-${currentDetail.browseId}`}
                  browseId={currentDetail.browseId}
                  initialTitle={currentDetail.title}
                  initialThumbnail={currentDetail.thumbnailUrl}
                />
              ) : (
                <BrowseCategoryView
                  key={`browse-${currentDetail.browseId}-${currentDetail.params ?? ''}`}
                  browseId={currentDetail.browseId}
                  params={currentDetail.params}
                  initialTitle={currentDetail.title}
                />
              )
            ) : (
              <>
                {activeSection === 'home' && <HomeView />}
                {activeSection === 'new' && <NewView />}
                {activeSection === 'search' && <SearchView />}
                {isLibraryNav(activeSection) && <LibraryView section={activeSection} />}
                {activeSection === 'settings' && <SettingsView />}
              </>
            )}
          </div>
        </main>

        <RightSidePanel />
        <PlayerBar />
      </div>

      {/* Preserved Full-Screen Now Playing, Add-on Manager Modal, Replay Modal, and Stats for Nerds Popover */}
      <NowPlayingView />
      <AddonManagerModal />
      <ReplayModal />
      <ListenTogetherModal />
      <StatsForNerdsPopover />
    </div>
  );
}
</file>

<file path="ui/src/lib/tauri.ts">
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export interface IpcError {
  code: string;
  message: string;
}

export interface AppInfo {
  name: string;
  coreVersion: string;
  innertubeClientVersion: string;
  installedAddons: number;
}

export interface ArtistRef {
  name: string;
  browseId: string | null;
}

export type QueueTier = 'USER_QUEUE' | 'CONTEXT' | 'AUTOPLAY';
export type RepeatMode = 'off' | 'all' | 'one';
export type SearchFilter = 'all' | 'songs' | 'albums' | 'artists' | 'playlists' | 'library';

export interface MoodCategory {
  title: string;
  color: string;
  browseId: string;
  params: string | null;
  thumbnailUrl?: string | null;
}

export interface MoodCategoryGroup {
  title: string;
  items: MoodCategory[];
}

export interface Track {
  videoId: string;
  title: string;
  artist: string;
  artists: ArtistRef[];
  albumId: string | null;
  albumName: string | null;
  durationMs: number | null;
  thumbnailUrl: string | null;
  isVideo: boolean;
  isExplicit: boolean | null;
  queueTier: QueueTier;
  queueEntryId: string | null;
  playbackSource: string | null;
}

export interface QueueTimeline {
  tracks: Track[];
  currentIndex: number | null;
  repeatMode: RepeatMode;
  shuffleEnabled: boolean;
  autoplayEnabled: boolean;
  playingFrom: string | null;
}

export type CatalogItemKind = 'song' | 'album' | 'artist' | 'playlist';

export interface CatalogItem {
  kind: CatalogItemKind;
  id: string;
  title: string;
  subtitle: string;
  artists: ArtistRef[];
  albumId: string | null;
  albumName: string | null;
  thumbnailUrl: string | null;
  durationMs: number | null;
  isExplicit: boolean;
  isVideo?: boolean;
}

export interface CatalogShelf {
  title: string;
  layout: string;
  items: CatalogItem[];
}

export interface AlbumDetail {
  id: string;
  title: string;
  subtitle: string;
  meta: string;
  description: string | null;
  thumbnailUrl: string | null;
  artists: ArtistRef[];
  isExplicit: boolean;
  tracks: Track[];
  moreShelves: CatalogShelf[];
}

export interface ArtistDetail {
  id: string;
  name: string;
  description: string | null;
  heroImage: string | null;
  audience: string | null;
  topSongs: Track[];
  shelves: CatalogShelf[];
}

export interface SearchCatalogResult {
  tracks: Track[];
  albums: CatalogItem[];
  artists: CatalogItem[];
  playlists?: CatalogItem[];
}

export interface SearchSuggestionQuery {
  text: string;
  typed: string;
  rest: string;
}

export interface SearchSuggestions {
  queries: SearchSuggestionQuery[];
  items: CatalogItem[];
}

export interface BrowseCategoryPage {
  title: string;
  shelves: CatalogShelf[];
  tracks: Track[];
}

export interface HomeShelf {
  title: string;
  tracks: Track[];
  items?: CatalogItem[];
  layout?: string;
}

export interface HomeFeed {
  shelves: HomeShelf[];
  continuation: string | null;
}

export interface AudioFormatInfo {
  codec: string;
  sampleRateHz: number | null;
  bitDepth: number | null;
  bitrateKbps: number | null;
  channels: number | null;
  sourceName: string;
  isLossless: boolean;
  isHiRes: boolean;
}

export type PlaybackStatus = 'playing' | 'paused' | 'buffering' | 'stopped';

export interface PlaybackState {
  status: PlaybackStatus;
  currentTrack: Track | null;
  positionMs: number;
  durationMs: number;
  volume: number;
  muted: boolean;
  crossfadeSeconds: number;
  audioFormat: AudioFormatInfo | null;
}

export interface ProgressPayload {
  positionMs: number;
  durationMs: number;
}

export interface VolumePayload {
  volume: number;
  muted: boolean;
}

export interface PlayVideoIdResponse {
  track: Track;
  audioFormat: AudioFormatInfo;
}

export interface AudioOutputDevice {
  name: string;
  isDefault: boolean;
  sampleRateHz: number | null;
  channels: number | null;
}

export type LocalSourceKind = 'local' | 'smb' | 'webDav';

export interface LocalFolder {
  id: string;
  kind: LocalSourceKind;
  name: string;
  path: string;
  username: string | null;
  hasPassword: boolean;
  enabled: boolean;
  lastScannedAt: number | null;
  trackCount: number;
  createdAt: number;
  updatedAt: number;
}

export interface NetworkShareConfig {
  kind: LocalSourceKind;
  name?: string | null;
  path: string;
  username?: string | null;
  password?: string | null;
}

export interface LocalTrack {
  id: string;
  folderId: string;
  sourceKind: LocalSourceKind;
  filePath: string;
  title: string;
  artist: string;
  album: string | null;
  trackNumber: number | null;
  durationMs: number | null;
  codec: string | null;
  sampleRateHz: number | null;
  bitDepth: number | null;
  channels: number | null;
  bitrateKbps: number | null;
  fileSize: number | null;
  modifiedAt: number | null;
  artworkDataUrl: string | null;
  indexedAt: number;
}

export interface LocalLibrarySettings {
  filterNonMusicAudio: boolean;
}

export interface LocalScanSummary {
  foldersScanned: number;
  tracksIndexed: number;
  tracksFilteredOut: number;
  errors: string[];
}

export const VALID_UI_ZOOM_LEVELS = [70, 80, 90, 100, 110, 120, 130] as const;
export type UiZoomLevel = (typeof VALID_UI_ZOOM_LEVELS)[number];
export type AppLanguage = 'id' | 'en';

export interface UiContentPreferences {
  preferMusicOnly: boolean;
  hideRecents: boolean;
  hideVideosFromHome: boolean;
  hideTopPicks: boolean;
  hideMoods: boolean;
  uiZoomPercent: number;
  blurUnfocusedLyrics: boolean;
  appLanguage: AppLanguage;
  shareListeningActivity: boolean;
  appleArtistArt: boolean;
  appleAnimatedArtwork: boolean;
}

export const DEFAULT_UI_CONTENT_PREFERENCES: UiContentPreferences = {
  preferMusicOnly: true,
  hideRecents: false,
  hideVideosFromHome: false,
  hideTopPicks: false,
  hideMoods: false,
  uiZoomPercent: 100,
  blurUnfocusedLyrics: true,
  appLanguage: 'en',
  shareListeningActivity: true,
  appleArtistArt: true,
  appleAnimatedArtwork: true,
};

/* Apple Music public metadata (editorial artist art + animated artwork) */

export interface AppleArtistArt {
  artistName: string;
  appleUrl?: string | null;
  photoUrl?: string | null;
  logoUrl?: string | null;
  accentColor?: string | null;
}

export interface AppleAlbumArtwork {
  albumTitle: string;
  artistName: string;
  appleUrl?: string | null;
  /** MP4 or HLS (.m3u8) motion cover. */
  animatedVideoUrl?: string | null;
  posterUrl?: string | null;
  accentColor?: string | null;
}

/* Listen Together */

export type ListenTogetherState =
  | { status: 'disconnected'; error?: string | null }
  | { status: 'connecting' }
  | { status: 'hosting'; roomCode: string; participants: number }
  | { status: 'joined'; roomCode: string; hostName: string; participants: number };

export interface ListenTogetherRelayConfig {
  customUrl: string | null;
  effectiveUrl: string;
}

export const CANONICAL_LYRICS_SOURCE_IDS = [
  'LRC_RED',
  'BINI_LYRICS',
  'BETTER_LYRICS',
  'BETTER_LYRICS_PORTATO',
  'LYRICS_PLUS',
  'UNISON',
  'YOUTUBE_TRANSCRIPT',
  'YOUTUBE_MUSIC',
  'KUGOU',
  'LRCLIB',
  'GENIUS',
] as const;

export type LyricsSourceId = (typeof CANONICAL_LYRICS_SOURCE_IDS)[number];

export interface LyricsSourceConfig {
  id: LyricsSourceId;
  enabled: boolean;
}

export interface LyricsSourcesConfig {
  sources: LyricsSourceConfig[];
}

export const DEFAULT_LYRICS_SOURCES_CONFIG: LyricsSourcesConfig = {
  sources: CANONICAL_LYRICS_SOURCE_IDS.map((id) => ({ id, enabled: true })),
};

export function localSourceLabel(kind: LocalSourceKind): string {
  switch (kind) {
    case 'smb':
      return 'SMB Network';
    case 'webDav':
      return 'WebDAV';
    default:
      return 'Local Music';
  }
}

export function localTrackToTrack(t: LocalTrack): Track {
  return {
    videoId: t.id,
    title: t.title,
    artist: t.artist,
    artists: [{ name: t.artist, browseId: null }],
    albumId: null,
    albumName: t.album,
    durationMs: t.durationMs,
    thumbnailUrl: t.artworkDataUrl,
    isVideo: false,
    isExplicit: null,
    queueTier: 'CONTEXT',
    queueEntryId: null,
    playbackSource: localSourceLabel(t.sourceKind),
  };
}

export type EqPreset = 'flat' | 'bassBoost' | 'vocal' | 'treble' | 'custom';

export const EQ_BAND_LABELS = ['60Hz', '150Hz', '400Hz', '1kHz', '2.4kHz', '6kHz', '15kHz'] as const;

export const EQ_PRESET_GAINS: Record<Exclude<EqPreset, 'custom'>, number[]> = {
  flat: [0, 0, 0, 0, 0, 0, 0],
  bassBoost: [6, 4.5, 2, 0, -0.5, 0.5, 1],
  vocal: [-2, -1, 2, 4, 3.5, 1.5, -1],
  treble: [-1, -0.5, 0, 1, 3, 5, 6],
};

export interface DspSettings {
  crossfadeSeconds: number;
  loudnessNormalizationEnabled: boolean;
  skipSilenceEnabled: boolean;
  balance: number;
  eqEnabled: boolean;
  eqPreset: EqPreset;
  eqBandsDb: number[];
  outputDeviceName: string | null;
}

export const DEFAULT_DSP_SETTINGS: DspSettings = {
  crossfadeSeconds: 0,
  loudnessNormalizationEnabled: false,
  skipSilenceEnabled: false,
  balance: 0,
  eqEnabled: false,
  eqPreset: 'flat',
  eqBandsDb: [0, 0, 0, 0, 0, 0, 0],
  outputDeviceName: null,
};

export const DEFAULT_DISCORD_CLIENT_ID = '1543679166967193620';

export interface DiscordRpcSettings {
  enabled: boolean;
  showLosslessBadge: boolean;
  clearOnPause: boolean;
  clientId: string | null;
}

export type DiscordRpcStatus = 'connected' | 'disconnected' | 'disabled';

export interface ReplayArtistStat {
  artist: string;
  playCount: number;
  minutesListened: number;
  totalDurationMs: number;
  thumbnailUrl: string | null;
}

export interface ReplaySongStat {
  videoId: string;
  title: string;
  artist: string;
  album: string | null;
  thumbnailUrl: string | null;
  playCount: number;
  minutesListened: number;
  totalDurationMs: number;
}

export interface ReplayAlbumStat {
  album: string;
  artist: string;
  thumbnailUrl: string | null;
  playCount: number;
  minutesListened: number;
  totalDurationMs: number;
}

export interface ReplayStats {
  year: number;
  isDecemberSeason: boolean;
  hasHistory: boolean;
  totalPlays: number;
  totalMinutesListened: number;
  totalDurationMs: number;
  topArtists: ReplayArtistStat[];
  topSongs: ReplaySongStat[];
  topAlbums: ReplayAlbumStat[];
}

export interface BackupImportSummary {
  playbackHistoryCount: number;
  playlistsCount: number;
  playlistTracksCount: number;
  addonsCount: number;
  appSettingsCount: number;
}

export interface AddonCapabilityFlags {
  allowDownloads: boolean;
  checkValidLossless: boolean;
  bitchordAuth: boolean;
}

export interface AddonQualityOption {
  value?: string | number | boolean | null;
  label?: string | number | boolean | null;
}

export interface AddonConfig {
  id: string;
  name: string;
  baseUrl: string;
  version: string;
  description: string;
  enabled: boolean;
  priority: number;
  capabilities: AddonCapabilityFlags;
  qualityOptionsJson: string;
  pickedQuality: string | null;
}

export type AddonResolutionMode = 'beforePlay' | 'manualOnDemand' | 'disabled';

export interface LyricSyllable {
  text: string;
  startMs: number;
  endMs: number;
}

export interface LyricLine {
  text: string;
  startMs: number | null;
  endMs: number | null;
  syllables: LyricSyllable[];
  isBacking: boolean;
  agent: string | null;
}

export type LyricSyncType = 'wordSynced' | 'lineSynced' | 'plain';

export interface LyricDocument {
  provider: string;
  syncType: LyricSyncType;
  lines: LyricLine[];
  rawTtml: string | null;
}

export interface FetchLyricsRequest {
  title: string;
  artist: string;
  album?: string | null;
  durationMs?: number | null;
  videoId?: string | null;
  isrc?: string | null;
}

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface BackdropTrio {
  deep: RgbColor;
  prim: RgbColor;
  acc: RgbColor;
}

export interface PaletteColors {
  colors: RgbColor[];
  hexColors: string[];
  backdrop: BackdropTrio;
}

export interface YouTubeAuthStatus {
  signedIn: boolean;
  accountId: string | null;
  displayName: string | null;
  email: string | null;
  avatarUrl: string | null;
  authUser: string;
}

export interface YouTubeAccountSummary {
  accountId: string;
  displayName: string | null;
  email: string | null;
  avatarUrl: string | null;
  authUser: string;
  isActive: boolean;
  updatedAt: number;
}

export interface SpotifyAuthStatus {
  signedIn: boolean;
  accountId: string | null;
  displayName: string | null;
  email: string | null;
  avatarUrl: string | null;
}

export interface SpotifyPlaylist {
  id: string;
  remoteBrowseId: string;
  name: string;
  description: string;
  owner: string | null;
  imageUrl: string | null;
  trackCount: number | null;
  isLikedSongs: boolean;
  syncedLocalPlaylistId: string | null;
  syncedTrackCount: number | null;
  lastSyncedAt: number | null;
}

export interface SpotifySyncProgress {
  spotifyPlaylistId: string;
  title: string;
  completed: number;
  total: number;
  matched: number;
}

export interface SpotifySyncSummary {
  playlistId: string;
  remoteBrowseId: string;
  title: string;
  thumbnailUrl: string | null;
  totalTracks: number;
  matchedTracks: number;
  unmatchedTracks: number;
}

export interface LocalPlaylist {
  id: string;
  title: string;
  description: string;
  remoteBrowseId: string | null;
  thumbnailUrl: string | null;
  trackCount: number;
  createdAt: number;
  updatedAt: number;
}

export const FALLBACK_BACKDROP: BackdropTrio = {
  deep: { r: 0x12, g: 0x12, b: 0x16 },
  prim: { r: 0x29, g: 0x29, b: 0x30 },
  acc: { r: 0x47, g: 0x47, b: 0x54 },
};

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function formatAudioBadge(format: AudioFormatInfo | null): string {
  if (!format) return 'Ready';
  if (format.isLossless) {
    if (format.bitDepth && format.sampleRateHz) {
      const khz = (format.sampleRateHz / 1000).toFixed(1).replace(/\.0$/, '');
      return `${format.codec.toUpperCase()} ${format.bitDepth}-bit/${khz}kHz`;
    }
    return format.isHiRes ? `Hi-Res ${format.codec.toUpperCase()}` : `${format.codec.toUpperCase()} Lossless`;
  }
  if (format.codec.toLowerCase() === 'opus') {
    if (format.sampleRateHz) {
      const khz = (format.sampleRateHz / 1000).toFixed(1).replace(/\.0$/, '');
      return `Opus • ${khz} kHz`;
    }
    return 'Opus';
  }
  if (format.bitrateKbps) {
    return `${format.codec.toUpperCase()} ${format.bitrateKbps}kbps`;
  }
  return format.codec.toUpperCase();
}

export function formatTimeMs(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms) || ms < 0) return '0:00';
  const totalSecs = Math.floor(ms / 1000);
  const mins = Math.floor(totalSecs / 60);
  const secs = totalSecs % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
}

export function parseAddonQualityOptions(json: string): Array<{ value: string; label: string }> {
  try {
    const parsed = JSON.parse(json) as AddonQualityOption[];
    if (!Array.isArray(parsed)) return [];
    return parsed
      .map((opt) => {
        const value = opt.value != null ? String(opt.value) : '';
        const label = opt.label != null ? String(opt.label) : value;
        return { value, label };
      })
      .filter((o) => o.value.length > 0);
  } catch {
    return [];
  }
}

export function extractErrorMessage(err: unknown): string {
  if (typeof err === 'string') return err;
  if (err && typeof err === 'object') {
    const e = err as Partial<IpcError> & { message?: string };
    if (e.code && e.message) return `${e.code}: ${e.message}`;
    if (e.message) return e.message;
  }
  return 'Unexpected error occurred';
}

/* ── IPC Commands ─────────────────────────────────────────────────────────── */

export async function getAppInfo(): Promise<AppInfo> {
  if (!isTauriRuntime()) {
    return {
      name: 'BitChord (Browser Preview)',
      coreVersion: '0.1.0',
      innertubeClientVersion: '1.20250101.01.00',
      installedAddons: 0,
    };
  }
  return invoke<AppInfo>('get_app_info');
}

export async function getHomeFeed(): Promise<HomeFeed> {
  if (!isTauriRuntime()) {
    return { shelves: [], continuation: null };
  }
  return invoke<HomeFeed>('get_home_feed');
}

export async function getHomeFeedContinuation(continuation: string): Promise<HomeFeed> {
  if (!isTauriRuntime() || !continuation.trim()) {
    return { shelves: [], continuation: null };
  }
  return invoke<HomeFeed>('get_home_feed_continuation', { continuation });
}

export async function getMoodsAndGenres(): Promise<MoodCategoryGroup[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return invoke<MoodCategoryGroup[]>('get_moods_and_genres');
}

export async function getExploreFeed(): Promise<CatalogShelf[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return invoke<CatalogShelf[]>('get_explore_feed');
}

export async function getBrowseCategory(
  browseId: string,
  params?: string | null,
  title?: string | null,
): Promise<BrowseCategoryPage> {
  if (!isTauriRuntime()) {
    return { title: title ?? 'Browse', shelves: [], tracks: [] };
  }
  return invoke<BrowseCategoryPage>('get_browse_category', {
    browseId,
    params: params ?? null,
    title: title ?? null,
  });
}

export async function getSearchSuggestions(query: string): Promise<SearchSuggestions> {
  if (!isTauriRuntime() || !query.trim()) {
    return { queries: [], items: [] };
  }
  return invoke<SearchSuggestions>('get_search_suggestions', { query });
}

export async function searchTracks(query: string, filter: SearchFilter = 'songs'): Promise<Track[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return invoke<Track[]>('search_tracks', { query, filter });
}

export async function searchCatalog(
  query: string,
  filter: SearchFilter = 'all',
): Promise<SearchCatalogResult> {
  if (!isTauriRuntime()) {
    return { tracks: [], albums: [], artists: [], playlists: [] };
  }
  return invoke<SearchCatalogResult>('search_catalog', { query, filter });
}

export async function getAlbumDetail(browseId: string): Promise<AlbumDetail> {
  if (!isTauriRuntime()) {
    return {
      id: browseId,
      title: 'Album Preview',
      subtitle: 'Album',
      meta: '',
      description: null,
      thumbnailUrl: null,
      artists: [],
      isExplicit: false,
      tracks: [],
      moreShelves: [],
    };
  }
  return invoke<AlbumDetail>('get_album_detail', { browseId });
}

export async function getArtistDetail(browseId: string): Promise<ArtistDetail> {
  if (!isTauriRuntime()) {
    return {
      id: browseId,
      name: 'Artist Preview',
      description: null,
      heroImage: null,
      audience: null,
      topSongs: [],
      shelves: [],
    };
  }
  return invoke<ArtistDetail>('get_artist_detail', { browseId });
}

export async function playContext(
  tracks: Track[],
  startIndex: number,
  shuffle = false,
  sourceTitle?: string,
  outputSupportsLossless = true,
): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) {
    return {
      codec: 'FLAC',
      sampleRateHz: 96000,
      bitDepth: 24,
      bitrateKbps: 2800,
      channels: 2,
      sourceName: 'Browser Preview',
      isLossless: true,
      isHiRes: true,
    };
  }
  return invoke<AudioFormatInfo | null>('play_context', {
    tracks,
    startIndex,
    shuffle,
    sourceTitle: sourceTitle ?? null,
    outputSupportsLossless,
  });
}

export async function getPlaybackState(): Promise<PlaybackState> {
  if (!isTauriRuntime()) {
    return {
      status: 'stopped',
      currentTrack: null,
      positionMs: 0,
      durationMs: 0,
      volume: 1,
      muted: false,
      crossfadeSeconds: 0,
      audioFormat: null,
    };
  }
  return invoke<PlaybackState>('get_playback_state');
}

export async function playTrack(track: Track, outputSupportsLossless = true): Promise<AudioFormatInfo> {
  if (!isTauriRuntime()) {
    return {
      codec: 'FLAC',
      sampleRateHz: 96000,
      bitDepth: 24,
      bitrateKbps: 2800,
      channels: 2,
      sourceName: 'Browser Preview',
      isLossless: true,
      isHiRes: true,
    };
  }
  return invoke<AudioFormatInfo>('play_track', { track, outputSupportsLossless });
}

export async function playVideoId(videoId: string): Promise<PlayVideoIdResponse> {
  return invoke<PlayVideoIdResponse>('play_video_id', { videoId });
}

export async function togglePlayback(): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('toggle_playback');
}

export async function seekTo(positionMs: number): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('seek_to', { positionMs: Math.max(0, Math.round(positionMs)) });
}

export async function setVolume(volume: number): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('set_volume', { volume: Math.min(1, Math.max(0, volume)) });
}

export async function setMuted(muted: boolean): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('set_muted', { muted });
}

export async function setCrossfadeSeconds(seconds: number): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('set_crossfade_seconds', { seconds: Math.min(12, Math.max(0, seconds)) });
}

export async function getQueue(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) {
    return {
      tracks: [],
      currentIndex: null,
      repeatMode: 'off',
      shuffleEnabled: false,
      autoplayEnabled: true,
      playingFrom: null,
    };
  }
  return invoke<QueueTimeline>('get_queue');
}

export async function enqueueNext(track: Track): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('enqueue_next', { track });
}

export async function enqueueEnd(track: Track): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('enqueue_end', { track });
}

export async function removeQueueItem(queueEntryId: string): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('remove_queue_item', { queueEntryId });
}

export async function clearUserQueue(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('clear_user_queue');
}

export async function setRepeatMode(mode: RepeatMode): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('set_repeat_mode', { mode });
}

let previewShuffleEnabled = false;

export async function toggleShuffle(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) {
    const q = await getQueue();
    previewShuffleEnabled = !previewShuffleEnabled;
    return { ...q, shuffleEnabled: previewShuffleEnabled };
  }
  return invoke<QueueTimeline>('toggle_shuffle');
}

export async function setAutoplayEnabled(enabled: boolean): Promise<QueueTimeline> {
  if (!isTauriRuntime()) {
    const q = await getQueue();
    return { ...q, autoplayEnabled: enabled };
  }
  return invoke<QueueTimeline>('set_autoplay_enabled', { enabled });
}

export async function refreshAutoplayQueue(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('refresh_autoplay_queue');
}

export async function playNextTrack(): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AudioFormatInfo | null>('play_next_track');
}

export async function playPreviousTrack(): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AudioFormatInfo | null>('play_previous_track');
}

export async function jumpToQueueIndex(index: number): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AudioFormatInfo | null>('jump_to_queue_index', { index });
}

export async function fetchLyrics(request: FetchLyricsRequest): Promise<LyricDocument | null> {
  if (!isTauriRuntime()) return null;
  return invoke<LyricDocument | null>('fetch_lyrics', { request });
}

export async function extractTrackPalette(artworkUrl: string): Promise<PaletteColors> {
  if (!isTauriRuntime()) {
    return {
      colors: [FALLBACK_BACKDROP.deep, FALLBACK_BACKDROP.prim, FALLBACK_BACKDROP.acc],
      hexColors: ['#121216', '#292930', '#474754'],
      backdrop: FALLBACK_BACKDROP,
    };
  }
  return invoke<PaletteColors>('extract_track_palette', { artworkUrl });
}

export async function listAddons(): Promise<AddonConfig[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AddonConfig[]>('list_addons');
}

export async function installAddon(manifestUrl: string): Promise<AddonConfig> {
  return invoke<AddonConfig>('install_addon', { manifestUrl });
}

export async function toggleAddon(addonId: string, enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return enabled;
  return invoke<boolean>('toggle_addon', { addonId, enabled });
}

export async function reorderAddons(orderedIds: string[]): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('reorder_addons', { orderedIds });
}

export async function removeAddon(addonId: string): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('remove_addon', { addonId });
}

export async function setAddonQuality(addonId: string, quality: string | null): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('set_addon_quality', { addonId, quality });
}

export async function getAddonResolutionMode(): Promise<AddonResolutionMode> {
  if (!isTauriRuntime()) return 'beforePlay';
  return invoke<AddonResolutionMode>('get_addon_resolution_mode');
}

export async function setAddonResolutionMode(
  mode: AddonResolutionMode,
): Promise<AddonResolutionMode> {
  if (!isTauriRuntime()) return mode;
  return invoke<AddonResolutionMode>('set_addon_resolution_mode', { mode });
}

export async function upgradeCurrentTrackToLossless(
  outputSupportsLossless = true,
): Promise<AudioFormatInfo> {
  if (!isTauriRuntime()) {
    return {
      codec: 'FLAC',
      sampleRateHz: 96000,
      bitDepth: 24,
      bitrateKbps: 2800,
      channels: 2,
      sourceName: 'Browser Preview',
      isLossless: true,
      isHiRes: true,
    };
  }
  return invoke<AudioFormatInfo>('upgrade_current_track_to_lossless', {
    outputSupportsLossless,
  });
}

export async function switchCurrentTrackToYoutube(): Promise<AudioFormatInfo> {
  if (!isTauriRuntime()) {
    return {
      codec: 'AAC',
      sampleRateHz: 44100,
      bitDepth: null,
      bitrateKbps: 130,
      channels: 2,
      sourceName: 'YouTube Music (Preview)',
      isLossless: false,
      isHiRes: false,
    };
  }
  return invoke<AudioFormatInfo>('switch_current_track_to_youtube');
}

export async function openYouTubeLogin(addAccount = false): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('open_youtube_login', { addAccount });
}

export async function getYouTubeAuthStatus(): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
      authUser: '0',
    };
  }
  return invoke<YouTubeAuthStatus>('get_youtube_auth_status');
}

export async function listYouTubeAccounts(): Promise<YouTubeAccountSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<YouTubeAccountSummary[]>('list_youtube_accounts');
}

export async function switchYouTubeAccount(accountId: string): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return getYouTubeAuthStatus();
  }
  return invoke<YouTubeAuthStatus>('switch_youtube_account', { accountId });
}

export async function removeYouTubeAccount(accountId: string): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return getYouTubeAuthStatus();
  }
  return invoke<YouTubeAuthStatus>('remove_youtube_account', { accountId });
}

export async function logoutYouTube(): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
      authUser: '0',
    };
  }
  return invoke<YouTubeAuthStatus>('logout_youtube');
}

export async function openSpotifyLogin(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('open_spotify_login');
}

export async function getSpotifyAuthStatus(): Promise<SpotifyAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
    };
  }
  return invoke<SpotifyAuthStatus>('get_spotify_auth_status');
}

export async function logoutSpotify(): Promise<SpotifyAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
    };
  }
  return invoke<SpotifyAuthStatus>('logout_spotify');
}

export async function listSpotifyPlaylists(): Promise<SpotifyPlaylist[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SpotifyPlaylist[]>('list_spotify_playlists');
}

export async function syncSpotifyPlaylist(params: {
  spotifyPlaylistId: string;
  title?: string | null;
  description?: string | null;
  thumbnailUrl?: string | null;
}): Promise<SpotifySyncSummary> {
  if (!isTauriRuntime()) {
    return {
      playlistId: `local:playlist:preview-${params.spotifyPlaylistId}`,
      remoteBrowseId:
        params.spotifyPlaylistId === 'liked'
          ? 'spotify:liked'
          : `spotify:playlist:${params.spotifyPlaylistId}`,
      title: params.title ?? 'Spotify Playlist',
      thumbnailUrl: params.thumbnailUrl ?? null,
      totalTracks: 0,
      matchedTracks: 0,
      unmatchedTracks: 0,
    };
  }
  return invoke<SpotifySyncSummary>('sync_spotify_playlist', {
    spotifyPlaylistId: params.spotifyPlaylistId,
    title: params.title ?? null,
    description: params.description ?? null,
    thumbnailUrl: params.thumbnailUrl ?? null,
  });
}

export async function listLocalPlaylists(): Promise<LocalPlaylist[]> {
  if (!isTauriRuntime()) return [];
  return invoke<LocalPlaylist[]>('list_local_playlists');
}

export async function createLocalPlaylist(params: {
  title: string;
  description?: string | null;
  initialTracks?: Track[];
}): Promise<LocalPlaylist> {
  if (!isTauriRuntime()) {
    const now = Math.floor(Date.now() / 1000);
    const tracks = params.initialTracks ?? [];
    return {
      id: `local:playlist:preview-${now}`,
      title: params.title.trim(),
      description: params.description?.trim() ?? '',
      remoteBrowseId: null,
      thumbnailUrl: tracks[0]?.thumbnailUrl ?? null,
      trackCount: tracks.length,
      createdAt: now,
      updatedAt: now,
    };
  }
  return invoke<LocalPlaylist>('create_local_playlist', {
    title: params.title,
    description: params.description ?? null,
    initialTracks: params.initialTracks ?? [],
  });
}

export async function addTrackToLocalPlaylist(
  playlistId: string,
  track: Track,
): Promise<LocalPlaylist> {
  if (!isTauriRuntime()) {
    const now = Math.floor(Date.now() / 1000);
    return {
      id: playlistId,
      title: 'Local Playlist',
      description: '',
      remoteBrowseId: null,
      thumbnailUrl: track.thumbnailUrl,
      trackCount: 1,
      createdAt: now,
      updatedAt: now,
    };
  }
  return invoke<LocalPlaylist>('add_track_to_local_playlist', { playlistId, track });
}

export async function deleteLocalPlaylist(playlistId: string): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('delete_local_playlist', { playlistId });
}

export async function addTrackToYouTubePlaylist(
  playlistId: string,
  videoId: string,
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('add_track_to_youtube_playlist', { playlistId, videoId });
}

export async function createYouTubePlaylist(params: {
  title: string;
  description?: string | null;
  privacyStatus?: string | null;
  videoIds?: string[];
}): Promise<string> {
  if (!isTauriRuntime()) {
    return `PLpreview_${Date.now()}`;
  }
  return invoke<string>('create_youtube_playlist', {
    title: params.title,
    description: params.description ?? null,
    privacyStatus: params.privacyStatus ?? null,
    videoIds: params.videoIds ?? [],
  });
}

export async function getUserPlaylists(): Promise<CatalogItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CatalogItem[]>('get_user_playlists');
}

export async function getLikedSongs(): Promise<Track[]> {
  if (!isTauriRuntime()) return [];
  return invoke<Track[]>('get_liked_songs');
}

export async function getLibraryAlbums(): Promise<CatalogItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CatalogItem[]>('get_library_albums');
}

export async function getLibraryArtists(): Promise<CatalogItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CatalogItem[]>('get_library_artists');
}

export async function getPlaylistTracks(browseId: string): Promise<Track[]> {
  if (!isTauriRuntime() || !browseId.trim()) return [];
  return invoke<Track[]>('get_playlist_tracks', { browseId });
}

export async function setTrackLiked(videoId: string, liked: boolean): Promise<void> {
  if (!isTauriRuntime() || !videoId.trim()) return;
  return invoke<void>('set_track_liked', { videoId, liked });
}

let previewDiscordSettings: DiscordRpcSettings = {
  enabled: true,
  showLosslessBadge: true,
  clearOnPause: true,
  clientId: null,
};

export async function getDiscordRpcSettings(): Promise<DiscordRpcSettings> {
  if (!isTauriRuntime()) return { ...previewDiscordSettings };
  return invoke<DiscordRpcSettings>('get_discord_rpc_settings');
}

export async function updateDiscordRpcSettings(
  settings: DiscordRpcSettings,
): Promise<DiscordRpcSettings> {
  if (!isTauriRuntime()) {
    const trimmed = settings.clientId?.trim() ?? '';
    previewDiscordSettings = {
      ...settings,
      clientId: trimmed && trimmed !== DEFAULT_DISCORD_CLIENT_ID ? trimmed : null,
    };
    return { ...previewDiscordSettings };
  }
  return invoke<DiscordRpcSettings>('update_discord_rpc_settings', { settings });
}

export async function getDiscordRpcStatus(): Promise<DiscordRpcStatus> {
  if (!isTauriRuntime()) {
    return previewDiscordSettings.enabled ? 'disconnected' : 'disabled';
  }
  return invoke<DiscordRpcStatus>('get_discord_rpc_status');
}

export async function getReplayStats(year?: number | null): Promise<ReplayStats> {
  if (!isTauriRuntime()) {
    const now = new Date();
    return {
      year: year ?? now.getFullYear(),
      isDecemberSeason: now.getMonth() === 11,
      hasHistory: false,
      totalPlays: 0,
      totalMinutesListened: 0,
      totalDurationMs: 0,
      topArtists: [],
      topSongs: [],
      topAlbums: [],
    };
  }
  return invoke<ReplayStats>('get_replay_stats', { year: year ?? null });
}

export async function exportBackupData(includeAddons = false): Promise<string> {
  if (!isTauriRuntime()) {
    return JSON.stringify(
      {
        version: 1,
        exportedAt: Math.floor(Date.now() / 1000),
        app: 'BitChord Desktop',
        playbackHistory: [],
        playlists: [],
        playlistTracks: [],
        addons: [],
        appSettings: [],
      },
      null,
      2,
    );
  }
  return invoke<string>('export_backup_data', { includeAddons });
}

export async function importBackupData(jsonStr: string): Promise<BackupImportSummary> {
  if (!isTauriRuntime()) {
    const parsed = JSON.parse(jsonStr) as {
      playbackHistory?: unknown[];
      playlists?: unknown[];
      playlistTracks?: unknown[];
      addons?: unknown[];
      appSettings?: unknown[];
    };
    return {
      playbackHistoryCount: parsed.playbackHistory?.length ?? 0,
      playlistsCount: parsed.playlists?.length ?? 0,
      playlistTracksCount: parsed.playlistTracks?.length ?? 0,
      addonsCount: parsed.addons?.length ?? 0,
      appSettingsCount: parsed.appSettings?.length ?? 0,
    };
  }
  return invoke<BackupImportSummary>('import_backup_data', { jsonStr });
}

let browserPreviewDspSettings: DspSettings = { ...DEFAULT_DSP_SETTINGS };

export async function listAudioOutputDevices(): Promise<AudioOutputDevice[]> {
  if (!isTauriRuntime()) {
    return [
      {
        name: 'Speakers (Realtek High Definition Audio)',
        isDefault: true,
        sampleRateHz: 48000,
        channels: 2,
      },
    ];
  }
  return invoke<AudioOutputDevice[]>('list_audio_output_devices');
}

export async function setAudioOutputDevice(deviceName: string | null): Promise<string | null> {
  if (!isTauriRuntime()) {
    browserPreviewDspSettings = {
      ...browserPreviewDspSettings,
      outputDeviceName: deviceName,
    };
    return deviceName;
  }
  return invoke<string | null>('set_audio_output_device', { deviceName });
}

export async function getDspSettings(): Promise<DspSettings> {
  if (!isTauriRuntime()) {
    return { ...browserPreviewDspSettings, eqBandsDb: [...browserPreviewDspSettings.eqBandsDb] };
  }
  return invoke<DspSettings>('get_dsp_settings');
}

export async function updateDspSettings(settings: DspSettings): Promise<DspSettings> {
  if (!isTauriRuntime()) {
    browserPreviewDspSettings = {
      ...settings,
      eqBandsDb: [...settings.eqBandsDb],
    };
    return { ...browserPreviewDspSettings, eqBandsDb: [...browserPreviewDspSettings.eqBandsDb] };
  }
  return invoke<DspSettings>('update_dsp_settings', { settings });
}

/* ── Local Music & Network Sources (SMB / WebDAV) ─────────────────────────── */

let previewLocalFolders: LocalFolder[] = [];
let previewLocalFilterNonMusic = true;

export async function listLocalFolders(): Promise<LocalFolder[]> {
  if (!isTauriRuntime()) return [...previewLocalFolders];
  return invoke<LocalFolder[]>('list_local_folders');
}

export async function addLocalFolder(path: string, name?: string | null): Promise<LocalFolder> {
  if (!isTauriRuntime()) {
    const trimmed = path.trim();
    const now = Math.floor(Date.now() / 1000);
    const kind: LocalSourceKind =
      trimmed.startsWith('\\\\') || trimmed.toLowerCase().startsWith('smb://') ? 'smb' : 'local';
    const folder: LocalFolder = {
      id: `preview_${now}`,
      kind,
      name: name?.trim() || trimmed.split(/[\\/]/).filter(Boolean).pop() || trimmed,
      path: trimmed,
      username: null,
      hasPassword: false,
      enabled: true,
      lastScannedAt: null,
      trackCount: 0,
      createdAt: now,
      updatedAt: now,
    };
    previewLocalFolders = [...previewLocalFolders.filter((f) => f.path !== trimmed), folder];
    return folder;
  }
  return invoke<LocalFolder>('add_local_folder', { path, name: name ?? null });
}

export async function removeLocalFolder(folderId: string): Promise<boolean> {
  if (!isTauriRuntime()) {
    const before = previewLocalFolders.length;
    previewLocalFolders = previewLocalFolders.filter((f) => f.id !== folderId);
    return previewLocalFolders.length < before;
  }
  return invoke<boolean>('remove_local_folder', { folderId });
}

export async function configureNetworkShare(config: NetworkShareConfig): Promise<LocalFolder> {
  if (!isTauriRuntime()) {
    const now = Math.floor(Date.now() / 1000);
    const folder: LocalFolder = {
      id: `preview_net_${now}`,
      kind: config.kind,
      name: config.name?.trim() || config.path.trim(),
      path: config.path.trim(),
      username: config.username?.trim() || null,
      hasPassword: Boolean(config.password && config.password.length > 0),
      enabled: true,
      lastScannedAt: null,
      trackCount: 0,
      createdAt: now,
      updatedAt: now,
    };
    previewLocalFolders = [...previewLocalFolders.filter((f) => f.path !== folder.path), folder];
    return folder;
  }
  return invoke<LocalFolder>('configure_network_share', { config });
}

export async function scanLocalLibrary(folderId?: string | null): Promise<LocalScanSummary> {
  if (!isTauriRuntime()) {
    return {
      foldersScanned: previewLocalFolders.length,
      tracksIndexed: 0,
      tracksFilteredOut: 0,
      errors: [],
    };
  }
  return invoke<LocalScanSummary>('scan_local_library', { folderId: folderId ?? null });
}

export async function getLocalTracks(filterNonMusic?: boolean | null): Promise<LocalTrack[]> {
  if (!isTauriRuntime()) return [];
  return invoke<LocalTrack[]>('get_local_tracks', {
    filterNonMusic: filterNonMusic ?? null,
  });
}

export async function getLocalLibrarySettings(): Promise<LocalLibrarySettings> {
  if (!isTauriRuntime()) {
    return { filterNonMusicAudio: previewLocalFilterNonMusic };
  }
  return invoke<LocalLibrarySettings>('get_local_library_settings');
}

export async function setLocalFilterNonMusic(enabled: boolean): Promise<LocalLibrarySettings> {
  if (!isTauriRuntime()) {
    previewLocalFilterNonMusic = enabled;
    return { filterNonMusicAudio: enabled };
  }
  return invoke<LocalLibrarySettings>('set_local_filter_non_music', { enabled });
}

export async function pickLocalFolder(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>('pick_local_folder');
}

/* ── Content Preferences, Zoom Level & Lyrics Sources ─────────────────────── */

let previewUiContentPreferences: UiContentPreferences = { ...DEFAULT_UI_CONTENT_PREFERENCES };
let previewLyricsSourcesConfig: LyricsSourcesConfig = {
  sources: DEFAULT_LYRICS_SOURCES_CONFIG.sources.map((s) => ({ ...s })),
};

export async function getUiContentPreferences(): Promise<UiContentPreferences> {
  if (!isTauriRuntime()) {
    return { ...previewUiContentPreferences };
  }
  return invoke<UiContentPreferences>('get_ui_content_preferences');
}

export async function updateUiContentPreferences(
  preferences: UiContentPreferences,
): Promise<UiContentPreferences> {
  if (!isTauriRuntime()) {
    previewUiContentPreferences = { ...preferences };
    return { ...previewUiContentPreferences };
  }
  return invoke<UiContentPreferences>('update_ui_content_preferences', { preferences });
}

/* ── Apple Music & Listen Together ───────────────────────────────────────── */

export async function getAppleArtistArt(artistName: string): Promise<AppleArtistArt> {
  if (!isTauriRuntime()) return { artistName };
  return invoke<AppleArtistArt>('get_apple_artist_art', { artistName });
}

export async function getAppleAlbumArtwork(
  albumTitle: string,
  artistName: string,
): Promise<AppleAlbumArtwork> {
  if (!isTauriRuntime()) return { albumTitle, artistName };
  return invoke<AppleAlbumArtwork>('get_apple_album_artwork', { albumTitle, artistName });
}

let previewListenTogetherRelayUrl: string | null = null;
const PREVIEW_DEFAULT_RELAY_URL =
  (import.meta.env.BITCHORD_DEFAULT_RELAY_URL as string | undefined)?.trim() ||
  'wss://listen.example.com/ws';
const DISCONNECTED_STATE: ListenTogetherState = { status: 'disconnected', error: null };

export async function getListenTogetherState(): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) return DISCONNECTED_STATE;
  return invoke<ListenTogetherState>('get_listen_together_state');
}

export async function getListenTogetherRelayConfig(): Promise<ListenTogetherRelayConfig> {
  if (!isTauriRuntime()) {
    return {
      customUrl: previewListenTogetherRelayUrl,
      effectiveUrl: previewListenTogetherRelayUrl ?? PREVIEW_DEFAULT_RELAY_URL,
    };
  }
  return invoke<ListenTogetherRelayConfig>('get_listen_together_relay_config');
}

export async function createListenTogetherRoom(displayName?: string): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) return { status: 'hosting', roomCode: 'BC-DEMO', participants: 1 };
  return invoke<ListenTogetherState>('create_listen_together_room', { displayName });
}

export async function joinListenTogetherRoom(
  roomCode: string,
  displayName?: string,
): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) {
    return { status: 'joined', roomCode, hostName: 'Preview', participants: 2 };
  }
  return invoke<ListenTogetherState>('join_listen_together_room', { roomCode, displayName });
}

export async function leaveListenTogetherRoom(): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) return DISCONNECTED_STATE;
  return invoke<ListenTogetherState>('leave_listen_together_room');
}

export async function updateListenTogetherRelayUrl(
  relayUrl: string | null,
): Promise<ListenTogetherRelayConfig> {
  if (!isTauriRuntime()) {
    previewListenTogetherRelayUrl = relayUrl?.trim() || null;
    return getListenTogetherRelayConfig();
  }
  return invoke<ListenTogetherRelayConfig>('update_listen_together_relay_url', { relayUrl });
}

export async function listenListenTogetherChanged(
  handler: (state: ListenTogetherState) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<ListenTogetherState>('listen-together://changed', (e) => handler(e.payload));
}

export async function setUiZoomLevel(zoomPercent: number): Promise<number> {
  if (!isTauriRuntime()) {
    previewUiContentPreferences = {
      ...previewUiContentPreferences,
      uiZoomPercent: zoomPercent,
    };
    return zoomPercent;
  }
  return invoke<number>('set_ui_zoom_level', { zoomPercent });
}

export async function getLyricsSourcesConfig(): Promise<LyricsSourcesConfig> {
  if (!isTauriRuntime()) {
    return { sources: previewLyricsSourcesConfig.sources.map((s) => ({ ...s })) };
  }
  return invoke<LyricsSourcesConfig>('get_lyrics_sources_config');
}

export async function updateLyricsSourcesConfig(
  config: LyricsSourcesConfig,
): Promise<LyricsSourcesConfig> {
  if (!isTauriRuntime()) {
    previewLyricsSourcesConfig = {
      sources: config.sources.map((s) => ({ ...s })),
    };
    return { sources: previewLyricsSourcesConfig.sources.map((s) => ({ ...s })) };
  }
  return invoke<LyricsSourcesConfig>('update_lyrics_sources_config', { config });
}

/* ── Tauri Event Listeners ────────────────────────────────────────────────── */

export async function listenPlaybackState(
  handler: (state: PlaybackState) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PlaybackState>('player://state-changed', (e) => handler(e.payload));
}

export async function listenTrackChanged(
  handler: (track: Track | null) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<Track | null>('player://track-changed', (e) => handler(e.payload));
}

export async function listenProgress(
  handler: (payload: ProgressPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<ProgressPayload>('player://progress', (e) => handler(e.payload));
}

export async function listenVolumeChanged(
  handler: (payload: VolumePayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<VolumePayload>('player://volume-changed', (e) => handler(e.payload));
}

export async function listenAudioFormatChanged(
  handler: (format: AudioFormatInfo | null) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<AudioFormatInfo | null>('player://audio-format-changed', (e) => handler(e.payload));
}

export async function listenPaletteChanged(
  handler: (palette: PaletteColors | null) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PaletteColors | null>('player://palette-changed', (e) => handler(e.payload));
}

export async function listenQueueChanged(
  handler: (queue: QueueTimeline) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<QueueTimeline>('player://queue-changed', (e) => handler(e.payload));
}

export async function listenYouTubeAuthChanged(
  handler: (status: YouTubeAuthStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<YouTubeAuthStatus>('auth://youtube-changed', (e) => handler(e.payload));
}

export async function listenSpotifyAuthChanged(
  handler: (status: SpotifyAuthStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SpotifyAuthStatus>('auth://spotify-changed', (e) => handler(e.payload));
}

export async function listenSpotifySyncProgress(
  handler: (progress: SpotifySyncProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SpotifySyncProgress>('spotify://sync-progress', (e) => handler(e.payload));
}

export type AddonFallbackReason = 'addonNetworkFailed' | 'addonNoMatch';

export interface PlaybackNoticePayload {
  kind: string;
  reason: AddonFallbackReason;
  trackVideoId: string;
  trackTitle: string;
  detail: string | null;
}

export async function listenPlaybackNotice(
  handler: (notice: PlaybackNoticePayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PlaybackNoticePayload>('player://playback-notice', (e) => handler(e.payload));
}

export async function listenDiscordRpcStatusChanged(
  handler: (status: DiscordRpcStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<DiscordRpcStatus>('discord://status-changed', (e) => handler(e.payload));
}

/* -- Auto-Updater -- */

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseNotes: string | null;
  releaseUrl: string;
  installerUrl: string | null;
  installerName: string | null;
  checksumUrl: string | null;
}

export interface UpdateProgressPayload {
  phase: 'downloading' | 'verifying' | 'installing';
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
}

export async function checkForUpdate(): Promise<UpdateCheckResult> {
  if (!isTauriRuntime()) {
    return {
      currentVersion: '0.1.0',
      latestVersion: '0.1.0',
      updateAvailable: false,
      releaseNotes: null,
      releaseUrl: '',
      installerUrl: null,
      installerName: null,
      checksumUrl: null,
    };
  }
  return invoke<UpdateCheckResult>('check_for_update');
}

/** Installs the update last returned by `checkForUpdate()`; the backend takes no URLs from the UI. */
export async function downloadAndInstallUpdate(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('download_and_install_update');
}

export async function listenUpdaterProgress(
  handler: (payload: UpdateProgressPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<UpdateProgressPayload>('updater://progress', (e) => handler(e.payload));
}
</file>

</files>
