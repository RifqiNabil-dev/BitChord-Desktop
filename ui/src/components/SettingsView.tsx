import { useEffect, useRef, useState } from 'react';
import {
  Check,
  ChevronDown,
  Database,
  Download,
  Gamepad2,
  Loader2,
  LogIn,
  LogOut,
  Monitor,
  Moon,
  Puzzle,
  RotateCcw,
  Sliders,
  Sparkles,
  Sun,
  Upload,
  User,
  UserPlus,
} from 'lucide-react';
import {
  useAddonResolutionModeQuery,
  useAppInfoQuery,
  useDiscordRpcSettingsQuery,
  useDiscordRpcStatusQuery,
  useExportBackupMutation,
  useImportBackupMutation,
  useReplayStatsQuery,
  useSetAddonResolutionModeMutation,
  useUpdateDiscordRpcSettingsMutation,
  useYouTubeAccountsQuery,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import {
  DEFAULT_DISCORD_CLIENT_ID,
  extractErrorMessage,
  type AddonResolutionMode,
  type DiscordRpcSettings,
} from '@/lib/tauri';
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
  const setReplayModalOpen = usePlayerStore((s) => s.setReplayModalOpen);
  const { data: appInfo } = useAppInfoQuery();
  const { data: authStatus } = useYouTubeAuthQuery();
  const { data: accounts = [] } = useYouTubeAccountsQuery();
  const { signIn, switchAccount, removeAccount, signOut } = useYouTubeAuthMutations();
  const { data: resolutionMode = 'beforePlay' } = useAddonResolutionModeQuery();
  const setResolutionModeMutation = useSetAddonResolutionModeMutation();
  const { data: discordSettings } = useDiscordRpcSettingsQuery();
  const { data: discordStatus = 'disconnected' } = useDiscordRpcStatusQuery();
  const updateDiscordMutation = useUpdateDiscordRpcSettingsMutation();
  const currentYear = new Date().getFullYear();
  const { data: replayStats } = useReplayStatsQuery(currentYear, true);
  const exportBackupMutation = useExportBackupMutation();
  const importBackupMutation = useImportBackupMutation();
  const importFileInputRef = useRef<HTMLInputElement>(null);
  const [backupNotice, setBackupNotice] = useState<{ kind: 'success' | 'error'; text: string } | null>(
    null,
  );
  const [switcherOpen, setSwitcherOpen] = useState(false);
  const [clientIdDraft, setClientIdDraft] = useState('');
  const signedIn = Boolean(authStatus?.signedIn);

  const effectiveDiscordSettings: DiscordRpcSettings = discordSettings ?? {
    enabled: true,
    showLosslessBadge: true,
    clearOnPause: false,
    clientId: null,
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
      const jsonStr = await exportBackupMutation.mutateAsync();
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
        text: `Backup exported as bitchord-backup-${dateStamp}.json.`,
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
        text: `Restored ${summary.playbackHistoryCount} history entries, ${summary.playlistsCount} playlists, ${summary.addonsCount} add-ons, and ${summary.appSettingsCount} settings.`,
      });
    } catch (err) {
      setBackupNotice({
        kind: 'error',
        text: extractErrorMessage(err),
      });
    }
  };

  const trimmedDraft = clientIdDraft.trim();
  const currentSavedClientId = effectiveDiscordSettings.clientId ?? '';
  const clientIdDirty = trimmedDraft !== currentSavedClientId;

  const effectiveStatus = effectiveDiscordSettings.enabled ? discordStatus : 'disabled';
  const discordStatusMeta =
    effectiveStatus === 'connected'
      ? {
          label: 'Connected to Discord Desktop',
          dotClass: 'bg-[#30d158]',
          badgeClass: 'bg-[#30d158]/15 text-[#30d158]',
        }
      : effectiveStatus === 'disabled'
        ? {
            label: 'Disabled',
            dotClass: 'bg-[var(--systemTertiary)]',
            badgeClass: 'bg-[var(--systemQuaternary)] text-[var(--systemSecondary)]',
          }
        : {
            label: 'Discord not detected',
            dotClass: 'bg-[#ff9f0a]',
            badgeClass: 'bg-[#ff9f0a]/15 text-[#ff9f0a]',
          };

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
                        {authStatus?.displayName || 'YouTube Music Account'}
                      </span>
                      <ChevronDown
                        className={`h-4 w-4 shrink-0 text-[var(--systemSecondary)] transition-transform ${
                          switcherOpen ? 'rotate-180' : ''
                        }`}
                      />
                    </div>
                    <div className="truncate text-[12px] text-[var(--systemSecondary)]">
                      {authStatus?.email
                        ? `${authStatus.email} · ${accounts.length} saved account${accounts.length === 1 ? '' : 's'}`
                        : `Signed in to YouTube Music · ${accounts.length} saved account${accounts.length === 1 ? '' : 's'}`}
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
                  <span>Add account</span>
                </button>
              </div>

              {switcherOpen && (
                <div className="space-y-1.5 border-t border-[var(--labelDivider)] pt-3.5">
                  <div className="text-[11px] font-semibold tracking-[0.08em] text-[var(--systemTertiary)] uppercase">
                    Switch Account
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
                            <span>Remove</span>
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
                  YouTube Music Account
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Sign in natively to sync your Liked Music, Playlists, Library Albums, Artists, and
                  personalized Home feed.
                </p>
              </div>
              <button
                type="button"
                onClick={() => signIn.mutate(false)}
                disabled={signIn.isPending}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[var(--button-pill-bg)] px-4 py-2 text-[12px] font-semibold text-[var(--button-pill-color)] transition-transform active:scale-95 disabled:opacity-50"
              >
                <LogIn className="h-3.5 w-3.5" />
                <span>Sign in with YouTube Music</span>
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
          Integrations
        </div>
        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          {/* Header + Main Toggle + Live Status */}
          <div className="flex items-start justify-between gap-4 p-5">
            <div className="flex items-start gap-3">
              <Gamepad2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                    Discord Rich Presence
                  </span>
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${discordStatusMeta.badgeClass}`}
                  >
                    <span className={`size-1.5 rounded-full ${discordStatusMeta.dotClass}`} />
                    <span>{discordStatusMeta.label}</span>
                  </span>
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Enable Discord Rich Presence natively over Discord Desktop IPC without any browser
                  extension.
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
                Show Hi-Res / Lossless quality in status
              </div>
              <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                Display audio format (e.g. FLAC 24-bit/96kHz • BitChord) on cover art hover when
                playing lossless audio.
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
                Clear presence when paused
              </div>
              <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                Remove your listening activity immediately on pause instead of showing a paused
                status.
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
                Custom Application Client ID
              </label>
              <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                Optional Discord Developer Application ID. Leave empty to use BitChord&apos;s
                default ({DEFAULT_DISCORD_CLIENT_ID}).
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
                  Save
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
                  title="Reset to default BitChord Client ID"
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--labelDivider)] px-3 py-1.5 text-[12px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-45"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  <span>Reset</span>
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

      {/* Backup and Restore + Replay */}
      <section className="space-y-3">
        <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
          Backup and Restore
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
                    ? `${replayStats.totalMinutesListened.toLocaleString()} minutes listened · ${replayStats.totalPlays.toLocaleString()} plays recorded this year.`
                    : 'View your local listening progress for the current year anytime.'}
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setReplayModalOpen(true)}
              className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-full bg-[var(--keyColor)]/15 px-4 py-1.5 text-[12px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25"
            >
              <Sparkles className="h-3.5 w-3.5" />
              <span>Open Replay</span>
            </button>
          </div>

          {/* Export / Import JSON Backup */}
          <div className="space-y-3.5 p-5">
            <div className="flex items-start gap-3">
              <Database className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  Local Data Backup (JSON)
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Export or restore your playback history, local playlists, installed add-ons, and
                  app settings in a single JSON file.
                </p>
              </div>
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
                <span>Export data (JSON)</span>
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
                <span>Import data (JSON)</span>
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
