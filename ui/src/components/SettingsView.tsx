import { LogIn, LogOut, Monitor, Moon, Puzzle, Sliders, Sparkles, Sun, User } from 'lucide-react';
import {
  useAddonResolutionModeQuery,
  useAppInfoQuery,
  useSetAddonResolutionModeMutation,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { extractErrorMessage, type AddonResolutionMode } from '@/lib/tauri';
import { usePlayerStore, type ThemeMode } from '@/stores/usePlayerStore';

const THEME_OPTIONS: Array<{ id: ThemeMode; label: string; icon: typeof Moon }> = [
  { id: 'dark', label: 'Dark', icon: Moon },
  { id: 'light', label: 'Light', icon: Sun },
  { id: 'system', label: 'System', icon: Monitor },
];

const ADDON_RESOLUTION_OPTIONS: Array<{
  id: AddonResolutionMode;
  label: string;
  description: string;
}> = [
  {
    id: 'beforePlay',
    label: 'Resolve Sebelum Putar',
    description: 'Resolve stream lossless dari add-on terlebih dahulu sebelum playback dimulai.',
  },
  {
    id: 'manualOnDemand',
    label: 'Manual / On-Demand',
    description: 'Langsung putar YouTube Music tanpa jeda; upgrade manual lewat Stats for Nerds.',
  },
  {
    id: 'disabled',
    label: 'YouTube Music Only',
    description: 'Nonaktifkan lookup add-on dan selalu putar langsung dari YouTube Music.',
  },
];

export function SettingsView() {
  const crossfadeSeconds = usePlayerStore((s) => s.playback.crossfadeSeconds);
  const changeCrossfade = usePlayerStore((s) => s.changeCrossfade);
  const theme = usePlayerStore((s) => s.theme);
  const setTheme = usePlayerStore((s) => s.setTheme);
  const setAddonModalOpen = usePlayerStore((s) => s.setAddonModalOpen);
  const { data: appInfo } = useAppInfoQuery();
  const { data: authStatus } = useYouTubeAuthQuery();
  const { signIn, signOut } = useYouTubeAuthMutations();
  const { data: resolutionMode = 'beforePlay' } = useAddonResolutionModeQuery();
  const setResolutionModeMutation = useSetAddonResolutionModeMutation();
  const signedIn = Boolean(authStatus?.signedIn);

  return (
    <div className="mx-[var(--body-gutter)] max-w-2xl space-y-8 pt-4">
      <div className="border-b border-[var(--labelDivider)] pb-4">
        <h1 className="text-[34px] leading-[40px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
          Settings
        </h1>
        <p className="mt-1 text-[13px] text-[var(--systemSecondary)]">
          YouTube Music account, audio DSP pipeline, appearance, and external lossless add-ons.
        </p>
      </div>

      {/* YouTube Music Account */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          Account
        </div>
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          {signedIn ? (
            <div className="flex items-center justify-between gap-4">
              <div className="flex min-w-0 items-center gap-3.5">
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
                <div className="min-w-0">
                  <div className="truncate text-[15px] font-semibold text-[var(--systemPrimary)]">
                    {authStatus?.displayName || 'YouTube Music Account'}
                  </div>
                  <div className="text-[12px] text-[var(--systemSecondary)]">
                    Signed in to YouTube Music · Synced Home, Liked Music &amp; Playlists
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={() => signOut.mutate()}
                disabled={signOut.isPending}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--labelDivider)] bg-transparent px-4 py-1.5 text-[12px] font-semibold text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)] disabled:opacity-50"
              >
                <LogOut className="h-3.5 w-3.5" />
                <span>Sign out</span>
              </button>
            </div>
          ) : (
            <div className="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  YouTube Music Account
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Sign in natively to sync your Liked Music, Playlists, Library Albums, Artists, and
                  personalized Home feed.
                </p>
              </div>
              <button
                type="button"
                onClick={() => signIn.mutate()}
                disabled={signIn.isPending}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-50"
              >
                <LogIn className="h-3.5 w-3.5" />
                <span>Sign in with YouTube Music</span>
              </button>
            </div>
          )}
          {(signIn.isError || signOut.isError) && (
            <p className="mt-3 text-[11px] text-[#ff6961]">
              {extractErrorMessage(signIn.error ?? signOut.error)}
            </p>
          )}
        </div>
      </section>

      {/* Audio Pipeline */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          Audio Playback &amp; DSP
        </div>
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5 space-y-4">
          <div className="flex items-center justify-between gap-4">
            <div className="flex items-start gap-3">
              <Sliders className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  Equal-Power Crossfade
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Smooth constant-power transition between tracks (0s = bit-exact gapless bypass).
                </p>
              </div>
            </div>
            <span className="tabular-nums shrink-0 rounded-full bg-[var(--systemQuaternary)] px-2.5 py-1 text-[12px] font-semibold text-[var(--systemPrimary)]">
              {crossfadeSeconds === 0 ? 'Off' : `${crossfadeSeconds.toFixed(1)}s`}
            </span>
          </div>

          <div className="flex items-center gap-3 pt-1">
            <span className="tabular-nums text-[11px] text-[var(--systemTertiary)]">0s</span>
            <input
              type="range"
              min={0}
              max={12}
              step={0.5}
              value={crossfadeSeconds}
              onChange={(e) => changeCrossfade(parseFloat(e.target.value))}
              aria-label="Equal-Power Crossfade duration in seconds"
              className="h-1.5 flex-1 cursor-pointer accent-[var(--keyColor)]"
            />
            <span className="tabular-nums text-[11px] text-[var(--systemTertiary)]">12s</span>
          </div>
        </div>
      </section>

      {/* Appearance */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          Appearance
        </div>
        <div className="rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-5">
          <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">Theme</div>
          <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
            Layered frosted glass adapts over Windows 11 Mica / Acrylic vibrancy.
          </p>

          <div className="mt-4 grid grid-cols-3 gap-2.5">
            {THEME_OPTIONS.map(({ id, label, icon: Icon }) => {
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
                  <span>{label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </section>

      {/* Add-ons & Engine Info */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          Sources &amp; Runtime
        </div>
        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          <div className="flex items-center justify-between p-4">
            <div className="flex items-center gap-3">
              <Puzzle className="h-4 w-4 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  External Lossless Add-ons
                </div>
                <div className="text-[12px] text-[var(--systemSecondary)]">
                  {appInfo?.installedAddons ?? 0} installed HTTP/JSON manifest add-on(s)
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setAddonModalOpen(true)}
              className="rounded-full bg-[var(--button-pill-bg)] px-4 py-1.5 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95"
            >
              Manage Add-ons
            </button>
          </div>

          <div className="space-y-3 p-4">
            <div className="flex items-start gap-3">
              <Sparkles className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  Mode Resolusi Lossless Add-on
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Pilih kapan add-on lossless dipanggil. Tidak ada auto-upgrade di tengah lagu.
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
                      {opt.label}
                    </span>
                    <span className="mt-1 text-[11px] leading-snug text-[var(--systemSecondary)]">
                      {opt.description}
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
              <div className="text-[var(--systemTertiary)]">Core Engine</div>
              <div className="tabular-nums mt-0.5 font-semibold text-[var(--systemPrimary)]">
                bitchord-core v{appInfo?.coreVersion ?? '0.1.0'}
              </div>
            </div>
            <div>
              <div className="text-[var(--systemTertiary)]">InnerTube Client</div>
              <div className="tabular-nums mt-0.5 font-semibold text-[var(--systemPrimary)]">
                WEB_REMIX {appInfo?.innertubeClientVersion ?? '1.20250101.01.00'}
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
