import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Copy, Minus, Square, X } from 'lucide-react';
import logoImg from '@/assets/logo.png';
import { useI18n } from '@/lib/i18n';
import { isTauriRuntime } from '@/lib/tauri';

export function TitleBar() {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);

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
