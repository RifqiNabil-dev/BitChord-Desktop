import { useEffect, useState } from 'react';
import { Activity, AudioWaveform, Disc3, Loader2, ShieldCheck, Sparkles, X } from 'lucide-react';
import { useAddonsQuery } from '@/hooks/useMusicQueries';
import {
  extractErrorMessage,
  formatAudioBadge,
  upgradeCurrentTrackToLossless,
  type IpcError,
} from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function formatUpgradeError(err: unknown): { message: string; isUnavailable: boolean } {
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
    message:
      cleaned ||
      (isUnavailable
        ? 'Versi lossless tidak tersedia untuk lagu ini'
        : 'Gagal meningkatkan ke versi lossless'),
    isUnavailable,
  };
}

export function StatsForNerdsPopover() {
  const statsOpen = usePlayerStore((s) => s.statsOpen);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);
  const playback = usePlayerStore((s) => s.playback);
  const applyAudioFormatChanged = usePlayerStore((s) => s.applyAudioFormatChanged);
  const { data: addons = [] } = useAddonsQuery();
  const [upgrading, setUpgrading] = useState(false);
  const [upgradeError, setUpgradeError] = useState<string | null>(null);
  const [unavailableTrackId, setUnavailableTrackId] = useState<string | null>(null);

  const trackId = playback.currentTrack?.videoId ?? null;
  const isLossless = playback.audioFormat?.isLossless ?? false;

  useEffect(() => {
    setUpgradeError(null);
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
  const canUpgradeToLossless = Boolean(
    hasEnabledAddons && playback.currentTrack && fmt && !fmt.isLossless,
  );
  const isUnavailableForTrack = Boolean(trackId && unavailableTrackId === trackId);

  const handleUpgradeToLossless = async () => {
    if (upgrading || isUnavailableForTrack) return;
    setUpgrading(true);
    setUpgradeError(null);
    try {
      const upgraded = await upgradeCurrentTrackToLossless(true);
      applyAudioFormatChanged(upgraded);
      setUnavailableTrackId(null);
    } catch (err) {
      const parsed = formatUpgradeError(err);
      setUpgradeError(parsed.message);
      if (parsed.isUnavailable && trackId) {
        setUnavailableTrackId(trackId);
      }
    } finally {
      setUpgrading(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/25 pb-24"
      onClick={() => setStatsOpen(false)}
    >
      <div
        role="dialog"
        aria-label="Audio Pipeline Stats for Nerds"
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass w-[360px] rounded-[14px] p-4 text-[var(--systemPrimary)]"
      >
        <div className="flex items-center justify-between border-b border-[var(--labelDivider)] pb-2.5">
          <div className="flex items-center gap-2">
            <Activity className="h-4 w-4 text-[var(--keyColor)]" />
            <span className="text-[13px] font-bold">Audio Pipeline · Stats for Nerds</span>
          </div>
          <button
            type="button"
            onClick={() => setStatsOpen(false)}
            aria-label="Close Stats for Nerds"
            className="rounded-full p-1 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        {!fmt ? (
          <div className="py-6 text-center text-[12px] text-[var(--systemSecondary)]">
            No active decoder telemetry yet. Play a track to inspect measured WASAPI &amp; Symphonia stats.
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
                <dt className="text-[11px] text-[var(--systemTertiary)]">Codec (Measured)</dt>
                <dd className="mt-0.5 font-semibold uppercase">{fmt.codec}</dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">Source</dt>
                <dd className="mt-0.5 truncate font-semibold" title={fmt.sourceName}>
                  {fmt.sourceName}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">Sample Rate</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.sampleRateHz ? `${(fmt.sampleRateHz / 1000).toFixed(1).replace(/\.0$/, '')} kHz` : '—'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">Bit Depth</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.bitDepth ? `${fmt.bitDepth}-bit` : 'Float32'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">Bitrate</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.bitrateKbps ? `${fmt.bitrateKbps} kbps` : '—'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">Channels</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {fmt.channels ? `${fmt.channels} ch` : '2 ch'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">DSP Crossfade</dt>
                <dd className="tabular-nums mt-0.5 font-semibold">
                  {playback.crossfadeSeconds > 0
                    ? `${playback.crossfadeSeconds.toFixed(1)}s Equal-Power`
                    : 'Zero-Touch Bypass'}
                </dd>
              </div>
              <div>
                <dt className="text-[11px] text-[var(--systemTertiary)]">Output Pipeline</dt>
                <dd className="mt-0.5 flex items-center gap-1 font-semibold">
                  <ShieldCheck className="h-3.5 w-3.5 text-[var(--systemGreen)]" />
                  <span>WASAPI Lock-Free</span>
                </dd>
              </div>
            </dl>

            {canUpgradeToLossless && (
              <div className="space-y-1.5 border-t border-[var(--labelDivider)] pt-2.5">
                <button
                  type="button"
                  disabled={upgrading || isUnavailableForTrack}
                  onClick={handleUpgradeToLossless}
                  className={
                    isUnavailableForTrack
                      ? 'flex w-full cursor-not-allowed items-center justify-center gap-2 rounded-[10px] bg-[var(--systemQuaternary)] px-3 py-2 text-[12px] font-semibold text-[var(--systemSecondary)] opacity-80'
                      : 'flex w-full items-center justify-center gap-2 rounded-[10px] bg-[var(--keyColor)] px-3 py-2 text-[12px] font-semibold text-white transition-opacity hover:opacity-95 disabled:cursor-not-allowed disabled:opacity-65'
                  }
                >
                  {upgrading ? (
                    <>
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      <span>Resolving Lossless…</span>
                    </>
                  ) : isUnavailableForTrack ? (
                    <span>Lossless tidak tersedia</span>
                  ) : (
                    <>
                      <Sparkles className="h-3.5 w-3.5" />
                      <span>Upgrade to Lossless</span>
                    </>
                  )}
                </button>
                {upgradeError && !isUnavailableForTrack && (
                  <p className="text-[11px] leading-snug text-[#ff6961]">{upgradeError}</p>
                )}
                {upgradeError && isUnavailableForTrack && (
                  <p className="text-[11px] leading-snug text-[var(--systemSecondary)]">
                    {upgradeError}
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
