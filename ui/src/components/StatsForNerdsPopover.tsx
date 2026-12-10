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
