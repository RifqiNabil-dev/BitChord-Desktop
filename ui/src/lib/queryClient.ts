import { QueryClient, type Query } from '@tanstack/react-query';

const DEFAULT_GC_TIME_MS = 5 * 60_000;

/**
 * Per-prefix soft caps for inactive (unmounted) queries so long browsing sessions
 * never grow the JS heap unboundedly even within the 5–10 minute `gcTime` window.
 * Active/observed queries (`getObserversCount() > 0`) are never evicted.
 */
const INACTIVE_FAMILY_CAPS: Record<string, number> = {
  'search-suggestions': 12,
  'search-tracks': 8,
  'search-catalog': 8,
  'album-detail': 12,
  'artist-detail': 10,
  'playlist-tracks': 10,
  'browse-category': 10,
  lyrics: 12,
  'apple-artist-art': 16,
  'apple-album-artwork': 16,
};

const MAX_TOTAL_INACTIVE_QUERIES = 64;

function queryLastTouchedAt(query: Query): number {
  return Math.max(query.state.dataUpdatedAt, query.state.errorUpdatedAt);
}

export function createAppQueryClient(): QueryClient {
  const client = new QueryClient({
    defaultOptions: {
      queries: {
        gcTime: DEFAULT_GC_TIME_MS,
        refetchOnWindowFocus: false,
        retry: 1,
      },
    },
  });

  const cache = client.getQueryCache();
  let isPruning = false;

  cache.subscribe((event) => {
    if (isPruning) return;
    if (event.type !== 'added' && event.type !== 'observerRemoved') return;

    isPruning = true;
    try {
      const allQueries = cache.getAll();
      const inactiveByFamily = new Map<string, Query[]>();
      const allInactive: Query[] = [];

      for (const query of allQueries) {
        if (query.getObserversCount() > 0) continue;
        allInactive.push(query);
        const prefix = typeof query.queryKey[0] === 'string' ? query.queryKey[0] : '';
        if (prefix in INACTIVE_FAMILY_CAPS) {
          const bucket = inactiveByFamily.get(prefix);
          if (bucket) {
            bucket.push(query);
          } else {
            inactiveByFamily.set(prefix, [query]);
          }
        }
      }

      const removed = new Set<Query>();

      for (const [prefix, queries] of inactiveByFamily) {
        const cap = INACTIVE_FAMILY_CAPS[prefix];
        if (queries.length <= cap) continue;
        queries.sort((a, b) => queryLastTouchedAt(a) - queryLastTouchedAt(b));
        const excess = queries.length - cap;
        for (let i = 0; i < excess; i++) {
          const target = queries[i];
          cache.remove(target);
          removed.add(target);
        }
      }

      const remainingInactive = allInactive.filter((q) => !removed.has(q));
      if (remainingInactive.length > MAX_TOTAL_INACTIVE_QUERIES) {
        remainingInactive.sort((a, b) => queryLastTouchedAt(a) - queryLastTouchedAt(b));
        const excess = remainingInactive.length - MAX_TOTAL_INACTIVE_QUERIES;
        for (let i = 0; i < excess; i++) {
          cache.remove(remainingInactive[i]);
        }
      }
    } finally {
      isPruning = false;
    }
  });

  return client;
}
