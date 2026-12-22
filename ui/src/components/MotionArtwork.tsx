import { useEffect, useRef, useState } from 'react';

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

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    let cancelled = false;
    let hls: { stopLoad: () => void; detachMedia: () => void; destroy: () => void } | null = null;
    const isHls = /\.m3u8(\?|$)/i.test(src);

    const start = () => {
      void video.play().catch(() => undefined);
    };

    if (!isHls || video.canPlayType('application/vnd.apple.mpegurl')) {
      video.src = src;
      start();
    } else {
      void import('hls.js')
        .then(({ default: Hls }) => {
          if (cancelled || !Hls.isSupported()) return;

          const mountHls = (enableWorker: boolean) => {
            let recoveredMedia = false;
            const instance = new Hls({
              capLevelToPlayerSize: true,
              maxBufferLength: 8,
              maxMaxBufferLength: 12,
              backBufferLength: 0,
              enableWorker,
            });
            hls = instance;
            instance.on(Hls.Events.MANIFEST_PARSED, start);
            instance.on(Hls.Events.ERROR, (_event, data) => {
              if (!data.fatal || cancelled) return;
              console.debug('[MotionArtwork] HLS fatal error', data.type, data.details);
              if (data.type === Hls.ErrorTypes.MEDIA_ERROR && !recoveredMedia) {
                recoveredMedia = true;
                instance.recoverMediaError();
                return;
              }
              if (enableWorker) {
                // Retry once without a blob Web Worker if worker creation/transmuxing fails.
                instance.stopLoad();
                instance.detachMedia();
                instance.destroy();
                if (hls === instance) {
                  hls = null;
                }
                mountHls(false);
              }
            });
            instance.loadSource(src);
            instance.attachMedia(video);
          };

          mountHls(true);
        })
        .catch(() => undefined);
    }

    return () => {
      cancelled = true;
      if (hls) {
        hls.stopLoad();
        hls.detachMedia();
        hls.destroy();
        hls = null;
      }
      video.pause();
      video.removeAttribute('src');
      video.srcObject = null;
      video.load();
    };
  }, [src]);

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
      aria-hidden="true"
      className={`${className ?? ''} transition-opacity duration-500 ${ready ? 'opacity-100' : 'opacity-0'}`}
    />
  );
}