import { useEffect, useRef, useState } from 'react';
import {
  AudioLines,
  Check,
  ChevronDown,
  Database,
  Download,
  Filter,
  FolderOpen,
  FolderPlus,
  Gamepad2,
  Globe,
  HardDrive,
  Loader2,
  LogIn,
  LogOut,
  Monitor,
  Moon,
  Puzzle,
  RefreshCw,
  RotateCcw,
  Server,
  Sliders,
  Sparkles,
  Speaker,
  Sun,
  Trash2,
  Upload,
  User,
  UserPlus,
  Volume2,
} from 'lucide-react';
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
  useReplayStatsQuery,
  useSetAddonResolutionModeMutation,
  useSetAudioOutputDeviceMutation,
  useUpdateDiscordRpcSettingsMutation,
  useUpdateDspSettingsMutation,
  useYouTubeAccountsQuery,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import {
  DEFAULT_DISCORD_CLIENT_ID,
  DEFAULT_DSP_SETTINGS,
  EQ_BAND_LABELS,
  EQ_PRESET_GAINS,
  extractErrorMessage,
  pickLocalFolder,
  type AddonResolutionMode,
  type DiscordRpcSettings,
  type DspSettings,
  type EqPreset,
  type LocalScanSummary,
  type LocalSourceKind,
} from '@/lib/tauri';
import { usePlayerStore, type ThemeMode } from '@/stores/usePlayerStore';

const EQ_PRESET_OPTIONS: Array<{ id: Exclude<EqPreset, 'custom'>; label: string }> = [
  { id: 'flat', label: 'Flat' },
  { id: 'bassBoost', label: 'Bass Boost' },
  { id: 'vocal', label: 'Vocal' },
  { id: 'treble', label: 'Treble' },
];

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

  const effectiveDiscordSettings: DiscordRpcSettings = discordSettings ?? {
    enabled: true,
    showLosslessBadge: true,
    clearOnPause: false,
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
    if (Math.abs(bal) < 0.01) return 'Center';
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
        text: `Added "${added.name}" and indexed ${summary.tracksIndexed} track${summary.tracksIndexed === 1 ? '' : 's'}${
          summary.tracksFilteredOut > 0
            ? ` (${summary.tracksFilteredOut} clip${summary.tracksFilteredOut === 1 ? '' : 's'} <30s hidden)`
            : ''
        }.`,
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
        text: `Configured ${networkKind === 'webDav' ? 'WebDAV' : 'SMB'} share "${saved.name}".`,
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
        text: `Scanned ${summary.foldersScanned} source${summary.foldersScanned === 1 ? '' : 's'}: ${summary.tracksIndexed} tracks indexed${
          summary.tracksFilteredOut > 0
            ? ` (${summary.tracksFilteredOut} clip${summary.tracksFilteredOut === 1 ? '' : 's'} <30s hidden by filter)`
            : ''
        }.`,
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
        <div className="flex items-center justify-between gap-2">
          <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
            Audio Playback &amp; DSP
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
            <span>{isZeroTouchBypass ? 'Bit-Exact Zero-Touch Bypass' : 'DSP Active'}</span>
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
                    Output Device
                  </label>
                  <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                    Select an active Windows WASAPI output endpoint dynamically without restarting.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => refetchOutputDevices()}
                disabled={isRefreshingDevices}
                title="Refresh audio devices"
                aria-label="Refresh audio output devices"
                className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--labelDivider)] px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)] disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3 w-3 ${isRefreshingDevices ? 'animate-spin' : ''}`}
                />
                <span>Refresh</span>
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
                  System Default (Windows)
                </option>
                {outputDevices.map((dev) => {
                  const rateLabel = dev.sampleRateHz
                    ? `${(dev.sampleRateHz / 1000).toFixed(dev.sampleRateHz % 1000 === 0 ? 0 : 1)}kHz`
                    : null;
                  const chLabel = dev.channels ? `${dev.channels}ch` : null;
                  const meta = [dev.isDefault ? 'Default' : null, rateLabel, chLabel]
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
                      {dspDraft.outputDeviceName} (Disconnected)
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
                    Equal-Power Crossfade
                  </div>
                  <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                    Smooth constant-power transition between tracks (0s = bit-exact gapless bypass).
                  </p>
                </div>
              </div>
              <span className="tabular-nums shrink-0 rounded-full bg-[var(--systemQuaternary)] px-2.5 py-1 text-[12px] font-semibold text-[var(--systemPrimary)]">
                {activeCrossfade === 0 ? 'Off' : `${activeCrossfade.toFixed(1)}s`}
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
                  Loudness normalization
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  Automatically level track volume using YouTube Music&apos;s{' '}
                  <code className="font-mono text-[11px]">loudnessDb</code> stream metadata.
                </p>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={dspDraft.loudnessNormalizationEnabled}
              aria-label="Loudness normalization"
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
                  Skip silence
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  Automatically skip extended silent passages (&lt; -60 dB for more than 1 second).
                </p>
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={dspDraft.skipSilenceEnabled}
              aria-label="Skip silence"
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
                  Balance
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  Adjust stereo Left / Right channel balance.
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
                    title="Reset balance to Center"
                    aria-label="Reset stereo balance to center"
                    className="inline-flex items-center gap-1 rounded-full border border-[var(--labelDivider)] px-2 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuaternary)]/60 hover:text-[var(--systemPrimary)]"
                  >
                    <RotateCcw className="h-3 w-3" />
                    <span>Center</span>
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
                    7-Band Equalizer
                  </span>
                  {dspDraft.eqEnabled && dspDraft.eqPreset === 'custom' && (
                    <span className="rounded-full bg-[var(--keyColor)]/15 px-2 py-0.5 text-[10.5px] font-semibold text-[var(--keyColor)]">
                      Custom
                    </span>
                  )}
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Real-time 7-band IIR biquad EQ (-12 dB to +12 dB) with zero-allocation processing.
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={dspDraft.eqEnabled}
                aria-label="Enable 7-Band Equalizer"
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
                      {preset.label}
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
                <span>Reset</span>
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

      {/* Local Music & Network Sources (SMB / WebDAV) */}
      <section className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemTertiary)] uppercase">
            Local Music &amp; Network Sources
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
            <span>{localLibMutations.scan.isPending ? 'Scanning...' : 'Scan Library'}</span>
          </button>
        </div>

        <div className="divide-y divide-[var(--labelDivider)] rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]">
          {/* Configured Folders & Network Shares */}
          <div className="space-y-3 p-5">
            <div className="flex items-start gap-3">
              <HardDrive className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                  Indexed Folders &amp; Network Shares
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                  Scans local Windows folders, SMB shares (
                  <code className="font-mono text-[11px]">\\server\share</code>), and WebDAV
                  servers for FLAC, WAV, ALAC, MP3, M4A, Opus, and OGG files.
                </p>
              </div>
            </div>

            {localFolders.length === 0 ? (
              <div className="rounded-[10px] border border-dashed border-[var(--labelDivider)] px-4 py-4 text-center text-[12px] text-[var(--systemSecondary)]">
                No local folders or network shares configured yet. Add a folder or SMB/WebDAV
                share below.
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
                        : { label: 'Local', Icon: FolderOpen };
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
                              {folder.trackCount} {folder.trackCount === 1 ? 'track' : 'tracks'}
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
                        <span>Remove</span>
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
                  Add Local Music Folder
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  Browse for a Windows folder or enter a path (e.g.{' '}
                  <code className="font-mono text-[11px]">C:\Users\You\Music</code>) to scan for
                  offline tracks.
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
                <span>Browse</span>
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
                <span>Add Folder</span>
              </button>
            </div>
          </div>

          {/* Filter Non-Music Audio Toggle */}
          <div className="flex items-center justify-between gap-4 px-5 py-4">
            <div className="flex items-start gap-3">
              <Filter className="mt-0.5 h-4 w-4 shrink-0 text-[var(--keyColor)]" />
              <div>
                <div className="text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                  Filter non-music audio
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  Hide audio clips shorter than 30 seconds so voice recordings and system sound
                  effects do not clutter your music library.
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
                  Configure SMB / WebDAV Network Share
                </div>
                <p className="mt-0.5 text-[11.5px] text-[var(--systemSecondary)]">
                  Stream lossless libraries directly from your NAS or cloud WebDAV server via
                  Symphonia &amp; WASAPI.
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
                placeholder="Display Name (optional)"
                value={networkNameDraft}
                onChange={(e) => setNetworkNameDraft(e.target.value)}
                aria-label="Network share display name"
                className="rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 text-[12px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none sm:col-span-2"
              />
              <input
                type="text"
                placeholder="Username (optional)"
                value={networkUserDraft}
                onChange={(e) => setNetworkUserDraft(e.target.value)}
                aria-label="Network share username"
                className="rounded-[10px] border border-[var(--labelDivider)] bg-black/15 px-3 py-2 text-[12px] text-[var(--systemPrimary)] placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)] focus:outline-none"
              />
              <input
                type="password"
                placeholder="Password (optional)"
                value={networkPassDraft}
                onChange={(e) => setNetworkPassDraft(e.target.value)}
                aria-label="Network share password"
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
                <span>Save Network Share</span>
              </button>
            </div>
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
