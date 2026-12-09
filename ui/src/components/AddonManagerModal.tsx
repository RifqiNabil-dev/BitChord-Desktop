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
import {
  extractErrorMessage,
  parseAddonQualityOptions,
  type AddonConfig,
} from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

export function AddonManagerModal() {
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
      setInstallError('This add-on URL is already installed.');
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
      className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--modalScrimColor)] p-4 backdrop-blur-sm"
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
              <h2 className="text-[16px] leading-[20px] font-bold">Add-on Manager</h2>
              <p className="text-[12px] text-[var(--systemSecondary)]">
                Remote HTTP/JSON lossless audio sources (falls back to YouTube Music automatically)
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={() => setOpen(false)}
            aria-label="Close Add-on Manager"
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
            Install via manifest.json URL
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
              <span>Install</span>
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
              Loading installed add-ons...
            </div>
          ) : addons.length === 0 ? (
            <div className="rounded-[12px] border border-dashed border-[var(--labelDivider)] py-10 text-center">
              <Puzzle className="mx-auto mb-2.5 h-7 w-7 text-[var(--systemTertiary)]" />
              <div className="text-[14px] font-semibold text-[var(--systemPrimary)]">
                No add-ons installed
              </div>
              <p className="mx-auto mt-1 max-w-sm text-[12px] text-[var(--systemSecondary)]">
                Paste a Stremio-style BitChord <code className="rounded bg-white/10 px-1">manifest.json</code> URL above to unlock Hi-Res FLAC streaming.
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
                            title={addon.enabled ? 'Active & Healthy' : 'Disabled'}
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
                              <span>Lossless Verified</span>
                            </span>
                          )}
                          {addon.capabilities.allowDownloads && (
                            <span className="inline-flex items-center gap-1 rounded-full bg-[var(--systemBlue)]/15 px-2 py-0.5 text-[10px] font-semibold text-[var(--systemBlue)]">
                              <Download className="h-3 w-3" />
                              <span>Downloads</span>
                            </span>
                          )}
                          {addon.capabilities.bitchordAuth && (
                            <span className="inline-flex items-center gap-1 rounded-full bg-[var(--systemRed)]/15 px-2 py-0.5 text-[10px] font-semibold text-[var(--systemRed)]">
                              <ShieldCheck className="h-3 w-3" />
                              <span>Auth Required</span>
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
                          title="Move up priority"
                          aria-label={`Move ${addon.name} up`}
                          className="rounded-md p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)] disabled:opacity-30"
                        >
                          <ArrowUp className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => handleMove(idx, 1)}
                          disabled={idx === addons.length - 1 || reorder.isPending}
                          title="Move down priority"
                          aria-label={`Move ${addon.name} down`}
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
                          Preferred Stream Quality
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
                        <span>Remove &ldquo;{addon.name}&rdquo; permanently?</span>
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => setConfirmRemoveId(null)}
                            className="rounded-full px-2.5 py-1 text-[11px] font-semibold text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]"
                          >
                            Cancel
                          </button>
                          <button
                            type="button"
                            onClick={() => handleConfirmRemove(addon.id)}
                            className="rounded-full bg-[var(--systemRed)] px-3 py-1 text-[11px] font-semibold text-white"
                          >
                            Remove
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
