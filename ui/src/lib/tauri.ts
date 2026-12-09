import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export interface AppInfo {
  name: string;
  coreVersion: string;
  innertubeClientVersion: string;
  installedAddons: number;
}

export interface AudioFormatInfo {
  codec: string;
  sampleRateHz: number | null;
  bitDepth: number | null;
  bitrateKbps: number | null;
  channels: number | null;
  sourceName: string;
  isLossless: boolean;
  isHiRes: boolean;
}

export interface Track {
  videoId: string;
  title: string;
  artist: string;
  albumName: string | null;
  durationMs: number | null;
  thumbnailUrl: string | null;
}

export type PlaybackStatus = 'playing' | 'paused' | 'buffering' | 'stopped';

export interface PlaybackState {
  status: PlaybackStatus;
  currentTrack: Track | null;
  positionMs: number;
  durationMs: number;
  volume: number;
  muted: boolean;
  crossfadeSeconds: number;
  audioFormat: AudioFormatInfo | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function getAppInfo(): Promise<AppInfo> {
  if (!isTauriRuntime()) {
    return {
      name: 'BitChord (Browser Preview)',
      coreVersion: '0.1.0',
      innertubeClientVersion: '1.20250101.01.00',
      installedAddons: 0,
    };
  }
  return invoke<AppInfo>('get_app_info');
}

export async function getPlaybackState(): Promise<PlaybackState> {
  if (!isTauriRuntime()) {
    return {
      status: 'stopped',
      currentTrack: null,
      positionMs: 0,
      durationMs: 0,
      volume: 1,
      muted: false,
      crossfadeSeconds: 0,
      audioFormat: null,
    };
  }
  return invoke<PlaybackState>('get_playback_state');
}

export async function togglePlayback(): Promise<PlaybackState> {
  if (!isTauriRuntime()) {
    return getPlaybackState();
  }
  return invoke<PlaybackState>('toggle_playback');
}

export async function listenPlaybackState(
  handler: (state: PlaybackState) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<PlaybackState>('player://state-changed', (event) => {
    handler(event.payload);
  });
}
