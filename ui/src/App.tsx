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
  listenFavoriteChanged,
  listenFavoritesResync,
  listenPaletteChanged,
  listenPlaybackNotice,
  listenPlaybackState,
  listenProgress,
  listenQueueChanged,
  listenSpotifyAuthChanged,
  listenTrackChanged,
  listenVolumeChanged,
  listenYouTubeAuthChanged,
  syncLocalFavorites,
  type Track,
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
    void syncLocalFavorites(store.favoriteTracks, false)
      .then((merged) => {
        usePlayerStore.getState().setFavoriteTracks(merged);
      })
      .catch(() => {});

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
      listenFavoriteChanged((payload) => {
        if (payload.signedIn) {
          queryClient.setQueryData<Track[]>(['liked-songs'], (current = []) => {
            const filtered = current.filter((t) => t.videoId !== payload.videoId);
            if (payload.liked && payload.track) {
              return [payload.track, ...filtered];
            }
            return filtered;
          });
          queryClient.invalidateQueries({ queryKey: ['liked-songs'] });
        } else {
          const st = usePlayerStore.getState();
          const filtered = st.favoriteTracks.filter((t) => t.videoId !== payload.videoId);
          const next = payload.liked && payload.track ? [payload.track, ...filtered] : filtered;
          st.setFavoriteTracks(next);
        }
      }),
      listenFavoritesResync((payload) => {
        usePlayerStore.getState().setFavoriteTracks(payload.localFavorites);
        if (payload.signedIn) {
          queryClient.invalidateQueries({ queryKey: ['liked-songs'] });
        }
      }),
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
