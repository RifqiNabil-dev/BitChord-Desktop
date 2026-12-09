import { useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Copy, Minus, Square, X } from 'lucide-react';
import { isTauriRuntime } from '@/lib/tauri';

export function TitleBar() {
  const [maximized, setMaximized] = useState(false);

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
      className="flex h-9 shrink-0 items-center justify-between border-b border-[var(--labelDivider)] pl-4 select-none"
    >
      <div data-tauri-drag-region className="flex items-center gap-2 text-xs font-semibold tracking-tight text-[var(--systemSecondary)]">
        <span className="inline-block h-2 w-2 rounded-full bg-[var(--keyColor)]" />
        <span>BitChord</span>
      </div>

      <div className="flex h-full items-center">
        <button
          type="button"
          onClick={handleMinimize}
          aria-label="Minimize"
          className="flex h-full w-11 items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={handleToggleMaximize}
          aria-label={maximized ? 'Restore' : 'Maximize'}
          className="flex h-full w-11 items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
        >
          {maximized ? <Copy className="h-3 w-3" /> : <Square className="h-3 w-3" />}
        </button>
        <button
          type="button"
          onClick={handleClose}
          aria-label="Close"
          className="flex h-full w-11 items-center justify-center text-[var(--systemSecondary)] transition-colors hover:bg-[#c42b1c] hover:text-white"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </header>
  );
}
