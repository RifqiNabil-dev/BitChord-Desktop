import { Disc3, ListOrdered, Mic2, Trash2, X } from 'lucide-react';
import { LyricsView } from '@/components/LyricsView';
import { sizedArtwork } from '@/lib/artwork';
import { formatTimeMs, type QueueTier, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface IndexedTrack {
  track: Track;
  index: number;
}

export function QueueListView({ compact = false }: { compact?: boolean }) {
  const queue = usePlayerStore((s) => s.queue);
  const jumpToQueue = usePlayerStore((s) => s.jumpToQueue);
  const removeFromQueue = usePlayerStore((s) => s.removeFromQueue);
  const clearManualQueue = usePlayerStore((s) => s.clearManualQueue);

  const curIdx = queue.currentIndex ?? -1;
  const currentTrack = curIdx >= 0 ? queue.tracks[curIdx] : null;
  const upcoming: IndexedTrack[] = queue.tracks
    .map((track, index) => ({ track, index }))
    .filter(({ index }) => index > curIdx);

  const byTier = (tier: QueueTier) => upcoming.filter((item) => item.track.queueTier === tier);
  const userQueue = byTier('USER_QUEUE');
  const contextQueue = byTier('CONTEXT');
  const autoplayQueue = byTier('AUTOPLAY');

  const renderRow = ({ track, index }: IndexedTrack) => (
    <div
      key={track.queueEntryId ?? `${track.videoId}-${index}`}
      onClick={() => jumpToQueue(index)}
      className="group flex cursor-pointer items-center gap-2.5 rounded-[7px] px-2 py-1.5 transition-colors hover:bg-[var(--tracklistHoverColor)]"
    >
      <div className="h-9 w-9 shrink-0 overflow-hidden rounded-[5px] bg-[var(--systemQuaternary)]">
        {track.thumbnailUrl ? (
          <img
            src={sizedArtwork(track.thumbnailUrl, 60) ?? track.thumbnailUrl}
            alt={track.title}
            referrerPolicy="no-referrer"
            className="h-full w-full object-cover"
          />
        ) : (
          <div className="flex h-full w-full items-center justify-center">
            <Disc3 className="h-4 w-4 text-[var(--systemTertiary)]" />
          </div>
        )}
      </div>

      <div className="min-w-0 flex-1">
        <div className="truncate text-[13px] font-semibold text-[var(--systemPrimary)]">
          {track.title}
        </div>
        <div className="truncate text-[11px] text-[var(--systemSecondary)]">{track.artist}</div>
      </div>

      {track.queueEntryId ? (
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            removeFromQueue(track.queueEntryId!);
          }}
          aria-label={`Remove ${track.title} from queue`}
          className="rounded p-1 text-[var(--systemTertiary)] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/10 hover:text-[var(--systemRed)]"
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      ) : (
        <span className="tabular-nums text-[11px] text-[var(--systemTertiary)]">
          {track.durationMs ? formatTimeMs(track.durationMs) : ''}
        </span>
      )}
    </div>
  );

  return (
    <div className={`no-scrollbar h-full overflow-y-auto ${compact ? 'px-3 py-3' : 'px-5 py-4'} space-y-5`}>
      {/* Now Playing */}
      {currentTrack && (
        <section className="space-y-1.5">
          <div className="px-2 text-[11px] font-semibold tracking-wider text-[var(--systemTertiary)] uppercase">
            Now Playing
          </div>
          <div className="flex items-center gap-2.5 rounded-[8px] bg-[var(--navSidebarSelectedState)] px-2 py-2">
            <div className="h-10 w-10 shrink-0 overflow-hidden rounded-[5px] bg-[var(--systemQuaternary)]">
              {currentTrack.thumbnailUrl ? (
                <img
                  src={sizedArtwork(currentTrack.thumbnailUrl, 60) ?? currentTrack.thumbnailUrl}
                  alt={currentTrack.title}
                  referrerPolicy="no-referrer"
                  className="h-full w-full object-cover"
                />
              ) : (
                <div className="flex h-full w-full items-center justify-center">
                  <Disc3 className="h-4 w-4 text-[var(--keyColor)]" />
                </div>
              )}
            </div>
            <div className="min-w-0 flex-1">
              <div className="truncate text-[13px] font-semibold text-[var(--keyColor)]">
                {currentTrack.title}
              </div>
              <div className="truncate text-[11px] text-[var(--systemSecondary)]">
                {currentTrack.artist}
              </div>
            </div>
          </div>
        </section>
      )}

      {/* Tier 1: User Queue */}
      {userQueue.length > 0 && (
        <section className="space-y-1">
          <div className="flex items-center justify-between px-2">
            <span className="text-[11px] font-semibold tracking-wider text-[var(--systemTertiary)] uppercase">
              Up Next · User Queue ({userQueue.length})
            </span>
            <button
              type="button"
              onClick={clearManualQueue}
              className="text-[12px] font-semibold text-[var(--keyColor)] hover:underline"
            >
              Clear
            </button>
          </div>
          <div className="space-y-0.5">{userQueue.map(renderRow)}</div>
        </section>
      )}

      {/* Tier 2: Context */}
      {contextQueue.length > 0 && (
        <section className="space-y-1">
          <div className="px-2 text-[11px] font-semibold tracking-wider text-[var(--systemTertiary)] uppercase">
            Playing From Context ({contextQueue.length})
          </div>
          <div className="space-y-0.5">{contextQueue.map(renderRow)}</div>
        </section>
      )}

      {/* Tier 3: Autoplay */}
      {autoplayQueue.length > 0 && (
        <section className="space-y-1">
          <div className="px-2 text-[11px] font-semibold tracking-wider text-[var(--systemTertiary)] uppercase">
            Autoplay Radio ({autoplayQueue.length})
          </div>
          <div className="space-y-0.5">{autoplayQueue.map(renderRow)}</div>
        </section>
      )}

      {!currentTrack && upcoming.length === 0 && (
        <div className="flex flex-col items-center justify-center py-16 text-center text-[var(--systemTertiary)]">
          <ListOrdered className="mb-3 h-8 w-8 opacity-50" />
          <div className="text-[14px] font-semibold text-[var(--systemSecondary)]">Queue is Empty</div>
          <div className="mt-1 text-[12px]">
            Use Play Next or Add to Queue on any track to build your 3-tier timeline.
          </div>
        </div>
      )}
    </div>
  );
}

export function RightSidePanel() {
  const sidePanel = usePlayerStore((s) => s.sidePanel);
  const setSidePanel = usePlayerStore((s) => s.setSidePanel);

  if (!sidePanel) return null;

  return (
    <aside
      className="glass-surface z-20 flex w-[var(--sidepanel-width)] shrink-0 flex-col border-y-0 border-r-0"
      aria-label={sidePanel === 'lyrics' ? 'Lyrics panel' : 'Up Next queue panel'}
    >
      <div className="flex h-12 shrink-0 items-center justify-between border-b border-[var(--labelDivider)] px-3">
        <div className="flex items-center gap-1 rounded-full bg-[var(--systemQuinary)] p-0.5">
          <button
            type="button"
            onClick={() => setSidePanel('lyrics')}
            className={`flex items-center gap-1.5 rounded-full px-3 py-1 text-[12px] font-semibold transition-colors ${
              sidePanel === 'lyrics'
                ? 'bg-[var(--navSidebarSelectedState)] text-[var(--systemPrimary)]'
                : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            <Mic2 className="h-3.5 w-3.5" />
            <span>Lyrics</span>
          </button>
          <button
            type="button"
            onClick={() => setSidePanel('queue')}
            className={`flex items-center gap-1.5 rounded-full px-3 py-1 text-[12px] font-semibold transition-colors ${
              sidePanel === 'queue'
                ? 'bg-[var(--navSidebarSelectedState)] text-[var(--systemPrimary)]'
                : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
            }`}
          >
            <ListOrdered className="h-3.5 w-3.5" />
            <span>Up Next</span>
          </button>
        </div>

        <button
          type="button"
          onClick={() => setSidePanel(null)}
          aria-label="Close side panel"
          className="rounded-full p-1.5 text-[var(--systemSecondary)] hover:bg-white/10 hover:text-[var(--systemPrimary)]"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="min-h-0 flex-1 overflow-hidden">
        {sidePanel === 'lyrics' ? <LyricsView variant="panel" /> : <QueueListView compact />}
      </div>
    </aside>
  );
}
