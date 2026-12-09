import { useEffect, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { PlayerBar } from '@/components/PlayerBar';
import { Sidebar, type NavSection } from '@/components/Sidebar';
import { TitleBar } from '@/components/TitleBar';
import {
  getAppInfo,
  getPlaybackState,
  listenPlaybackState,
  togglePlayback,
  type PlaybackState,
} from '@/lib/tauri';

export function App() {
  const [section, setSection] = useState<NavSection>('home');
  const [livePlayback, setLivePlayback] = useState<PlaybackState | null>(null);

  const appInfoQuery = useQuery({
    queryKey: ['app-info'],
    queryFn: getAppInfo,
  });

  const playbackQuery = useQuery({
    queryKey: ['playback-state'],
    queryFn: getPlaybackState,
  });

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listenPlaybackState((next) => setLivePlayback(next)).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  const playback = livePlayback ??
    playbackQuery.data ?? {
      status: 'stopped',
      currentTrack: null,
      positionMs: 0,
      durationMs: 0,
      volume: 1,
      muted: false,
      crossfadeSeconds: 0,
      audioFormat: null,
    };

  const handleTogglePlayback = async () => {
    const next = await togglePlayback();
    setLivePlayback(next);
  };

  return (
    <div className="flex h-full w-full flex-col bg-[var(--pageBG)] text-[var(--systemPrimary)]">
      <TitleBar />
      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        <Sidebar
          active={section}
          onSelect={setSection}
          addonCount={appInfoQuery.data?.installedAddons ?? 0}
        />

        <main className="relative flex-1 overflow-y-auto px-10 pt-8 pb-28">
          <h1 className="text-[34px] leading-[40px] font-bold tracking-tight capitalize">
            {section === 'addons' ? 'Add-ons' : section}
          </h1>
          <p className="mt-2 max-w-xl text-[14px] text-[var(--systemSecondary)]">
            Clean-room Rust + Tauri v2 workspace initialized. Core engine{' '}
            <code className="rounded bg-white/10 px-1.5 py-0.5 text-[12px]">
              v{appInfoQuery.data?.coreVersion ?? '0.1.0'}
            </code>{' '}
            is isolated and ready for InnerTube, HTTP/JSON add-ons, and Symphonia/WASAPI playback.
          </p>

          <div className="mt-8 grid max-w-3xl grid-cols-1 gap-4 sm:grid-cols-3">
            {[
              { label: 'Core Engine', value: `v${appInfoQuery.data?.coreVersion ?? '0.1.0'}` },
              {
                label: 'InnerTube Client',
                value: appInfoQuery.data?.innertubeClientVersion ?? '1.20250101.01.00',
              },
              {
                label: 'Installed Add-ons',
                value: String(appInfoQuery.data?.installedAddons ?? 0),
              },
            ].map((card) => (
              <div
                key={card.label}
                className="rounded-[10px] border border-white/10 bg-[var(--systemQuinary)] p-4"
              >
                <div className="text-[11px] font-semibold tracking-wider text-[var(--systemTertiary)] uppercase">
                  {card.label}
                </div>
                <div className="mt-1.5 truncate text-[15px] font-semibold text-[var(--systemPrimary)]">
                  {card.value}
                </div>
              </div>
            ))}
          </div>
        </main>

        <PlayerBar playback={playback} onTogglePlayback={handleTogglePlayback} />
      </div>
    </div>
  );
}
