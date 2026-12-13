import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ArrowDownCircle, Copy, Loader2, Minus, Square, X } from 'lucide-react';
import { useUpdaterStore } from '@/stores/useUpdaterStore';
import logoImg from '@/assets/logo.png';
import { useI18n } from '@/lib/i18n';
import { isTauriRuntime } from '@/lib/tauri';

export function TitleBar() {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);
  const updateStatus = useUpdaterStore((s) => s.status);
  const updateInfo = useUpdaterStore((s) => s.updateInfo);
  const updateProgress = useUpdaterStore((s) => s.progress);
  const installUpdate = useUpdaterStore((s) => s.installUpdate);
  const updateBusy =
    updateStatus === 'downloading' || updateStatus === 'verifying' || updateStatus === 'installing';
  const showUpdatePill = (updateStatus === 'available' || updateBusy) && !!updateInfo;
  let updateLabel = t('updateBtnLabel');
  if (updateStatus === 'downloading') {
    const pct = updateProgress?.percent;
    updateLabel = pct != null ? t('updateDownloading', { percent: Math.round(pct) }) : t('updateDownloading', { percent: 0 });
  } else if (updateStatus === 'verifying') {
    updateLabel = t('updateVerifying');
  } else if (updateStatus === 'installing') {
    updateLabel = t('updateInstalling');
  }

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    let mounted = true;
    let unlisten: (() => void) | undefined;

    const syncMaximized = () => {
      win
        .isMaximized()
        .then((isMax) => {
          if (mounted) setMaximized(isMax);
        })
        .catch(() => {});
    };

    syncMaximized();

    win
      .onResized(() => {
        syncMaximized();
      })
      .then((fn) => {
        if (mounted) {
          unlisten = fn;
        } else {
          fn();
        }
      })
      .catch(() => {});

    return () => {
      mounted = false;
      unlisten?.();
    };
  }, []);

  const handleMinimize = async () => {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().minimize();
  };

  const handleToggleMaximize = async () => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    await win.toggleMaximize();
    setMaximized(await win.isMaximized());
  };

  const handleClose = async () => {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().close();
  };

  return (
    <header
      data-tauri-drag-region
      onDoubleClick={handleToggleMaximize}
      className="z-30 flex h-[var(--titlebar-height)] shrink-0 items-center justify-between border-b border-[var(--labelDivider)] bg-transparent pl-4 select-none"
    >
      <div
        data-tauri-drag-region
        className="flex items-center"
      >
        <img
          src={logoImg}
          alt="BitChord"
          className="h-[20px] w-auto object-contain select-none pointer-events-none"
        />
      </div>

      <div data-tauri-drag-region className="h-full flex-1" />

      {showUpdatePill && (
        <button
          type="button"
          data-tauri-drag-region="false"
          disabled={updateBusy}
          onClick={() => void installUpdate()}
          onDoubleClick={(e) => e.stopPropagation()}
          title={t('updateBtnTooltip', { version: updateInfo?.latestVersion ?? '' })}
          style={{ WebkitAppRegion: 'no-drag' } as React.CSSProperties}
          className="mr-2 flex h-[26px] items-center gap-1.5 rounded-full bg-[#1d7afc] px-3 text-[12px] font-bold text-white shadow-sm transition-all hover:scale-[1.03] hover:bg-[#3b8cff] active:scale-95 disabled:cursor-default disabled:opacity-90 disabled:hover:scale-100"
        >
          {updateBusy ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <ArrowDownCircle className="h-3.5 w-3.5" />
          )}
          <span className="tabular-nums whitespace-nowrap">{updateLabel}</span>
        </button>
      )}

      <div className="flex h-full items-center">
        <button
          type="button"
          onClick={handleMinimize}
          aria-label={t('titleMinimize')}
          className="flex h-[36px] w-[46px] items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={handleToggleMaximize}
          aria-label={maximized ? t('titleRestore') : t('titleMaximize')}
          className="flex h-[36px] w-[46px] items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
        >
          {maximized ? <Copy className="h-3 w-3" /> : <Square className="h-3 w-3" />}
        </button>
        <button
          type="button"
          onClick={handleClose}
          aria-label={t('titleClose')}
          title={t('titleMinimizeToTray')}
          className="flex h-[36px] w-[46px] items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-[#c42b1c] hover:text-white"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </header>
  );
}
