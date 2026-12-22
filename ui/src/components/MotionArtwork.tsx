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

/** Tracks `prefers-reduced-motion: reduce` live. */
function useReducedMotion(): boolean {
  const [reduced, setReduced] = useState(
    () => typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  );
  useEffect(() => {
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    const onChange = () => setReduced(mq.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);
  return reduced;
}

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
 * Apple Music animated artwork. The `<video>` element is only mounted while `active`,
 * motion is allowed and the window is visible; on unmount the source is released so
 * RAM/GPU return to baseline immediately.
 */
export function MotionArtwork({ src, poster, active, className }: MotionArtworkProps) {
  const reducedMotion = useReducedMotion();
  const pageVisible = usePageVisible();
  const shouldPlay = Boolean(src) && active && !reducedMotion && pageVisible;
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
  const [ready, setReady] = useState(false);
  const [failed, setFailed] = useState(false);
  const isHls = /\.m3u8(\?|$)/i.test(src);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    let cancelled = false;
    let hls: { stopLoad: () => void; detachMedia: () => void; destroy: () => void } | null = null;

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

    if (!isHls || video.canPlayType('application/vnd.apple.mpegurl')) {
      video.src = src;
      start();
    } else {
      void import('hls.js')
        .then(({ default: Hls }) => {
          if (cancelled || !Hls.isSupported()) return;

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
        })
        .catch((err: unknown) => {
          if (!cancelled) {
            console.warn('[MotionArtwork] Failed to load hls.js:', err);
            setFailed(true);
          }
        });
    }

    return () => {
      cancelled = true;
      teardownHls();
      video.pause();
      video.removeAttribute('src');
      video.srcObject = null;
      video.load();
    };
  }, [src]);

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
      onError={() => {
        if (!isHls) {
          console.warn('[MotionArtwork] Video element error; falling back to static poster');
          setFailed(true);
        }
      }}
      aria-hidden="true"
      className={`${className ?? ''} transition-opacity duration-500 ${ready ? 'opacity-100' : 'opacity-0'}`}
    />
  );
}
