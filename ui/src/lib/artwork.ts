/**
 * Standard square sizes cached by YouTube Music's `googleusercontent.com` CDN.
 * Snapping to these sizes avoids HTTP 429 throttling on uncached custom dimensions.
 */
const SQUARE_SIZES = [60, 120, 226, 544, 1200];
export const HIGHEST_SQUARE_SIZE = 1200;

const RESIZABLE_CDN = /googleusercontent\.com|ggpht\.com/;

/** Rewrites a Google CDN thumbnail URL to an exact square pixel size. */
export function artworkAtPixels(url: string, px: number): string {
  if (!RESIZABLE_CDN.test(url)) return url;
  return `${url.replace(/=[^/=]*$/, '')}=w${px}-h${px}-l90-rj`;
}

/** Picks the smallest standard cached YouTube Music CDN size >= cssPx * devicePixelRatio. */
export function sizedArtwork(url: string | null | undefined, cssPx: number): string | null {
  if (!url) return null;
  if (!RESIZABLE_CDN.test(url)) return url;
  const dpr = Math.min(typeof window === 'undefined' ? 2 : window.devicePixelRatio || 1, 3);
  const needed = cssPx * dpr;
  const size = SQUARE_SIZES.find((s) => s >= needed) ?? HIGHEST_SQUARE_SIZE;
  return artworkAtPixels(url, size);
}

/** Requests the crisp 1200x1200 variant for Full-Screen Now Playing. */
export function highestArtwork(url: string | null | undefined): string | null {
  if (!url) return null;
  return artworkAtPixels(url, HIGHEST_SQUARE_SIZE);
}
