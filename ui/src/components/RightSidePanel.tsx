import { memo } from 'react';
import { Disc3, Infinity as InfinityIcon, X } from 'lucide-react';
import { LyricsView } from '@/components/LyricsView';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatTimeMs, type QueueTier, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface IndexedTrack {
  track: Track;
  index: number;
}

export const QueueListView = memo(function QueueListView({ compact = false }: { compact?: boolean }) {
  const { t } = useI18n();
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
  const playingFrom = currentTrack?.playbackSource ?? null;

  const renderRow = ({ track, index }: IndexedTrack) => (
    <li
      key={track.queueEntryId ?? `${track.videoId}-${index}`}
      onClick={() => jumpToQueue(index)}
      className="group/row relative grid h-[55px] cursor-pointer grid-cols-[40px_minmax(0,1fr)_40px] items-center gap-x-3 rounded-[6px] px-2.5 [contain:layout_style] hover:bg-[var(--systemQuinary)]"
    >
      <div className="relative size-10">
        <div className="artwork-stroke relative size-10 overflow-hidden rounded-[5px] bg-[var(--genericJoeColor)]">
          {track.thumbnailUrl ? (
            <img
              src={sizedArtwork(track.thumbnailUrl, 60) ?? track.thumbnailUrl}
              alt={track.title}
              referrerPolicy="no-referrer"
              className="size-full object-cover"
            />
          ) : (
            <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
              <Disc3 size={16} />
            </div>
          )}
        </div>
        {track.queueEntryId && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              removeFromQueue(track.queueEntryId!);
            }}
            aria-label={`Remove ${track.title}`}
            className="absolute -top-1.5 -left-1.5 hidden size-[22px] place-items-center rounded-full bg-[var(--opaqueShelfBG)] text-[var(--systemPrimary)] shadow-[0_1px_3px_#0006] group-hover/row:grid"
          >
            <X size={12} strokeWidth={3} />
          </button>
        )}
      </div>

      <div className="flex min-w-0 flex-col text-start">
        <span className="truncate type-body text-[var(--systemPrimary)]">{track.title}</span>
        <span className="truncate type-body text-[var(--systemSecondary)]">{track.artist}</span>
      </div>

      <span className="justify-self-end type-body tabular-nums text-[var(--systemSecondary)]">
        {track.durationMs ? formatTimeMs(track.durationMs) : ''}
      </span>
    </li>
  );

  return (
    <div className="flex h-full flex-col">
      {!compact && (
        <div className="flex items-center gap-2 px-5 pt-5 pb-3">
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <h3 className="type-title-2-emphasized">{t('playerUpNext')}</h3>
            {playingFrom && (
              <p className="truncate type-callout text-[var(--systemSecondary)]">
                {t('queuePlayingFrom', { source: playingFrom })}
              </p>
            )}
          </div>
          {userQueue.length > 0 && (
            <button
              type="button"
              onClick={clearManualQueue}
              className="type-title-3 text-[var(--keyColor)] hover:underline"
            >
              {t('commonClear')}
            </button>
          )}
        </div>
      )}

      {upcoming.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 pb-20 text-center type-callout text-[var(--systemSecondary)]">
          <p className="type-callout-emphasized text-[var(--systemPrimary)]">
            {t('queueEmptyTitle')}
          </p>
          <p>{t('queueEmptyDesc')}</p>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-2.5 pb-[120px]">
          {userQueue.length > 0 && (
            <div className="mb-3">
              {compact && (
                <div className="mx-2.5 mb-1 flex items-center justify-between">
                  <span className="type-callout-emphasized text-[var(--systemSecondary)]">
                    {t('queueUserQueue')}
                  </span>
                  <button
                    type="button"
                    onClick={clearManualQueue}
                    className="type-callout-emphasized text-[var(--keyColor)] hover:underline"
                  >
                    {t('commonClear')}
                  </button>
                </div>
              )}
              <ol className="flex flex-col">{userQueue.map(renderRow)}</ol>
            </div>
          )}

          {contextQueue.length > 0 && (
            <div className="mb-3">
              {userQueue.length > 0 && (
                <h4 className="mx-2.5 mt-3 mb-1 type-callout-emphasized text-[var(--systemSecondary)]">
                  {playingFrom
                    ? t('queueContinueFrom', { source: playingFrom })
                    : t('queueContinuePlaying')}
                </h4>
              )}
              <ol className="flex flex-col">{contextQueue.map(renderRow)}</ol>
            </div>
          )}

          {autoplayQueue.length > 0 && (
            <div className="mt-4">
              <h4 className="mx-2.5 mb-0.5 flex items-center gap-1.5 type-callout-emphasized text-[var(--systemPrimary)]">
                <InfinityIcon size={14} strokeWidth={2.4} /> {t('queueAutoplay')}
              </h4>
              <p className="mx-2.5 mb-2 type-callout text-[var(--systemSecondary)]">
                {t('queueAutoplayDesc')}
              </p>
              <ol className="flex flex-col">{autoplayQueue.map(renderRow)}</ol>
            </div>
          )}
        </div>
      )}
    </div>
  );
});

export const RightSidePanel = memo(function RightSidePanel() {
  const { t } = useI18n();
  const sidePanel = usePlayerStore((s) => s.sidePanel);
  const setSidePanel = usePlayerStore((s) => s.setSidePanel);
  const clearManualQueue = usePlayerStore((s) => s.clearManualQueue);
  const playingFrom = usePlayerStore((s) => s.playback.currentTrack?.playbackSource ?? null);
  const hasUserQueue = usePlayerStore((s) => {
    const cur = s.queue.currentIndex ?? -1;
    return s.queue.tracks.some((t, idx) => idx > cur && t.queueTier === 'USER_QUEUE');
  });

  if (!sidePanel) return null;

  return (
    <aside
      aria-label={sidePanel === 'queue' ? t('playerUpNext') : t('playerLyrics')}
      className="glass-material shadow-glass animate-slide-in absolute inset-y-0 right-0 z-30 flex w-[var(--side-panel-width)] flex-col border-l border-[var(--labelDivider)] will-change-transform [contain:layout_style]"
    >
      <div className="flex shrink-0 items-center justify-between gap-2 px-5 pt-5 pb-3">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <h3 className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {sidePanel === 'queue' ? t('playerUpNext') : t('playerLyrics')}
          </h3>
          {sidePanel === 'queue' && playingFrom && (
            <p className="truncate type-callout text-[var(--systemSecondary)]">
              {t('queuePlayingFrom', { source: playingFrom })}
            </p>
          )}
        </div>

        {sidePanel === 'queue' && hasUserQueue && (
          <button
            type="button"
            onClick={clearManualQueue}
            className="mr-1 type-title-3 text-[var(--keyColor)] hover:underline"
          >
            {t('commonClear')}
          </button>
        )}

        <button
          type="button"
          onClick={() => setSidePanel(null)}
          aria-label={t('queueClosePanel')}
          className="grid size-8 flex-none place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
        >
          <X size={15} strokeWidth={2.2} />
        </button>
      </div>

      <div className="min-h-0 flex-1 overflow-hidden">
        {sidePanel === 'lyrics' ? <LyricsView variant="panel" /> : <QueueListView compact />}
      </div>
    </aside>
  );
});
