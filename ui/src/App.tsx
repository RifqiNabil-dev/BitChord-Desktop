import { useEffect } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AlertCircle, Library, ListMusic, X } from 'lucide-react';
import { AddonManagerModal } from '@/components/AddonManagerModal';
import { HomeView } from '@/components/HomeView';
import { NowPlayingView } from '@/components/NowPlayingView';
import { PlayerBar } from '@/components/PlayerBar';
import { RightSidePanel } from '@/components/RightSidePanel';
import { SearchView } from '@/components/SearchView';
import { SettingsView } from '@/components/SettingsView';
import { Sidebar } from '@/components/Sidebar';
import { StatsForNerdsPopover } from '@/components/StatsForNerdsPopover';
import { TitleBar } from '@/components/TitleBar';
import { useAppInfoQuery } from '@/hooks/useMusicQueries';
import {
  isTauriRuntime,
  listenAudioFormatChanged,
  listenPaletteChanged,
  listenPlaybackState,
  listenProgress,
  listenQueueChanged,
  listenTrackChanged,
} from '@/lib/tauri';
import { applyThemeToDocument, usePlayerStore } from '@/stores/usePlayerStore';

function PlaceholderCollectionView({
  title,
  description,
  icon: Icon,
}: {
  title: string;
  description: string;
  icon: typeof Library;
}) {
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  return (
    <div className="space-y-6">
      <div className="border-b border-[var(--labelDivider)] pb-4">
        <h1 className="text-[34px] leading-[40px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
          {title}
        </h1>
      </div>
      <div className="flex flex-col items-center justify-center rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] py-16 text-center">
        <Icon className="mb-3 h-9 w-9 text-[var(--keyColor)] opacity-80" />
        <div className="text-[16px] font-semibold text-[var(--systemPrimary)]">{title} Ready</div>
        <p className="mt-1 max-w-md text-[13px] text-[var(--systemSecondary)]">{description}</p>
        <button
          type="button"
          onClick={() => setActiveSection('search')}
          className="mt-5 rounded-full bg-[var(--button-pill-bg)] px-5 py-2 text-[13px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95"
        >
          Discover Music
        </button>
      </div>
    </div>
  );
}

export function App() {
  const activeSection = usePlayerStore((s) => s.activeSection);
  const status = usePlayerStore((s) => s.playback.status);
  const theme = usePlayerStore((s) => s.theme);
  const playbackError = usePlayerStore((s) => s.playbackError);
  const clearPlaybackError = usePlayerStore((s) => s.clearPlaybackError);

  const { data: appInfo } = useAppInfoQuery();

  // Apply theme & listen to system theme changes
  useEffect(() => {
    applyThemeToDocument(theme);
    if (theme !== 'system') return;
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => applyThemeToDocument('system');
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, [theme]);

  // Hydrate state + ensure window is visible/focused + subscribe to all Tauri EngineEvent channels
  useEffect(() => {
    if (isTauriRuntime()) {
      const win = getCurrentWindow();
      win.show().catch(() => {});
      win.setFocus().catch(() => {});
    }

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
      listenAudioFormatChanged((fmt) => usePlayerStore.getState().applyAudioFormatChanged(fmt)),
      listenPaletteChanged((pal) => usePlayerStore.getState().applyPaletteChanged(pal)),
      listenQueueChanged((q) => usePlayerStore.getState().applyQueueChanged(q)),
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
  }, []);

  // Smooth local progress steering loop while playing
  useEffect(() => {
    if (status !== 'playing') return;
    let rafId = 0;
    const step = (now: number) => {
      usePlayerStore.getState().tickSteeredProgress(now);
      rafId = window.requestAnimationFrame(step);
    };
    rafId = window.requestAnimationFrame(step);
    return () => window.cancelAnimationFrame(rafId);
  }, [status]);

  // Desktop keyboard shortcuts (Space, Ctrl+Arrows, Ctrl+F / '/', Escape)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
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
        } else if (store.addonModalOpen) {
          store.setAddonModalOpen(false);
        } else if (store.nowPlayingOpen) {
          store.setNowPlayingOpen(false);
        } else if (store.sidePanel) {
          store.setSidePanel(null);
        }
        return;
      }

      if ((e.ctrlKey && e.key.toLowerCase() === 'f') || (!inInput && e.key === '/')) {
        e.preventDefault();
        store.setNowPlayingOpen(false);
        store.setActiveSection('search');
        window.setTimeout(() => window.dispatchEvent(new Event('bitchord:focus-search')), 30);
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
        store.changeVolume(Math.min(1, store.playback.volume + 0.05));
      } else if (e.ctrlKey && e.key === 'ArrowDown') {
        e.preventDefault();
        store.changeVolume(Math.max(0, store.playback.volume - 0.05));
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  return (
    <div className="flex h-full w-full flex-col bg-[var(--pageBG)] text-[var(--systemPrimary)]">
      <TitleBar />

      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        <Sidebar addonCount={appInfo?.installedAddons ?? 0} />

        <main
          className={`relative min-w-0 flex-1 overflow-y-auto px-[var(--body-gutter)] pb-28 ${
            activeSection === 'search' ? 'pt-0' : 'pt-7'
          }`}
        >
          {playbackError && (
            <div className="mb-5 flex items-center justify-between rounded-[10px] border border-[var(--systemRed)]/35 bg-[var(--systemRed)]/10 px-4 py-2.5 text-[13px]">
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

          {activeSection === 'home' && <HomeView />}
          {activeSection === 'search' && <SearchView />}
          {activeSection === 'library' && (
            <PlaceholderCollectionView
              title="Library"
              description="Saved tracks, albums, and playback history persisted locally in SQLite will appear here."
              icon={Library}
            />
          )}
          {activeSection === 'playlists' && (
            <PlaceholderCollectionView
              title="Playlists"
              description="Create and organize local playlists or import YouTube Music playlists."
              icon={ListMusic}
            />
          )}
          {activeSection === 'settings' && <SettingsView />}
        </main>

        <RightSidePanel />
        <PlayerBar />
      </div>

      <NowPlayingView />
      <AddonManagerModal />
      <StatsForNerdsPopover />
    </div>
  );
}
