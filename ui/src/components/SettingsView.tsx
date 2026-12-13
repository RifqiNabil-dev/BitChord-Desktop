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
