import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { getCurrentWindow } from '@tauri-apps/api/window';
import '@fontsource-variable/dm-sans';
import { isTauriRuntime } from '@/lib/tauri';
import '@/styles/global.css';

function isMiniplayerWindow(): boolean {
  if (typeof window === 'undefined') return false;
  const params = new URLSearchParams(window.location.search);
  if (params.get('window') === 'miniplayer') return true;
  if (isTauriRuntime()) {
    try {
      return getCurrentWindow().label === 'miniplayer';
    } catch {
      return false;
    }
  }
  return false;
}

const rootEl = document.getElementById('root')!;
const root = createRoot(rootEl);

if (isMiniplayerWindow()) {
  document.documentElement.setAttribute('data-window', 'miniplayer');
  void import('@/components/MiniPlayerWindow').then(({ MiniPlayerWindow }) => {
    root.render(
      <StrictMode>
        <MiniPlayerWindow />
      </StrictMode>,
    );
  });
} else {
  void import('@/MainAppRoot').then(({ MainAppRoot }) => {
    root.render(
      <StrictMode>
        <MainAppRoot />
      </StrictMode>,
    );
  });
}
