import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export interface IpcError {
  code: string;
  message: string;
}

export interface AppInfo {
  name: string;
  coreVersion: string;
  innertubeClientVersion: string;
  installedAddons: number;
}

export interface ArtistRef {
  name: string;
  browseId: string | null;
}

export type QueueTier = 'USER_QUEUE' | 'CONTEXT' | 'AUTOPLAY';
export type RepeatMode = 'off' | 'all' | 'one';
export type SearchFilter = 'all' | 'songs' | 'albums' | 'artists' | 'playlists' | 'library';

export interface MoodCategory {
  title: string;
  color: string;
  browseId: string;
  params: string | null;
  thumbnailUrl?: string | null;
}

export interface MoodCategoryGroup {
  title: string;
  items: MoodCategory[];
}

export interface Track {
  videoId: string;
  title: string;
  artist: string;
  artists: ArtistRef[];
  albumId: string | null;
  albumName: string | null;
  durationMs: number | null;
  thumbnailUrl: string | null;
  isVideo: boolean;
  isExplicit: boolean | null;
  queueTier: QueueTier;
  queueEntryId: string | null;
  playbackSource: string | null;
}

export interface QueueTimeline {
  tracks: Track[];
  currentIndex: number | null;
  repeatMode: RepeatMode;
  shuffleEnabled: boolean;
  autoplayEnabled: boolean;
  playingFrom: string | null;
}

export type CatalogItemKind = 'song' | 'album' | 'artist' | 'playlist';

export interface CatalogItem {
  kind: CatalogItemKind;
  id: string;
  title: string;
  subtitle: string;
  artists: ArtistRef[];
  albumId: string | null;
  albumName: string | null;
  thumbnailUrl: string | null;
  durationMs: number | null;
  isExplicit: boolean;
  isVideo?: boolean;
}

export interface CatalogShelf {
  title: string;
  layout: string;
  items: CatalogItem[];
}

export interface AlbumDetail {
  id: string;
  title: string;
  subtitle: string;
  meta: string;
  description: string | null;
  thumbnailUrl: string | null;
  artists: ArtistRef[];
  isExplicit: boolean;
  tracks: Track[];
  moreShelves: CatalogShelf[];
}

export interface ArtistDetail {
  id: string;
  name: string;
  description: string | null;
  heroImage: string | null;
  audience: string | null;
  topSongs: Track[];
  shelves: CatalogShelf[];
}

export interface SearchCatalogResult {
  tracks: Track[];
  albums: CatalogItem[];
  artists: CatalogItem[];
  playlists?: CatalogItem[];
}

export interface SearchSuggestionQuery {
  text: string;
  typed: string;
  rest: string;
}

export interface SearchSuggestions {
  queries: SearchSuggestionQuery[];
  items: CatalogItem[];
}

export interface BrowseCategoryPage {
  title: string;
  shelves: CatalogShelf[];
  tracks: Track[];
}

export interface HomeShelf {
  title: string;
  tracks: Track[];
  items?: CatalogItem[];
  layout?: string;
}

export interface HomeFeed {
  shelves: HomeShelf[];
  continuation: string | null;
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

export interface ProgressPayload {
  positionMs: number;
  durationMs: number;
}

export interface VolumePayload {
  volume: number;
  muted: boolean;
}

export interface PlayVideoIdResponse {
  track: Track;
  audioFormat: AudioFormatInfo;
}

export interface AudioOutputDevice {
  name: string;
  isDefault: boolean;
  sampleRateHz: number | null;
  channels: number | null;
}

export type LocalSourceKind = 'local' | 'smb' | 'webDav';

export interface LocalFolder {
  id: string;
  kind: LocalSourceKind;
  name: string;
  path: string;
  username: string | null;
  hasPassword: boolean;
  enabled: boolean;
  lastScannedAt: number | null;
  trackCount: number;
  createdAt: number;
  updatedAt: number;
}

export interface NetworkShareConfig {
  kind: LocalSourceKind;
  name?: string | null;
  path: string;
  username?: string | null;
  password?: string | null;
}

export interface LocalTrack {
  id: string;
  folderId: string;
  sourceKind: LocalSourceKind;
  filePath: string;
  title: string;
  artist: string;
  album: string | null;
  trackNumber: number | null;
  durationMs: number | null;
  codec: string | null;
  sampleRateHz: number | null;
  bitDepth: number | null;
  channels: number | null;
  bitrateKbps: number | null;
  fileSize: number | null;
  modifiedAt: number | null;
  artworkDataUrl: string | null;
  indexedAt: number;
}

export interface LocalLibrarySettings {
  filterNonMusicAudio: boolean;
}

export interface LocalScanSummary {
  foldersScanned: number;
  tracksIndexed: number;
  tracksFilteredOut: number;
  errors: string[];
}

export const VALID_UI_ZOOM_LEVELS = [70, 80, 90, 100, 110, 120, 130] as const;
export type UiZoomLevel = (typeof VALID_UI_ZOOM_LEVELS)[number];
export type AppLanguage = 'id' | 'en';

export interface UiContentPreferences {
  preferMusicOnly: boolean;
  hideRecents: boolean;
  hideVideosFromHome: boolean;
  hideTopPicks: boolean;
  hideMoods: boolean;
  uiZoomPercent: number;
  blurUnfocusedLyrics: boolean;
  appLanguage: AppLanguage;
  shareListeningActivity: boolean;
  appleArtistArt: boolean;
  appleAnimatedArtwork: boolean;
}

export const DEFAULT_UI_CONTENT_PREFERENCES: UiContentPreferences = {
  preferMusicOnly: true,
  hideRecents: false,
  hideVideosFromHome: false,
  hideTopPicks: false,
  hideMoods: false,
  uiZoomPercent: 100,
  blurUnfocusedLyrics: true,
  appLanguage: 'en',
  shareListeningActivity: true,
  appleArtistArt: true,
  appleAnimatedArtwork: true,
};

/* Apple Music public metadata (editorial artist art + animated artwork) */

export interface AppleArtistArt {
  artistName: string;
  appleUrl?: string | null;
  photoUrl?: string | null;
  logoUrl?: string | null;
  accentColor?: string | null;
}

export interface AppleAlbumArtwork {
  albumTitle: string;
  artistName: string;
  appleUrl?: string | null;
  /** MP4 or HLS (.m3u8) motion cover. */
  animatedVideoUrl?: string | null;
  posterUrl?: string | null;
  accentColor?: string | null;
}

/* Listen Together */

export type ListenTogetherState =
  | { status: 'disconnected'; error?: string | null }
  | { status: 'connecting' }
  | { status: 'hosting'; roomCode: string; participants: number }
  | { status: 'joined'; roomCode: string; hostName: string; participants: number };

export interface ListenTogetherRelayConfig {
  customUrl: string | null;
  effectiveUrl: string;
}

export const CANONICAL_LYRICS_SOURCE_IDS = [
  'LRC_RED',
  'BINI_LYRICS',
  'BETTER_LYRICS',
  'BETTER_LYRICS_PORTATO',
  'LYRICS_PLUS',
  'UNISON',
  'YOUTUBE_TRANSCRIPT',
  'YOUTUBE_MUSIC',
  'KUGOU',
  'LRCLIB',
  'GENIUS',
] as const;

export type LyricsSourceId = (typeof CANONICAL_LYRICS_SOURCE_IDS)[number];

export interface LyricsSourceConfig {
  id: LyricsSourceId;
  enabled: boolean;
}

export interface LyricsSourcesConfig {
  sources: LyricsSourceConfig[];
}

export const DEFAULT_LYRICS_SOURCES_CONFIG: LyricsSourcesConfig = {
  sources: CANONICAL_LYRICS_SOURCE_IDS.map((id) => ({ id, enabled: true })),
};

export function localSourceLabel(kind: LocalSourceKind): string {
  switch (kind) {
    case 'smb':
      return 'SMB Network';
    case 'webDav':
      return 'WebDAV';
    default:
      return 'Local Music';
  }
}

export function localTrackToTrack(t: LocalTrack): Track {
  return {
    videoId: t.id,
    title: t.title,
    artist: t.artist,
    artists: [{ name: t.artist, browseId: null }],
    albumId: null,
    albumName: t.album,
    durationMs: t.durationMs,
    thumbnailUrl: t.artworkDataUrl,
    isVideo: false,
    isExplicit: null,
    queueTier: 'CONTEXT',
    queueEntryId: null,
    playbackSource: localSourceLabel(t.sourceKind),
  };
}

export type EqPreset = 'flat' | 'bassBoost' | 'vocal' | 'treble' | 'custom';

export const EQ_BAND_LABELS = ['60Hz', '150Hz', '400Hz', '1kHz', '2.4kHz', '6kHz', '15kHz'] as const;

export const EQ_PRESET_GAINS: Record<Exclude<EqPreset, 'custom'>, number[]> = {
  flat: [0, 0, 0, 0, 0, 0, 0],
  bassBoost: [6, 4.5, 2, 0, -0.5, 0.5, 1],
  vocal: [-2, -1, 2, 4, 3.5, 1.5, -1],
  treble: [-1, -0.5, 0, 1, 3, 5, 6],
};

export interface DspSettings {
  crossfadeSeconds: number;
  loudnessNormalizationEnabled: boolean;
  skipSilenceEnabled: boolean;
  balance: number;
  eqEnabled: boolean;
  eqPreset: EqPreset;
  eqBandsDb: number[];
  outputDeviceName: string | null;
}

export const DEFAULT_DSP_SETTINGS: DspSettings = {
  crossfadeSeconds: 0,
  loudnessNormalizationEnabled: false,
  skipSilenceEnabled: false,
  balance: 0,
  eqEnabled: false,
  eqPreset: 'flat',
  eqBandsDb: [0, 0, 0, 0, 0, 0, 0],
  outputDeviceName: null,
};

export const DEFAULT_DISCORD_CLIENT_ID = '1543679166967193620';

export interface DiscordRpcSettings {
  enabled: boolean;
  showLosslessBadge: boolean;
  clearOnPause: boolean;
  clientId: string | null;
}

export type DiscordRpcStatus = 'connected' | 'disconnected' | 'disabled';

export interface ReplayArtistStat {
  artist: string;
  playCount: number;
  minutesListened: number;
  totalDurationMs: number;
  thumbnailUrl: string | null;
}

export interface ReplaySongStat {
  videoId: string;
  title: string;
  artist: string;
  album: string | null;
  thumbnailUrl: string | null;
  playCount: number;
  minutesListened: number;
  totalDurationMs: number;
}

export interface ReplayAlbumStat {
  album: string;
  artist: string;
  thumbnailUrl: string | null;
  playCount: number;
  minutesListened: number;
  totalDurationMs: number;
}

export interface ReplayStats {
  year: number;
  isDecemberSeason: boolean;
  hasHistory: boolean;
  totalPlays: number;
  totalMinutesListened: number;
  totalDurationMs: number;
  topArtists: ReplayArtistStat[];
  topSongs: ReplaySongStat[];
  topAlbums: ReplayAlbumStat[];
}

export interface BackupImportSummary {
  playbackHistoryCount: number;
  playlistsCount: number;
  playlistTracksCount: number;
  addonsCount: number;
  appSettingsCount: number;
}

export interface AddonCapabilityFlags {
  allowDownloads: boolean;
  checkValidLossless: boolean;
  bitchordAuth: boolean;
}

export interface AddonQualityOption {
  value?: string | number | boolean | null;
  label?: string | number | boolean | null;
}

export interface AddonConfig {
  id: string;
  name: string;
  baseUrl: string;
  version: string;
  description: string;
  enabled: boolean;
  priority: number;
  capabilities: AddonCapabilityFlags;
  qualityOptionsJson: string;
  pickedQuality: string | null;
}

export type AddonResolutionMode = 'beforePlay' | 'manualOnDemand' | 'disabled';

export interface LyricSyllable {
  text: string;
  startMs: number;
  endMs: number;
}

export interface LyricLine {
  text: string;
  startMs: number | null;
  endMs: number | null;
  syllables: LyricSyllable[];
  isBacking: boolean;
  agent: string | null;
}

export type LyricSyncType = 'wordSynced' | 'lineSynced' | 'plain';

export interface LyricDocument {
  provider: string;
  syncType: LyricSyncType;
  lines: LyricLine[];
  rawTtml: string | null;
}

export interface FetchLyricsRequest {
  title: string;
  artist: string;
  album?: string | null;
  durationMs?: number | null;
  videoId?: string | null;
  isrc?: string | null;
}

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface BackdropTrio {
  deep: RgbColor;
  prim: RgbColor;
  acc: RgbColor;
}

export interface PaletteColors {
  colors: RgbColor[];
  hexColors: string[];
  backdrop: BackdropTrio;
}

export interface YouTubeAuthStatus {
  signedIn: boolean;
  accountId: string | null;
  displayName: string | null;
  email: string | null;
  avatarUrl: string | null;
  authUser: string;
}

export interface YouTubeAccountSummary {
  accountId: string;
  displayName: string | null;
  email: string | null;
  avatarUrl: string | null;
  authUser: string;
  isActive: boolean;
  updatedAt: number;
}

export interface SpotifyAuthStatus {
  signedIn: boolean;
  accountId: string | null;
  displayName: string | null;
  email: string | null;
  avatarUrl: string | null;
}

export interface SpotifyPlaylist {
  id: string;
  remoteBrowseId: string;
  name: string;
  description: string;
  owner: string | null;
  imageUrl: string | null;
  trackCount: number | null;
  isLikedSongs: boolean;
  syncedLocalPlaylistId: string | null;
  syncedTrackCount: number | null;
  lastSyncedAt: number | null;
}

export interface SpotifySyncProgress {
  spotifyPlaylistId: string;
  title: string;
  completed: number;
  total: number;
  matched: number;
}

export interface SpotifySyncSummary {
  playlistId: string;
  remoteBrowseId: string;
  title: string;
  thumbnailUrl: string | null;
  totalTracks: number;
  matchedTracks: number;
  unmatchedTracks: number;
}

export interface LocalPlaylist {
  id: string;
  title: string;
  description: string;
  remoteBrowseId: string | null;
  thumbnailUrl: string | null;
  trackCount: number;
  createdAt: number;
  updatedAt: number;
}

export const FALLBACK_BACKDROP: BackdropTrio = {
  deep: { r: 0x12, g: 0x12, b: 0x16 },
  prim: { r: 0x29, g: 0x29, b: 0x30 },
  acc: { r: 0x47, g: 0x47, b: 0x54 },
};

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function formatAudioBadge(format: AudioFormatInfo | null): string {
  if (!format) return 'Ready';
  if (format.isLossless) {
    if (format.bitDepth && format.sampleRateHz) {
      const khz = (format.sampleRateHz / 1000).toFixed(1).replace(/\.0$/, '');
      return `${format.codec.toUpperCase()} ${format.bitDepth}-bit/${khz}kHz`;
    }
    return format.isHiRes ? `Hi-Res ${format.codec.toUpperCase()}` : `${format.codec.toUpperCase()} Lossless`;
  }
  if (format.codec.toLowerCase() === 'opus') {
    if (format.sampleRateHz) {
      const khz = (format.sampleRateHz / 1000).toFixed(1).replace(/\.0$/, '');
      return `Opus • ${khz} kHz`;
    }
    return 'Opus';
  }
  if (format.bitrateKbps) {
    return `${format.codec.toUpperCase()} ${format.bitrateKbps}kbps`;
  }
  return format.codec.toUpperCase();
}

export function formatTimeMs(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms) || ms < 0) return '0:00';
  const totalSecs = Math.floor(ms / 1000);
  const mins = Math.floor(totalSecs / 60);
  const secs = totalSecs % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
}

export function parseAddonQualityOptions(json: string): Array<{ value: string; label: string }> {
  try {
    const parsed = JSON.parse(json) as AddonQualityOption[];
    if (!Array.isArray(parsed)) return [];
    return parsed
      .map((opt) => {
        const value = opt.value != null ? String(opt.value) : '';
        const label = opt.label != null ? String(opt.label) : value;
        return { value, label };
      })
      .filter((o) => o.value.length > 0);
  } catch {
    return [];
  }
}

export function extractErrorMessage(err: unknown): string {
  if (typeof err === 'string') return err;
  if (err && typeof err === 'object') {
    const e = err as Partial<IpcError> & { message?: string };
    if (e.code && e.message) return `${e.code}: ${e.message}`;
    if (e.message) return e.message;
  }
  return 'Unexpected error occurred';
}

/* ── IPC Commands ─────────────────────────────────────────────────────────── */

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

export async function getHomeFeed(): Promise<HomeFeed> {
  if (!isTauriRuntime()) {
    return { shelves: [], continuation: null };
  }
  return invoke<HomeFeed>('get_home_feed');
}

export async function getHomeFeedContinuation(continuation: string): Promise<HomeFeed> {
  if (!isTauriRuntime() || !continuation.trim()) {
    return { shelves: [], continuation: null };
  }
  return invoke<HomeFeed>('get_home_feed_continuation', { continuation });
}

export async function getMoodsAndGenres(): Promise<MoodCategoryGroup[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return invoke<MoodCategoryGroup[]>('get_moods_and_genres');
}

export async function getExploreFeed(): Promise<CatalogShelf[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return invoke<CatalogShelf[]>('get_explore_feed');
}

export async function getBrowseCategory(
  browseId: string,
  params?: string | null,
  title?: string | null,
): Promise<BrowseCategoryPage> {
  if (!isTauriRuntime()) {
    return { title: title ?? 'Browse', shelves: [], tracks: [] };
  }
  return invoke<BrowseCategoryPage>('get_browse_category', {
    browseId,
    params: params ?? null,
    title: title ?? null,
  });
}

export async function getSearchSuggestions(query: string): Promise<SearchSuggestions> {
  if (!isTauriRuntime() || !query.trim()) {
    return { queries: [], items: [] };
  }
  return invoke<SearchSuggestions>('get_search_suggestions', { query });
}

export async function searchTracks(query: string, filter: SearchFilter = 'songs'): Promise<Track[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  return invoke<Track[]>('search_tracks', { query, filter });
}

export async function searchCatalog(
  query: string,
  filter: SearchFilter = 'all',
): Promise<SearchCatalogResult> {
  if (!isTauriRuntime()) {
    return { tracks: [], albums: [], artists: [], playlists: [] };
  }
  return invoke<SearchCatalogResult>('search_catalog', { query, filter });
}

export async function getAlbumDetail(browseId: string): Promise<AlbumDetail> {
  if (!isTauriRuntime()) {
    return {
      id: browseId,
      title: 'Album Preview',
      subtitle: 'Album',
      meta: '',
      description: null,
      thumbnailUrl: null,
      artists: [],
      isExplicit: false,
      tracks: [],
      moreShelves: [],
    };
  }
  return invoke<AlbumDetail>('get_album_detail', { browseId });
}

export async function getArtistDetail(browseId: string): Promise<ArtistDetail> {
  if (!isTauriRuntime()) {
    return {
      id: browseId,
      name: 'Artist Preview',
      description: null,
      heroImage: null,
      audience: null,
      topSongs: [],
      shelves: [],
    };
  }
  return invoke<ArtistDetail>('get_artist_detail', { browseId });
}

export async function playContext(
  tracks: Track[],
  startIndex: number,
  shuffle = false,
  sourceTitle?: string,
  outputSupportsLossless = true,
): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) {
    return {
      codec: 'FLAC',
      sampleRateHz: 96000,
      bitDepth: 24,
      bitrateKbps: 2800,
      channels: 2,
      sourceName: 'Browser Preview',
      isLossless: true,
      isHiRes: true,
    };
  }
  return invoke<AudioFormatInfo | null>('play_context', {
    tracks,
    startIndex,
    shuffle,
    sourceTitle: sourceTitle ?? null,
    outputSupportsLossless,
  });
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

export async function playTrack(track: Track, outputSupportsLossless = true): Promise<AudioFormatInfo> {
  if (!isTauriRuntime()) {
    return {
      codec: 'FLAC',
      sampleRateHz: 96000,
      bitDepth: 24,
      bitrateKbps: 2800,
      channels: 2,
      sourceName: 'Browser Preview',
      isLossless: true,
      isHiRes: true,
    };
  }
  return invoke<AudioFormatInfo>('play_track', { track, outputSupportsLossless });
}

export async function playVideoId(videoId: string): Promise<PlayVideoIdResponse> {
  return invoke<PlayVideoIdResponse>('play_video_id', { videoId });
}

export async function togglePlayback(): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('toggle_playback');
}

export async function seekTo(positionMs: number): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('seek_to', { positionMs: Math.max(0, Math.round(positionMs)) });
}

export async function setVolume(volume: number): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('set_volume', { volume: Math.min(1, Math.max(0, volume)) });
}

export async function setMuted(muted: boolean): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('set_muted', { muted });
}

export async function setCrossfadeSeconds(seconds: number): Promise<PlaybackState> {
  if (!isTauriRuntime()) return getPlaybackState();
  return invoke<PlaybackState>('set_crossfade_seconds', { seconds: Math.min(12, Math.max(0, seconds)) });
}

export async function getQueue(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) {
    return {
      tracks: [],
      currentIndex: null,
      repeatMode: 'off',
      shuffleEnabled: false,
      autoplayEnabled: true,
      playingFrom: null,
    };
  }
  return invoke<QueueTimeline>('get_queue');
}

export async function enqueueNext(track: Track): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('enqueue_next', { track });
}

export async function enqueueEnd(track: Track): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('enqueue_end', { track });
}

export async function removeQueueItem(queueEntryId: string): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('remove_queue_item', { queueEntryId });
}

export async function clearUserQueue(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('clear_user_queue');
}

export async function setRepeatMode(mode: RepeatMode): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('set_repeat_mode', { mode });
}

let previewShuffleEnabled = false;

export async function toggleShuffle(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) {
    const q = await getQueue();
    previewShuffleEnabled = !previewShuffleEnabled;
    return { ...q, shuffleEnabled: previewShuffleEnabled };
  }
  return invoke<QueueTimeline>('toggle_shuffle');
}

export async function setAutoplayEnabled(enabled: boolean): Promise<QueueTimeline> {
  if (!isTauriRuntime()) {
    const q = await getQueue();
    return { ...q, autoplayEnabled: enabled };
  }
  return invoke<QueueTimeline>('set_autoplay_enabled', { enabled });
}

export async function refreshAutoplayQueue(): Promise<QueueTimeline> {
  if (!isTauriRuntime()) return getQueue();
  return invoke<QueueTimeline>('refresh_autoplay_queue');
}

export async function playNextTrack(): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AudioFormatInfo | null>('play_next_track');
}

export async function playPreviousTrack(): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AudioFormatInfo | null>('play_previous_track');
}

export async function jumpToQueueIndex(index: number): Promise<AudioFormatInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AudioFormatInfo | null>('jump_to_queue_index', { index });
}

export async function fetchLyrics(request: FetchLyricsRequest): Promise<LyricDocument | null> {
  if (!isTauriRuntime()) return null;
  return invoke<LyricDocument | null>('fetch_lyrics', { request });
}

export async function extractTrackPalette(artworkUrl: string): Promise<PaletteColors> {
  if (!isTauriRuntime()) {
    return {
      colors: [FALLBACK_BACKDROP.deep, FALLBACK_BACKDROP.prim, FALLBACK_BACKDROP.acc],
      hexColors: ['#121216', '#292930', '#474754'],
      backdrop: FALLBACK_BACKDROP,
    };
  }
  return invoke<PaletteColors>('extract_track_palette', { artworkUrl });
}

export async function listAddons(): Promise<AddonConfig[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AddonConfig[]>('list_addons');
}

export async function installAddon(manifestUrl: string): Promise<AddonConfig> {
  return invoke<AddonConfig>('install_addon', { manifestUrl });
}

export async function toggleAddon(addonId: string, enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return enabled;
  return invoke<boolean>('toggle_addon', { addonId, enabled });
}

export async function reorderAddons(orderedIds: string[]): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('reorder_addons', { orderedIds });
}

export async function removeAddon(addonId: string): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('remove_addon', { addonId });
}

export async function setAddonQuality(addonId: string, quality: string | null): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('set_addon_quality', { addonId, quality });
}

export async function getAddonResolutionMode(): Promise<AddonResolutionMode> {
  if (!isTauriRuntime()) return 'beforePlay';
  return invoke<AddonResolutionMode>('get_addon_resolution_mode');
}

export async function setAddonResolutionMode(
  mode: AddonResolutionMode,
): Promise<AddonResolutionMode> {
  if (!isTauriRuntime()) return mode;
  return invoke<AddonResolutionMode>('set_addon_resolution_mode', { mode });
}

export async function upgradeCurrentTrackToLossless(
  outputSupportsLossless = true,
): Promise<AudioFormatInfo> {
  if (!isTauriRuntime()) {
    return {
      codec: 'FLAC',
      sampleRateHz: 96000,
      bitDepth: 24,
      bitrateKbps: 2800,
      channels: 2,
      sourceName: 'Browser Preview',
      isLossless: true,
      isHiRes: true,
    };
  }
  return invoke<AudioFormatInfo>('upgrade_current_track_to_lossless', {
    outputSupportsLossless,
  });
}

export async function switchCurrentTrackToYoutube(): Promise<AudioFormatInfo> {
  if (!isTauriRuntime()) {
    return {
      codec: 'AAC',
      sampleRateHz: 44100,
      bitDepth: null,
      bitrateKbps: 130,
      channels: 2,
      sourceName: 'YouTube Music (Preview)',
      isLossless: false,
      isHiRes: false,
    };
  }
  return invoke<AudioFormatInfo>('switch_current_track_to_youtube');
}

export async function openYouTubeLogin(addAccount = false): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('open_youtube_login', { addAccount });
}

export async function getYouTubeAuthStatus(): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
      authUser: '0',
    };
  }
  return invoke<YouTubeAuthStatus>('get_youtube_auth_status');
}

export async function listYouTubeAccounts(): Promise<YouTubeAccountSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<YouTubeAccountSummary[]>('list_youtube_accounts');
}

export async function switchYouTubeAccount(accountId: string): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return getYouTubeAuthStatus();
  }
  return invoke<YouTubeAuthStatus>('switch_youtube_account', { accountId });
}

export async function removeYouTubeAccount(accountId: string): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return getYouTubeAuthStatus();
  }
  return invoke<YouTubeAuthStatus>('remove_youtube_account', { accountId });
}

export async function logoutYouTube(): Promise<YouTubeAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
      authUser: '0',
    };
  }
  return invoke<YouTubeAuthStatus>('logout_youtube');
}

export async function openSpotifyLogin(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('open_spotify_login');
}

export async function getSpotifyAuthStatus(): Promise<SpotifyAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
    };
  }
  return invoke<SpotifyAuthStatus>('get_spotify_auth_status');
}

export async function logoutSpotify(): Promise<SpotifyAuthStatus> {
  if (!isTauriRuntime()) {
    return {
      signedIn: false,
      accountId: null,
      displayName: null,
      email: null,
      avatarUrl: null,
    };
  }
  return invoke<SpotifyAuthStatus>('logout_spotify');
}

export async function listSpotifyPlaylists(): Promise<SpotifyPlaylist[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SpotifyPlaylist[]>('list_spotify_playlists');
}

export async function syncSpotifyPlaylist(params: {
  spotifyPlaylistId: string;
  title?: string | null;
  description?: string | null;
  thumbnailUrl?: string | null;
}): Promise<SpotifySyncSummary> {
  if (!isTauriRuntime()) {
    return {
      playlistId: `local:playlist:preview-${params.spotifyPlaylistId}`,
      remoteBrowseId:
        params.spotifyPlaylistId === 'liked'
          ? 'spotify:liked'
          : `spotify:playlist:${params.spotifyPlaylistId}`,
      title: params.title ?? 'Spotify Playlist',
      thumbnailUrl: params.thumbnailUrl ?? null,
      totalTracks: 0,
      matchedTracks: 0,
      unmatchedTracks: 0,
    };
  }
  return invoke<SpotifySyncSummary>('sync_spotify_playlist', {
    spotifyPlaylistId: params.spotifyPlaylistId,
    title: params.title ?? null,
    description: params.description ?? null,
    thumbnailUrl: params.thumbnailUrl ?? null,
  });
}

export async function listLocalPlaylists(): Promise<LocalPlaylist[]> {
  if (!isTauriRuntime()) return [];
  return invoke<LocalPlaylist[]>('list_local_playlists');
}

export async function createLocalPlaylist(params: {
  title: string;
  description?: string | null;
  initialTracks?: Track[];
}): Promise<LocalPlaylist> {
  if (!isTauriRuntime()) {
    const now = Math.floor(Date.now() / 1000);
    const tracks = params.initialTracks ?? [];
    return {
      id: `local:playlist:preview-${now}`,
      title: params.title.trim(),
      description: params.description?.trim() ?? '',
      remoteBrowseId: null,
      thumbnailUrl: tracks[0]?.thumbnailUrl ?? null,
      trackCount: tracks.length,
      createdAt: now,
      updatedAt: now,
    };
  }
  return invoke<LocalPlaylist>('create_local_playlist', {
    title: params.title,
    description: params.description ?? null,
    initialTracks: params.initialTracks ?? [],
  });
}

export async function addTrackToLocalPlaylist(
  playlistId: string,
  track: Track,
): Promise<LocalPlaylist> {
  if (!isTauriRuntime()) {
    const now = Math.floor(Date.now() / 1000);
    return {
      id: playlistId,
      title: 'Local Playlist',
      description: '',
      remoteBrowseId: null,
      thumbnailUrl: track.thumbnailUrl,
      trackCount: 1,
      createdAt: now,
      updatedAt: now,
    };
  }
  return invoke<LocalPlaylist>('add_track_to_local_playlist', { playlistId, track });
}

export async function deleteLocalPlaylist(playlistId: string): Promise<boolean> {
  if (!isTauriRuntime()) return true;
  return invoke<boolean>('delete_local_playlist', { playlistId });
}

export async function addTrackToYouTubePlaylist(
  playlistId: string,
  videoId: string,
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('add_track_to_youtube_playlist', { playlistId, videoId });
}

export async function createYouTubePlaylist(params: {
  title: string;
  description?: string | null;
  privacyStatus?: string | null;
  videoIds?: string[];
}): Promise<string> {
  if (!isTauriRuntime()) {
    return `PLpreview_${Date.now()}`;
  }
  return invoke<string>('create_youtube_playlist', {
    title: params.title,
    description: params.description ?? null,
    privacyStatus: params.privacyStatus ?? null,
    videoIds: params.videoIds ?? [],
  });
}

export async function getUserPlaylists(): Promise<CatalogItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CatalogItem[]>('get_user_playlists');
}

export async function getLikedSongs(): Promise<Track[]> {
  if (!isTauriRuntime()) return [];
  return invoke<Track[]>('get_liked_songs');
}

export async function getLibraryAlbums(): Promise<CatalogItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CatalogItem[]>('get_library_albums');
}

export async function getLibraryArtists(): Promise<CatalogItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CatalogItem[]>('get_library_artists');
}

export async function getPlaylistTracks(browseId: string): Promise<Track[]> {
  if (!isTauriRuntime() || !browseId.trim()) return [];
  return invoke<Track[]>('get_playlist_tracks', { browseId });
}

export interface FavoriteStatusPayload {
  videoId: string;
  liked: boolean;
  signedIn: boolean;
}

export interface FavoriteChangedPayload {
  videoId: string;
  liked: boolean;
  signedIn: boolean;
  track: Track | null;
}

export interface FavoritesResyncPayload {
  signedIn: boolean;
  localFavorites: Track[];
}

export async function setTrackLiked(videoId: string, liked: boolean): Promise<void> {
  if (!isTauriRuntime() || !videoId.trim()) return;
  return invoke<void>('set_track_liked', { videoId, liked });
}

export async function getTrackFavoriteStatus(videoId: string): Promise<FavoriteStatusPayload> {
  if (!isTauriRuntime() || !videoId.trim()) {
    return { videoId, liked: false, signedIn: false };
  }
  return invoke<FavoriteStatusPayload>('get_track_favorite_status', { videoId });
}

export async function toggleTrackFavorite(track: Track): Promise<FavoriteChangedPayload> {
  if (!isTauriRuntime()) {
    return { videoId: track.videoId, liked: true, signedIn: false, track };
  }
  return invoke<FavoriteChangedPayload>('toggle_track_favorite', { track });
}

export async function syncLocalFavorites(tracks: Track[], replace = false): Promise<Track[]> {
  if (!isTauriRuntime()) return tracks;
  return invoke<Track[]>('sync_local_favorites', { tracks, replace });
}

export async function openMainFromMiniplayer(closeMiniplayer = true): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>('open_main_from_miniplayer', { closeMiniplayer });
}

let previewDiscordSettings: DiscordRpcSettings = {
  enabled: true,
  showLosslessBadge: true,
  clearOnPause: true,
  clientId: null,
};

export async function getDiscordRpcSettings(): Promise<DiscordRpcSettings> {
  if (!isTauriRuntime()) return { ...previewDiscordSettings };
  return invoke<DiscordRpcSettings>('get_discord_rpc_settings');
}

export async function updateDiscordRpcSettings(
  settings: DiscordRpcSettings,
): Promise<DiscordRpcSettings> {
  if (!isTauriRuntime()) {
    const trimmed = settings.clientId?.trim() ?? '';
    previewDiscordSettings = {
      ...settings,
      clientId: trimmed && trimmed !== DEFAULT_DISCORD_CLIENT_ID ? trimmed : null,
    };
    return { ...previewDiscordSettings };
  }
  return invoke<DiscordRpcSettings>('update_discord_rpc_settings', { settings });
}

export async function getDiscordRpcStatus(): Promise<DiscordRpcStatus> {
  if (!isTauriRuntime()) {
    return previewDiscordSettings.enabled ? 'disconnected' : 'disabled';
  }
  return invoke<DiscordRpcStatus>('get_discord_rpc_status');
}

export async function getReplayStats(year?: number | null): Promise<ReplayStats> {
  if (!isTauriRuntime()) {
    const now = new Date();
    return {
      year: year ?? now.getFullYear(),
      isDecemberSeason: now.getMonth() === 11,
      hasHistory: false,
      totalPlays: 0,
      totalMinutesListened: 0,
      totalDurationMs: 0,
      topArtists: [],
      topSongs: [],
      topAlbums: [],
    };
  }
  return invoke<ReplayStats>('get_replay_stats', { year: year ?? null });
}

export async function exportBackupData(includeAddons = false): Promise<string> {
  if (!isTauriRuntime()) {
    return JSON.stringify(
      {
        version: 1,
        exportedAt: Math.floor(Date.now() / 1000),
        app: 'BitChord Desktop',
        playbackHistory: [],
        playlists: [],
        playlistTracks: [],
        addons: [],
        appSettings: [],
      },
      null,
      2,
    );
  }
  return invoke<string>('export_backup_data', { includeAddons });
}

export async function importBackupData(jsonStr: string): Promise<BackupImportSummary> {
  if (!isTauriRuntime()) {
    const parsed = JSON.parse(jsonStr) as {
      playbackHistory?: unknown[];
      playlists?: unknown[];
      playlistTracks?: unknown[];
      addons?: unknown[];
      appSettings?: unknown[];
    };
    return {
      playbackHistoryCount: parsed.playbackHistory?.length ?? 0,
      playlistsCount: parsed.playlists?.length ?? 0,
      playlistTracksCount: parsed.playlistTracks?.length ?? 0,
      addonsCount: parsed.addons?.length ?? 0,
      appSettingsCount: parsed.appSettings?.length ?? 0,
    };
  }
  return invoke<BackupImportSummary>('import_backup_data', { jsonStr });
}

let browserPreviewDspSettings: DspSettings = { ...DEFAULT_DSP_SETTINGS };

export async function listAudioOutputDevices(): Promise<AudioOutputDevice[]> {
  if (!isTauriRuntime()) {
    return [
      {
        name: 'Speakers (Realtek High Definition Audio)',
        isDefault: true,
        sampleRateHz: 48000,
        channels: 2,
      },
    ];
  }
  return invoke<AudioOutputDevice[]>('list_audio_output_devices');
}

export async function setAudioOutputDevice(deviceName: string | null): Promise<string | null> {
  if (!isTauriRuntime()) {
    browserPreviewDspSettings = {
      ...browserPreviewDspSettings,
      outputDeviceName: deviceName,
    };
    return deviceName;
  }
  return invoke<string | null>('set_audio_output_device', { deviceName });
}

export async function getDspSettings(): Promise<DspSettings> {
  if (!isTauriRuntime()) {
    return { ...browserPreviewDspSettings, eqBandsDb: [...browserPreviewDspSettings.eqBandsDb] };
  }
  return invoke<DspSettings>('get_dsp_settings');
}

export async function updateDspSettings(settings: DspSettings): Promise<DspSettings> {
  if (!isTauriRuntime()) {
    browserPreviewDspSettings = {
      ...settings,
      eqBandsDb: [...settings.eqBandsDb],
    };
    return { ...browserPreviewDspSettings, eqBandsDb: [...browserPreviewDspSettings.eqBandsDb] };
  }
  return invoke<DspSettings>('update_dsp_settings', { settings });
}

/* ── Local Music & Network Sources (SMB / WebDAV) ─────────────────────────── */

let previewLocalFolders: LocalFolder[] = [];
let previewLocalFilterNonMusic = true;

export async function listLocalFolders(): Promise<LocalFolder[]> {
  if (!isTauriRuntime()) return [...previewLocalFolders];
  return invoke<LocalFolder[]>('list_local_folders');
}

export async function addLocalFolder(path: string, name?: string | null): Promise<LocalFolder> {
  if (!isTauriRuntime()) {
    const trimmed = path.trim();
    const now = Math.floor(Date.now() / 1000);
    const kind: LocalSourceKind =
      trimmed.startsWith('\\\\') || trimmed.toLowerCase().startsWith('smb://') ? 'smb' : 'local';
    const folder: LocalFolder = {
      id: `preview_${now}`,
      kind,
      name: name?.trim() || trimmed.split(/[\\/]/).filter(Boolean).pop() || trimmed,
      path: trimmed,
      username: null,
      hasPassword: false,
      enabled: true,
      lastScannedAt: null,
      trackCount: 0,
      createdAt: now,
      updatedAt: now,
    };
    previewLocalFolders = [...previewLocalFolders.filter((f) => f.path !== trimmed), folder];
    return folder;
  }
  return invoke<LocalFolder>('add_local_folder', { path, name: name ?? null });
}

export async function removeLocalFolder(folderId: string): Promise<boolean> {
  if (!isTauriRuntime()) {
    const before = previewLocalFolders.length;
    previewLocalFolders = previewLocalFolders.filter((f) => f.id !== folderId);
    return previewLocalFolders.length < before;
  }
  return invoke<boolean>('remove_local_folder', { folderId });
}

export async function configureNetworkShare(config: NetworkShareConfig): Promise<LocalFolder> {
  if (!isTauriRuntime()) {
    const now = Math.floor(Date.now() / 1000);
    const folder: LocalFolder = {
      id: `preview_net_${now}`,
      kind: config.kind,
      name: config.name?.trim() || config.path.trim(),
      path: config.path.trim(),
      username: config.username?.trim() || null,
      hasPassword: Boolean(config.password && config.password.length > 0),
      enabled: true,
      lastScannedAt: null,
      trackCount: 0,
      createdAt: now,
      updatedAt: now,
    };
    previewLocalFolders = [...previewLocalFolders.filter((f) => f.path !== folder.path), folder];
    return folder;
  }
  return invoke<LocalFolder>('configure_network_share', { config });
}

export async function scanLocalLibrary(folderId?: string | null): Promise<LocalScanSummary> {
  if (!isTauriRuntime()) {
    return {
      foldersScanned: previewLocalFolders.length,
      tracksIndexed: 0,
      tracksFilteredOut: 0,
      errors: [],
    };
  }
  return invoke<LocalScanSummary>('scan_local_library', { folderId: folderId ?? null });
}

export async function getLocalTracks(filterNonMusic?: boolean | null): Promise<LocalTrack[]> {
  if (!isTauriRuntime()) return [];
  return invoke<LocalTrack[]>('get_local_tracks', {
    filterNonMusic: filterNonMusic ?? null,
  });
}

export async function getLocalLibrarySettings(): Promise<LocalLibrarySettings> {
  if (!isTauriRuntime()) {
    return { filterNonMusicAudio: previewLocalFilterNonMusic };
  }
  return invoke<LocalLibrarySettings>('get_local_library_settings');
}

export async function setLocalFilterNonMusic(enabled: boolean): Promise<LocalLibrarySettings> {
  if (!isTauriRuntime()) {
    previewLocalFilterNonMusic = enabled;
    return { filterNonMusicAudio: enabled };
  }
  return invoke<LocalLibrarySettings>('set_local_filter_non_music', { enabled });
}

export async function pickLocalFolder(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>('pick_local_folder');
}

/* ── Content Preferences, Zoom Level & Lyrics Sources ─────────────────────── */

let previewUiContentPreferences: UiContentPreferences = { ...DEFAULT_UI_CONTENT_PREFERENCES };
let previewLyricsSourcesConfig: LyricsSourcesConfig = {
  sources: DEFAULT_LYRICS_SOURCES_CONFIG.sources.map((s) => ({ ...s })),
};

export async function getUiContentPreferences(): Promise<UiContentPreferences> {
  if (!isTauriRuntime()) {
    return { ...previewUiContentPreferences };
  }
  return invoke<UiContentPreferences>('get_ui_content_preferences');
}

export async function updateUiContentPreferences(
  preferences: UiContentPreferences,
): Promise<UiContentPreferences> {
  if (!isTauriRuntime()) {
    previewUiContentPreferences = { ...preferences };
    return { ...previewUiContentPreferences };
  }
  return invoke<UiContentPreferences>('update_ui_content_preferences', { preferences });
}

/* ── Apple Music & Listen Together ───────────────────────────────────────── */

export async function getAppleArtistArt(artistName: string): Promise<AppleArtistArt> {
  if (!isTauriRuntime()) return { artistName };
  return invoke<AppleArtistArt>('get_apple_artist_art', { artistName });
}

export async function getAppleAlbumArtwork(
  albumTitle: string,
  artistName: string,
): Promise<AppleAlbumArtwork> {
  if (!isTauriRuntime()) return { albumTitle, artistName };
  return invoke<AppleAlbumArtwork>('get_apple_album_artwork', { albumTitle, artistName });
}

/**
 * Fetches an allowlisted Apple Music HLS manifest or fMP4 segment via the Tauri backend
 * so WebView2 never stalls on cross-origin `Range` preflights. Falls back to `fetch` in
 * non-Tauri browser previews.
 */
export async function fetchAppleMedia(url: string, range?: string): Promise<ArrayBuffer> {
  if (!isTauriRuntime()) {
    const headers: Record<string, string> = {};
    if (range) headers.Range = range;
    const resp = await fetch(url, { headers });
    if (!resp.ok) {
      throw new Error(`HTTP ${resp.status}`);
    }
    return resp.arrayBuffer();
  }
  return invoke<ArrayBuffer>('fetch_apple_media', {
    url,
    range: range ?? null,
  });
}

let previewListenTogetherRelayUrl: string | null = null;
const PREVIEW_DEFAULT_RELAY_URL =
  (import.meta.env.BITCHORD_DEFAULT_RELAY_URL as string | undefined)?.trim() ||
  'wss://listen.example.com/ws';
const DISCONNECTED_STATE: ListenTogetherState = { status: 'disconnected', error: null };

export async function getListenTogetherState(): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) return DISCONNECTED_STATE;
  return invoke<ListenTogetherState>('get_listen_together_state');
}

export async function getListenTogetherRelayConfig(): Promise<ListenTogetherRelayConfig> {
  if (!isTauriRuntime()) {
    return {
      customUrl: previewListenTogetherRelayUrl,
      effectiveUrl: previewListenTogetherRelayUrl ?? PREVIEW_DEFAULT_RELAY_URL,
    };
  }
  return invoke<ListenTogetherRelayConfig>('get_listen_together_relay_config');
}

export async function createListenTogetherRoom(displayName?: string): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) return { status: 'hosting', roomCode: 'BC-DEMO', participants: 1 };
  return invoke<ListenTogetherState>('create_listen_together_room', { displayName });
}

export async function joinListenTogetherRoom(
  roomCode: string,
  displayName?: string,
): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) {
    return { status: 'joined', roomCode, hostName: 'Preview', participants: 2 };
  }
  return invoke<ListenTogetherState>('join_listen_together_room', { roomCode, displayName });
}

export async function leaveListenTogetherRoom(): Promise<ListenTogetherState> {
  if (!isTauriRuntime()) return DISCONNECTED_STATE;
  return invoke<ListenTogetherState>('leave_listen_together_room');
}

export async function updateListenTogetherRelayUrl(
  relayUrl: string | null,
): Promise<ListenTogetherRelayConfig> {
  if (!isTauriRuntime()) {
    previewListenTogetherRelayUrl = relayUrl?.trim() || null;
    return getListenTogetherRelayConfig();
  }
  return invoke<ListenTogetherRelayConfig>('update_listen_together_relay_url', { relayUrl });
}

export async function listenListenTogetherChanged(
  handler: (state: ListenTogetherState) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<ListenTogetherState>('listen-together://changed', (e) => handler(e.payload));
}

export async function setUiZoomLevel(zoomPercent: number): Promise<number> {
  if (!isTauriRuntime()) {
    previewUiContentPreferences = {
      ...previewUiContentPreferences,
      uiZoomPercent: zoomPercent,
    };
    return zoomPercent;
  }
  return invoke<number>('set_ui_zoom_level', { zoomPercent });
}

export async function getLyricsSourcesConfig(): Promise<LyricsSourcesConfig> {
  if (!isTauriRuntime()) {
    return { sources: previewLyricsSourcesConfig.sources.map((s) => ({ ...s })) };
  }
  return invoke<LyricsSourcesConfig>('get_lyrics_sources_config');
}

export async function updateLyricsSourcesConfig(
  config: LyricsSourcesConfig,
): Promise<LyricsSourcesConfig> {
  if (!isTauriRuntime()) {
    previewLyricsSourcesConfig = {
      sources: config.sources.map((s) => ({ ...s })),
    };
    return { sources: previewLyricsSourcesConfig.sources.map((s) => ({ ...s })) };
  }
  return invoke<LyricsSourcesConfig>('update_lyrics_sources_config', { config });
}

/* ── Tauri Event Listeners ────────────────────────────────────────────────── */

export async function listenPlaybackState(
  handler: (state: PlaybackState) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PlaybackState>('player://state-changed', (e) => handler(e.payload));
}

export async function listenTrackChanged(
  handler: (track: Track | null) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<Track | null>('player://track-changed', (e) => handler(e.payload));
}

export async function listenProgress(
  handler: (payload: ProgressPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<ProgressPayload>('player://progress', (e) => handler(e.payload));
}

export async function listenVolumeChanged(
  handler: (payload: VolumePayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<VolumePayload>('player://volume-changed', (e) => handler(e.payload));
}

export async function listenAudioFormatChanged(
  handler: (format: AudioFormatInfo | null) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<AudioFormatInfo | null>('player://audio-format-changed', (e) => handler(e.payload));
}

export async function listenPaletteChanged(
  handler: (palette: PaletteColors | null) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PaletteColors | null>('player://palette-changed', (e) => handler(e.payload));
}

export async function listenQueueChanged(
  handler: (queue: QueueTimeline) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<QueueTimeline>('player://queue-changed', (e) => handler(e.payload));
}

export async function listenFavoriteChanged(
  handler: (payload: FavoriteChangedPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<FavoriteChangedPayload>('player://favorite-changed', (e) => handler(e.payload));
}

export async function listenFavoritesResync(
  handler: (payload: FavoritesResyncPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<FavoritesResyncPayload>('player://favorites-resync', (e) => handler(e.payload));
}

export async function listenUiPreferencesChanged(
  handler: (prefs: UiContentPreferences) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<UiContentPreferences>('ui://preferences-changed', (e) => handler(e.payload));
}

export async function listenYouTubeAuthChanged(
  handler: (status: YouTubeAuthStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<YouTubeAuthStatus>('auth://youtube-changed', (e) => handler(e.payload));
}

export async function listenSpotifyAuthChanged(
  handler: (status: SpotifyAuthStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SpotifyAuthStatus>('auth://spotify-changed', (e) => handler(e.payload));
}

export async function listenSpotifySyncProgress(
  handler: (progress: SpotifySyncProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SpotifySyncProgress>('spotify://sync-progress', (e) => handler(e.payload));
}

export type AddonFallbackReason = 'addonNetworkFailed' | 'addonNoMatch';

export interface PlaybackNoticePayload {
  kind: string;
  reason: AddonFallbackReason;
  trackVideoId: string;
  trackTitle: string;
  detail: string | null;
}

export async function listenPlaybackNotice(
  handler: (notice: PlaybackNoticePayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PlaybackNoticePayload>('player://playback-notice', (e) => handler(e.payload));
}

export async function listenDiscordRpcStatusChanged(
  handler: (status: DiscordRpcStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<DiscordRpcStatus>('discord://status-changed', (e) => handler(e.payload));
}

/* -- Auto-Updater -- */

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseNotes: string | null;
  releaseUrl: string;
  installerUrl: string | null;
  installerName: string | null;
  checksumUrl: string | null;
}

export interface UpdateProgressPayload {
  phase: 'downloading' | 'verifying' | 'installing';
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
}

export async function checkForUpdate(): Promise<UpdateCheckResult> {
  if (!isTauriRuntime()) {
    return {
      currentVersion: '0.1.0',
      latestVersion: '0.1.0',
      updateAvailable: false,
      releaseNotes: null,
      releaseUrl: '',
      installerUrl: null,
      installerName: null,
      checksumUrl: null,
    };
  }
  return invoke<UpdateCheckResult>('check_for_update');
}

/** Installs the update last returned by `checkForUpdate()`; the backend takes no URLs from the UI. */
export async function downloadAndInstallUpdate(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('download_and_install_update');
}

export async function listenUpdaterProgress(
  handler: (payload: UpdateProgressPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<UpdateProgressPayload>('updater://progress', (e) => handler(e.payload));
}
