import { useEffect, useRef, useState } from 'react';
import type {
  HlsConfig,
  Loader,
  LoaderCallbacks,
  LoaderConfiguration,
  LoaderContext,
  LoaderStats,
} from 'hls.js';
import { fetchAppleMedia } from '@/lib/tauri';

/** `true` while the window/tab is visible (video is unmounted while minimized to tray). */
function usePageVisible(): boolean {
  const [visible, setVisible] = useState(() => !document.hidden);
  useEffect(() => {
    const onChange = () => setVisible(!document.hidden);
    document.addEventListener('visibilitychange', onChange);
    return () => document.removeEventListener('visibilitychange', onChange);
  }, []);
  return visible;
}

function isAppleMediaUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw);
    if (parsed.protocol !== 'https:') return false;
    const host = parsed.hostname.toLowerCase();
    return host.endsWith('.apple.com') || host.endsWith('.mzstatic.com');
  } catch {
    return false;
  }
}

function extractCodecsAttribute(infLine: string): string | null {
  const match = /CODECS="([^"]+)"/i.exec(infLine);
  return match ? match[1] : null;
}

function extractResolutionAttribute(infLine: string): { width: number; height: number } | null {
  const match = /RESOLUTION=(\d+)x(\d+)/i.exec(infLine);
  if (!match) return null;
  const width = Number(match[1]);
  const height = Number(match[2]);
  return Number.isFinite(width) && Number.isFinite(height) ? { width, height } : null;
}

function extractBandwidthAttribute(infLine: string): number {
  const match = /(?:^|[:,])BANDWIDTH=(\d+)/i.exec(infLine);
  if (!match) return Number.MAX_SAFE_INTEGER;
  const bw = Number(match[1]);
  return Number.isFinite(bw) ? bw : Number.MAX_SAFE_INTEGER;
}

interface AvcHlsVariant {
  uri: string;
  dim: number | null;
  bandwidth: number;
}

function pickBalancedAvcVariant(variants: AvcHlsVariant[]): AvcHlsVariant {
  const preferred = variants.filter((v) => v.dim !== null && v.dim >= 600 && v.dim <= 960);
  if (preferred.length > 0) {
    preferred.sort((a, b) => (a.dim! - b.dim!) || (a.bandwidth - b.bandwidth));
    return preferred[0];
  }
  const sorted = [...variants].sort((a, b) => {
    const distA = a.dim !== null ? Math.abs(a.dim - 768) : Number.MAX_SAFE_INTEGER;
    const distB = b.dim !== null ? Math.abs(b.dim - 768) : Number.MAX_SAFE_INTEGER;
    return (distA - distB) || (a.bandwidth - b.bandwidth);
  });
  return sorted[0];
}

const DIRECT_MP4_CACHE_LIMIT = 100;
const directMp4Cache = new Map<string, string | null>();

function setDirectMp4Cache(masterUrl: string, resolvedUrl: string | null): void {
  if (directMp4Cache.has(masterUrl)) {
    directMp4Cache.delete(masterUrl);
  } else if (directMp4Cache.size >= DIRECT_MP4_CACHE_LIMIT) {
    const oldestKey = directMp4Cache.keys().next().value;
    if (oldestKey !== undefined) {
      directMp4Cache.delete(oldestKey);
    }
  }
  directMp4Cache.set(masterUrl, resolvedUrl);
}

/**
 * Resolves an Apple Music HLS master `.m3u8` URL to its underlying unencrypted single-file
 * H.264 (`.mp4`) URL when the selected AVC media playlist references one `.mp4` via
 * `#EXT-X-MAP` / `#EXT-X-BYTERANGE`. Returns `null` for multi-file or encrypted playlists.
 */
async function resolveDirectAppleMp4(masterUrl: string): Promise<string | null> {
  if (!isAppleMediaUrl(masterUrl)) return null;
  if (directMp4Cache.has(masterUrl)) {
    return directMp4Cache.get(masterUrl) ?? null;
  }

  try {
    const masterBuf = await fetchAppleMedia(masterUrl);
    const masterText = new TextDecoder().decode(masterBuf);
    if (!masterText.includes('#EXT-X-STREAM-INF')) {
      setDirectMp4Cache(masterUrl, null);
      return null;
    }

    const masterLines = masterText.split(/\r?\n/);
    const avcVariants: AvcHlsVariant[] = [];

    for (let i = 0; i < masterLines.length; i++) {
      const trimmed = masterLines[i].trim();
      if (trimmed.startsWith('#EXT-X-I-FRAME-STREAM-INF:')) {
        continue;
      }
      if (!trimmed.startsWith('#EXT-X-STREAM-INF:')) {
        continue;
      }

      let uriIndex = i + 1;
      while (uriIndex < masterLines.length && masterLines[uriIndex].trim() === '') {
        uriIndex++;
      }
      if (uriIndex >= masterLines.length) break;

      const uri = masterLines[uriIndex].trim();
      i = uriIndex;

      const codecs = extractCodecsAttribute(trimmed);
      if (!codecs || !isAvcCodecString(codecs)) continue;

      const res = extractResolutionAttribute(trimmed);
      avcVariants.push({
        uri,
        dim: res ? Math.max(res.width, res.height) : null,
        bandwidth: extractBandwidthAttribute(trimmed),
      });
    }

    if (avcVariants.length === 0) {
      setDirectMp4Cache(masterUrl, null);
      return null;
    }

    const chosen = pickBalancedAvcVariant(avcVariants);
    let subUrl: string;
    try {
      subUrl = new URL(chosen.uri, masterUrl).href;
    } catch {
      setDirectMp4Cache(masterUrl, null);
      return null;
    }
    if (!isAppleMediaUrl(subUrl)) {
      setDirectMp4Cache(masterUrl, null);
      return null;
    }

    const subBuf = await fetchAppleMedia(subUrl);
    const subText = new TextDecoder().decode(subBuf);
    const subLines = subText.split(/\r?\n/);
    const mediaUris: string[] = [];

    for (const line of subLines) {
      const trimmed = line.trim();
      if (!trimmed) continue;

      if (trimmed.startsWith('#EXT-X-KEY:')) {
        const methodMatch = /METHOD=([^,\s]+)/i.exec(trimmed);
        if (!methodMatch || methodMatch[1].toUpperCase() !== 'NONE') {
          setDirectMp4Cache(masterUrl, null);
          return null;
        }
        continue;
      }

      if (trimmed.startsWith('#EXT-X-MAP:')) {
        const uriMatch = /URI="([^"]+)"/i.exec(trimmed);
        if (uriMatch) {
          mediaUris.push(uriMatch[1]);
        }
        continue;
      }

      if (trimmed.startsWith('#')) continue;
      mediaUris.push(trimmed);
    }

    if (mediaUris.length === 0) {
      setDirectMp4Cache(masterUrl, null);
      return null;
    }

    let resolvedMp4Url: string | null = null;
    for (const rawUri of mediaUris) {
      let parsed: URL;
      try {
        parsed = new URL(rawUri, subUrl);
      } catch {
        setDirectMp4Cache(masterUrl, null);
        return null;
      }

      const href = parsed.href;
      if (resolvedMp4Url === null) {
        if (!/\.mp4$/i.test(parsed.pathname) || !isAppleMediaUrl(href)) {
          setDirectMp4Cache(masterUrl, null);
          return null;
        }
        resolvedMp4Url = href;
      } else if (href !== resolvedMp4Url) {
        setDirectMp4Cache(masterUrl, null);
        return null;
      }
    }

    setDirectMp4Cache(masterUrl, resolvedMp4Url);
    return resolvedMp4Url;
  } catch {
    return null;
  }
}

function isAvcCodecString(codecs: string): boolean {
  const parts = codecs
    .split(',')
    .map((p) => p.trim().toLowerCase())
    .filter(Boolean);
  if (parts.length === 0) return false;
  const hasAvc = parts.some((p) => p.startsWith('avc1.') || p.startsWith('avc3.'));
  const hasHevcOrDv = parts.some(
    (p) =>
      p.startsWith('hvc1') ||
      p.startsWith('hev1') ||
      p.startsWith('dvh1') ||
      p.startsWith('dvhe'),
  );
  return hasAvc && !hasHevcOrDv;
}

function isMediaSourceCodecSupported(codecs: string): boolean {
  if (typeof MediaSource === 'undefined' || typeof MediaSource.isTypeSupported !== 'function') {
    return true;
  }
  return MediaSource.isTypeSupported(`video/mp4;codecs="${codecs}"`);
}

/**
 * Filters Apple Music's multivariant HLS master playlist so Windows WebView2 prefers
 * H.264 (`avc1`) variants verified via `MediaSource.isTypeSupported(...)` and never stalls
 * on HEVC Main 10 (`hvc1`/`hev1`) or Dolby Vision tracks when AVC renditions exist.
 */
function filterAppleHlsMasterPlaylist(manifest: string): string {
  if (!manifest.includes('#EXT-X-STREAM-INF')) return manifest;

  const lines = manifest.split(/\r?\n/);
  const headerLines: string[] = [];
  const variants: Array<{ inf: string; uri: string; codecs: string | null }> = [];

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const trimmed = line.trim();
    if (trimmed.startsWith('#EXT-X-I-FRAME-STREAM-INF:')) {
      // Trick-play I-frame playlists are unused for looping motion covers and may list HEVC.
      continue;
    }
    if (trimmed.startsWith('#EXT-X-STREAM-INF:')) {
      let uriIndex = i + 1;
      while (uriIndex < lines.length && lines[uriIndex].trim() === '') {
        uriIndex++;
      }
      if (uriIndex < lines.length) {
        const uri = lines[uriIndex].trim();
        variants.push({
          inf: trimmed,
          uri,
          codecs: extractCodecsAttribute(trimmed),
        });
        i = uriIndex;
      }
      continue;
    }
    headerLines.push(line);
  }

  if (variants.length === 0) return manifest;

  const supportedAvc = variants.filter(
    (v) => v.codecs !== null && isAvcCodecString(v.codecs) && isMediaSourceCodecSupported(v.codecs),
  );
  const chosen =
    supportedAvc.length > 0
      ? supportedAvc
      : variants.filter((v) => v.codecs === null || isMediaSourceCodecSupported(v.codecs));

  if (chosen.length === 0 || chosen.length === variants.length) {
    return manifest;
  }

  const out = [...headerLines];
  for (const variant of chosen) {
    out.push(variant.inf, variant.uri);
  }
  return out.join('\n');
}

function createEmptyLoaderStats(): LoaderStats {
  return {
    aborted: false,
    loaded: 0,
    retry: 0,
    total: 0,
    chunkCount: 0,
    bwEstimate: 0,
    loading: { start: 0, first: 0, end: 0 },
    parsing: { start: 0, end: 0 },
    buffering: { start: 0, first: 0, end: 0 },
  };
}

/**
 * Custom `hls.js` loader that routes Apple Music CDN manifests and fMP4 byte-range segments
 * through the strictly allowlisted `fetch_apple_media` Tauri command (eliminating WebView2
 * CORS `OPTIONS` preflight failures) and filters master playlists to supported H.264 levels.
 */
class AppleHlsLoader implements Loader<LoaderContext> {
  context: LoaderContext | null = null;
  stats: LoaderStats = createEmptyLoaderStats();
  private callbacks: LoaderCallbacks<LoaderContext> | null = null;
  private abortController: AbortController | null = null;

  constructor(_config: HlsConfig) {
    // Config accepted per hls.js LoaderConstructor signature.
  }

  destroy(): void {
    this.abort();
    this.context = null;
    this.callbacks = null;
  }

  abort(): void {
    if (this.abortController) {
      this.abortController.abort();
      this.abortController = null;
    }
    if (!this.stats.aborted) {
      this.stats.aborted = true;
      if (this.callbacks?.onAbort && this.context) {
        this.callbacks.onAbort(this.stats, this.context, null);
      }
    }
  }

  load(
    context: LoaderContext,
    _config: LoaderConfiguration,
    callbacks: LoaderCallbacks<LoaderContext>,
  ): void {
    this.context = context;
    this.callbacks = callbacks;
    this.stats = createEmptyLoaderStats();
    this.stats.loading.start = performance.now();

    const controller = new AbortController();
    this.abortController = controller;

    const rangeHeader =
      context.rangeEnd && context.rangeEnd > (context.rangeStart ?? 0)
        ? `bytes=${context.rangeStart ?? 0}-${context.rangeEnd - 1}`
        : undefined;

    const fetchPromise: Promise<ArrayBuffer> = isAppleMediaUrl(context.url)
      ? fetchAppleMedia(context.url, rangeHeader)
      : (async () => {
          const headers: Record<string, string> = { ...(context.headers ?? {}) };
          if (rangeHeader) headers.Range = rangeHeader;
          const resp = await fetch(context.url, { headers, signal: controller.signal });
          if (!resp.ok) {
            throw new Error(`HTTP ${resp.status}`);
          }
          return resp.arrayBuffer();
        })();

    void fetchPromise
      .then((buffer) => {
        if (this.stats.aborted || controller.signal.aborted) return;
        const now = performance.now();
        this.stats.loading.first = now;
        this.stats.loading.end = now;
        this.stats.loaded = buffer.byteLength;
        this.stats.total = buffer.byteLength;
        this.stats.chunkCount = 1;

        const data: string | ArrayBuffer =
          context.responseType === 'arraybuffer'
            ? buffer
            : filterAppleHlsMasterPlaylist(new TextDecoder().decode(buffer));

        callbacks.onSuccess({ url: context.url, data }, this.stats, context, null);
      })
      .catch((err: unknown) => {
        if (this.stats.aborted || controller.signal.aborted) return;
        const text = err instanceof Error ? err.message : String(err);
        callbacks.onError({ code: 0, text }, context, null, this.stats);
      });
  }
}

interface MotionArtworkProps {
  /** MP4 or HLS (.m3u8) animated cover URL. */
  src: string | null | undefined;
  poster?: string | null;
  /** Enable only while the surface is open AND audio is playing. */
  active: boolean;
  className?: string;
}

/**
 * Apple Music animated artwork. The `<video>` element is only mounted while `active`
 * and the window is visible; on unmount the source is released so RAM/GPU return to
 * baseline immediately.
 */
export function MotionArtwork({ src, poster, active, className }: MotionArtworkProps) {
  const pageVisible = usePageVisible();
  const shouldPlay = Boolean(src) && active && pageVisible;
  if (!shouldPlay || !src) return null;
  return <MotionVideo key={src} src={src} poster={poster} className={className} />;
}

function MotionVideo({
  src,
  poster,
  className,
}: {
  src: string;
  poster?: string | null;
  className?: string;
}) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const nativePlaybackRef = useRef(false);
  const [ready, setReady] = useState(false);
  const [failed, setFailed] = useState(false);
  const isHls = /\.m3u8(\?|$)/i.test(src);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    let cancelled = false;
    let hls: { stopLoad: () => void; detachMedia: () => void; destroy: () => void } | null = null;
    nativePlaybackRef.current = false;

    const start = () => {
      void video.play().catch(() => undefined);
    };

    const teardownHls = () => {
      if (hls) {
        hls.stopLoad();
        hls.detachMedia();
        hls.destroy();
        hls = null;
      }
    };

    if (!isHls) {
      nativePlaybackRef.current = true;
      video.src = src;
      start();
    } else {
      void (async () => {
        const directMp4Url = await resolveDirectAppleMp4(src);
        if (cancelled) return;

        if (directMp4Url) {
          nativePlaybackRef.current = true;
          video.src = directMp4Url;
          start();
          return;
        }

        try {
          const { default: Hls } = await import('hls.js');
          if (cancelled) return;

          if (!Hls.isSupported()) {
            if (video.canPlayType('application/vnd.apple.mpegurl') !== '') {
              nativePlaybackRef.current = true;
              video.src = src;
              start();
            } else {
              console.warn('[MotionArtwork] HLS is not supported; falling back to static poster');
              setFailed(true);
            }
            return;
          }

          let recoveredMedia = false;
          const instance = new Hls({
            capLevelToPlayerSize: true,
            maxBufferLength: 8,
            maxMaxBufferLength: 12,
            backBufferLength: 0,
            // Disable blob Web Workers for strict CSP compatibility; Apple's fMP4 HLS uses
            // pass-through remuxing so main-thread overhead is negligible.
            enableWorker: false,
            loader: AppleHlsLoader,
          });
          hls = instance;

          instance.on(Hls.Events.MANIFEST_PARSED, (_event, data) => {
            if (cancelled) return;
            // Extra guard: if any AVC level is present alongside unsupported codecs, pin to AVC.
            const avcIndex = data.levels.findIndex(
              (lvl) =>
                typeof lvl.videoCodec === 'string' &&
                isAvcCodecString(lvl.videoCodec) &&
                isMediaSourceCodecSupported(lvl.videoCodec),
            );
            if (avcIndex >= 0) {
              const hasNonAvc = data.levels.some(
                (lvl) => typeof lvl.videoCodec === 'string' && !isAvcCodecString(lvl.videoCodec),
              );
              if (hasNonAvc) {
                instance.currentLevel = avcIndex;
              }
            }
            start();
          });

          instance.on(Hls.Events.ERROR, (_event, data) => {
            if (!data.fatal || cancelled) return;
            if (data.type === Hls.ErrorTypes.MEDIA_ERROR && !recoveredMedia) {
              recoveredMedia = true;
              instance.recoverMediaError();
              return;
            }
            console.warn(
              '[MotionArtwork] Fatal HLS error; falling back to static poster:',
              data.type,
              data.details,
            );
            teardownHls();
            setFailed(true);
          });

          instance.loadSource(src);
          instance.attachMedia(video);
        } catch (err: unknown) {
          if (!cancelled) {
            console.warn('[MotionArtwork] Failed to load hls.js:', err);
            setFailed(true);
          }
        }
      })();
    }

    return () => {
      cancelled = true;
      nativePlaybackRef.current = false;
      teardownHls();
      video.pause();
      video.removeAttribute('src');
      video.srcObject = null;
      video.load();
    };
  }, [src, isHls]);

  if (failed) return null;

  return (
    <video
      ref={videoRef}
      autoPlay
      loop
      muted
      playsInline
      disablePictureInPicture
      preload="auto"
      poster={poster ?? undefined}
      onPlaying={() => setReady(true)}
      onError={(e) => {
        if (nativePlaybackRef.current) {
          const mediaError = e.currentTarget.error;
          console.warn(
            '[MotionArtwork] Native video playback error; falling back to static poster:',
            mediaError ? `code=${mediaError.code} ${mediaError.message}`.trim() : 'unknown',
          );
          setFailed(true);
        }
      }}
      aria-hidden="true"
      className={`${className ?? ''} transition-opacity duration-500 ${ready ? 'opacity-100' : 'opacity-0'}`}
    />
  );
}
