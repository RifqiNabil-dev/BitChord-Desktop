import { memo, useCallback, useEffect, useRef, useState } from 'react';
import { Check, Disc3, Infinity as InfinityIcon, MoreHorizontal, RefreshCw, X } from 'lucide-react';
import { LyricsView } from '@/components/LyricsView';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { formatTimeMs, type QueueTier, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface IndexedTrack {
  track: Track;
  index: number;
}

const CROSSFADE_CHOICES = [0, 3, 6, 9, 12] as const;

export const QueueListView = memo(function QueueListView({
  compact = false,
  onClosePanel,
}: {
  compact?: boolean;
  onClosePanel?: () => void;
}) {
  const { t } = useI18n();
  const queue = usePlayerStore((s) => s.queue);
  const crossfadeSeconds = usePlayerStore((s) => s.playback.crossfadeSeconds);
  const jumpToQueue = usePlayerStore((s) => s.jumpToQueue);
  const removeFromQueue = usePlayerStore((s) => s.removeFromQueue);
  const clearManualQueue = usePlayerStore((s) => s.clearManualQueue);
  const setAutoplay = usePlayerStore((s) => s.setAutoplay);
  const refreshAutoplay = usePlayerStore((s) => s.refreshAutoplay);
  const changeCrossfade = usePlayerStore((s) => s.changeCrossfade);

  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement | null>(null);

  const closeMenu = useCallback(() => setMenuOpen(false), []);

  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [menuOpen]);

  const curIdx = queue.currentIndex ?? -1;
  const currentTrack = curIdx >= 0 ? queue.tracks[curIdx] : null;
  const autoplayEnabled = queue.autoplayEnabled ?? true;

  const upcoming: IndexedTrack[] = queue.tracks
    .map((track, index) => ({ track, index }))
    .filter(({ index, track }) => {
      if (index <= curIdx) return false;
      if (track.queueTier === 'AUTOPLAY' && !autoplayEnabled) return false;
      return true;
    });

  const byTier = (tier: QueueTier) => upcoming.filter((item) => item.track.queueTier === tier);
  const userQueue = byTier('USER_QUEUE');
  const contextQueue = byTier('CONTEXT');
  const autoplayQueue = autoplayEnabled ? byTier('AUTOPLAY') : [];

  const playingFrom =
    queue.playingFrom ??
    currentTrack?.playbackSource ??
    currentTrack?.albumName ??
    currentTrack?.title ??
    null;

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
              src={sizedArtwork(track.thumbnailUrl, 80) ?? track.thumbnailUrl}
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
      <div className={`flex shrink-0 items-center gap-2 px-5 pb-3 ${compact ? 'pt-[23px]' : 'pt-5'}`}>
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <h3 className="type-title-2-emphasized text-[var(--systemPrimary)]">Up Next</h3>
          {playingFrom && (
            <p className="truncate type-callout text-[var(--systemSecondary)]">
              Playing from {playingFrom}
            </p>
          )}
        </div>

        {userQueue.length > 0 && (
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
          onClick={() => setAutoplay(!autoplayEnabled)}
          aria-label="AutoPlay"
          aria-pressed={autoplayEnabled}
          title="AutoPlay: keep playing similar music when the queue ends"
          className={`grid size-8 flex-none place-items-center rounded-full transition-colors duration-100 ${
            autoplayEnabled
              ? 'bg-[#fa2d48]/20 text-[#fa2d48] hover:bg-[#fa2d48]/30'
              : 'bg-[var(--systemQuinary)] text-[var(--systemSecondary)] hover:bg-[var(--systemQuaternary)] hover:text-[var(--systemPrimary)]'
          }`}
        >
          <InfinityIcon size={18} strokeWidth={2.2} />
        </button>

        <div ref={menuRef} className="relative flex-none">
          <button
            type="button"
            onClick={() => setMenuOpen((prev) => !prev)}
            aria-label="Playback options"
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            className="grid size-8 flex-none place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors duration-100 hover:bg-[var(--systemQuaternary)]"
          >
            <MoreHorizontal size={18} />
          </button>

          {menuOpen && (
            <div
              role="menu"
              aria-label="Playback options"
              className="glass-material shadow-glass absolute right-0 top-10 z-50 w-48 overflow-hidden rounded-[10px] border border-[var(--labelDivider)] py-1.5"
            >
              <div className="px-3 py-1 text-[11px] font-semibold tracking-wide text-[var(--systemSecondary)] uppercase">
                Crossfade
              </div>
              {CROSSFADE_CHOICES.map((seconds) => {
                const isSelected = Math.round(crossfadeSeconds) === seconds;
                return (
                  <button
                    key={seconds}
                    type="button"
                    role="menuitemradio"
                    aria-checked={isSelected}
                    onClick={() => {
                      closeMenu();
                      void changeCrossfade(seconds);
                    }}
                    className="flex w-full items-center justify-between px-3 py-1.5 text-left type-callout text-[var(--systemPrimary)] hover:bg-[var(--systemQuinary)]"
                  >
                    <span>{seconds === 0 ? 'Off' : `${seconds} seconds`}</span>
                    {isSelected && <Check size={14} className="text-[#fa2d48]" />}
                  </button>
                );
              })}

              {autoplayEnabled && currentTrack && (
                <>
                  <div className="my-1 border-t border-[var(--labelDivider)]" />
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      closeMenu();
                      void refreshAutoplay();
                    }}
                    className="flex w-full items-center gap-2 px-3 py-1.5 text-left type-callout text-[var(--systemPrimary)] hover:bg-[var(--systemQuinary)]"
                  >
                    <RefreshCw size={13} />
                    <span>Refresh AutoPlay</span>
                  </button>
                </>
              )}

              {onClosePanel && (
                <>
                  <div className="my-1 border-t border-[var(--labelDivider)]" />
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      closeMenu();
                      onClosePanel();
                    }}
                    className="flex w-full items-center gap-2 px-3 py-1.5 text-left type-callout text-[var(--systemSecondary)] hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]"
                  >
                    <X size={13} />
                    <span>{t('queueClosePanel')}</span>
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      </div>

      {upcoming.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 pb-20 text-center type-callout text-[var(--systemSecondary)]">
          <p className="type-callout-emphasized text-[var(--systemPrimary)]">Nothing in Up Next</p>
          <p>
            {autoplayEnabled && queue.repeatMode === 'off' && curIdx >= 0
              ? 'AutoPlay is finding similar music.'
              : 'Songs you play next appear here.'}
          </p>
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-2.5 pb-[120px] [scrollbar-width:thin]">
          {userQueue.length > 0 && (
            <div className="mb-2">
              <ol className="flex flex-col">{userQueue.map(renderRow)}</ol>
            </div>
          )}

          {contextQueue.length > 0 && (
            <div className="mb-2">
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

          {autoplayEnabled && autoplayQueue.length > 0 && (
            <div className="mt-[18px]">
              <h4 className="mx-2.5 mb-0.5 flex items-center gap-1.5 type-callout-emphasized text-[var(--systemPrimary)]">
                <InfinityIcon size={14} strokeWidth={2.4} /> AutoPlay
              </h4>
              <p className="mx-2.5 mb-2 type-callout text-[var(--systemSecondary)]">
                Similar music, from YouTube Music&apos;s radio.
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

  if (!sidePanel) return null;

  return (
    <aside
      aria-label={sidePanel === 'queue' ? 'Up Next' : t('playerLyrics')}
      className="glass-material shadow-glass animate-slide-in absolute inset-y-0 right-0 z-30 flex w-[var(--side-panel-width)] flex-col border-l border-[var(--labelDivider)] will-change-transform [contain:layout_style]"
    >
      {sidePanel === 'lyrics' ? (
        <>
          <div className="flex shrink-0 items-center justify-between gap-2 px-5 pt-5 pb-3">
            <h3 className="type-title-2-emphasized text-[var(--systemPrimary)]">
              {t('playerLyrics')}
            </h3>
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
            <LyricsView variant="panel" />
          </div>
        </>
      ) : (
        <div className="min-h-0 flex-1 overflow-hidden">
          <QueueListView compact onClosePanel={() => setSidePanel(null)} />
        </div>
      )}
    </aside>
  );
});
