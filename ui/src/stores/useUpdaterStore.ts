import { create } from 'zustand';
import {
  checkForUpdate,
  downloadAndInstallUpdate,
  listenUpdaterProgress,
  type UpdateCheckResult,
  type UpdateProgressPayload,
} from '@/lib/tauri';

export type UpdaterStatus =
  | 'idle'
  | 'checking'
  | 'available'
  | 'downloading'
  | 'verifying'
  | 'installing'
  | 'upToDate'
  | 'error';

interface UpdaterState {
  status: UpdaterStatus;
  updateInfo: UpdateCheckResult | null;
  progress: UpdateProgressPayload | null;
  error: string | null;
  check: (silent?: boolean) => Promise<void>;
  installUpdate: () => Promise<void>;
}

function errorMessage(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e && typeof e === 'object' && 'message' in e) return String((e as { message: unknown }).message);
  return 'Unknown error';
}

export const useUpdaterStore = create<UpdaterState>((set, get) => ({
  status: 'idle',
  updateInfo: null,
  progress: null,
  error: null,

  check: async (silent = false) => {
    const { status } = get();
    if (status === 'checking' || status === 'downloading' || status === 'verifying' || status === 'installing') {
      return;
    }
    set({ status: 'checking', error: null });
    try {
      const info = await checkForUpdate();
      set({ updateInfo: info, status: info.updateAvailable ? 'available' : 'upToDate' });
    } catch (e) {
      if (silent) {
        set({ status: 'idle', error: null });
      } else {
        set({ status: 'error', error: errorMessage(e) });
      }
    }
  },

  installUpdate: async () => {
    const { updateInfo, status } = get();
    if (status === 'downloading' || status === 'verifying' || status === 'installing') return;
    if (!updateInfo?.installerUrl || !updateInfo.installerName) {
      set({ status: 'error', error: 'NO_INSTALLER' });
      return;
    }
    set({ status: 'downloading', error: null, progress: null });
    const unlisten = await listenUpdaterProgress((p) => {
      set({ progress: p, status: p.phase });
    });
    try {
      await downloadAndInstallUpdate(
        updateInfo.installerUrl,
        updateInfo.installerName,
        updateInfo.checksumUrl,
      );
    } catch (e) {
      set({ status: 'available', progress: null, error: errorMessage(e) });
    } finally {
      unlisten();
    }
  },
}));
