import { ChevronLeft, ListMusic, RefreshCw } from 'lucide-react';
import { PlaylistTrackRows } from '@/components/LibraryView';
import { usePlaylistTracksQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { extractErrorMessage } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

interface PlaylistViewProps {
  browseId: string;
  initialTitle?: string;
  initialThumbnail?: string | null;
}

export function PlaylistView({
  browseId,
  initialTitle,
  initialThumbnail,
}: PlaylistViewProps) {
  const { t } = useI18n();
  const goBackDetail = usePlayerStore((s) => s.goBackDetail);
  const { data: tracks = [], isLoading, isError, error, refetch } = usePlaylistTracksQuery(browseId);

  const title = initialTitle || t('commonPlaylist');
  const coverUrl = initialThumbnail || tracks[0]?.thumbnailUrl || null;

  return (
    <div>
      <div className="mx-[var(--body-gutter)] flex items-center gap-3 pt-4">
        <button
          type="button"
          onClick={goBackDetail}
          aria-label={t('commonBack')}
          title={t('commonBack')}
          className="inline-grid size-9 flex-none place-items-center rounded-full bg-[var(--systemQuinary)] text-[var(--systemPrimary)] transition-colors hover:bg-[var(--systemQuaternary)]"
        >
          <ChevronLeft size={20} strokeWidth={2.2} />
        </button>
        <span className="type-callout-emphasized text-[var(--systemSecondary)]">
          {t('commonPlaylist')}
        </span>
      </div>

      <div className="mx-[var(--body-gutter)] mt-5 flex flex-col gap-6 sm:flex-row sm:items-end">
        <div className="artwork-stroke relative size-44 shrink-0 overflow-hidden rounded-[var(--radius-artwork-large)] bg-[var(--genericJoeColor)] shadow-[0_12px_32px_rgba(0,0,0,0.3)]">
          {coverUrl ? (
            <img
              src={sizedArtwork(coverUrl, 480) ?? coverUrl}
              alt={title}
              referrerPolicy="no-referrer"
              className="size-full object-cover"
            />
          ) : (
            <div className="grid size-full place-items-center bg-[linear-gradient(145deg,#fa233b,#8b1130)] text-white">
              <ListMusic size={56} />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1 space-y-1.5">
          <h1 className="truncate type-header-emphasized text-[var(--systemPrimary)]">{title}</h1>
          <p className="type-body text-[var(--systemSecondary)]">
            {isLoading && tracks.length === 0
              ? t('playlistLoadingTracks')
              : t('librarySongCount', { count: tracks.length })}
          </p>
        </div>
      </div>

      {isLoading && tracks.length === 0 ? (
        <div className="mx-[var(--body-gutter)] mt-8 space-y-2.5">
          {Array.from({ length: 8 }).map((_, idx) => (
            <div
              key={idx}
              className="h-[54px] w-full animate-pulse rounded-[10px] bg-[var(--skeleton-fill)]"
            />
          ))}
        </div>
      ) : isError ? (
        <div className="mx-[var(--body-gutter)] mt-8 rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] p-6">
          <div className="type-title-3-emphasized text-[var(--systemPrimary)]">
            {t('playlistUnableToLoad', { title })}
          </div>
          <p className="mt-1 type-body text-[var(--systemSecondary)]">
            {extractErrorMessage(error)}
          </p>
          <button
            type="button"
            onClick={() => refetch()}
            className="mt-4 inline-flex items-center gap-1.5 rounded-full bg-[var(--button-pill-background-color)] px-4 py-1.5 type-body-emphasized text-[var(--button-pill-color)]"
          >
            <RefreshCw size={14} />
            <span>{t('commonRetry')}</span>
          </button>
        </div>
      ) : tracks.length > 0 ? (
        <PlaylistTrackRows tracks={tracks} sourceTitle={title} />
      ) : (
        <div className="mx-[var(--body-gutter)] mt-8 flex flex-col items-center justify-center rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)] px-6 py-16 text-center">
          <div className="type-title-2-emphasized text-[var(--systemPrimary)]">
            {t('playlistEmptyTitle')}
          </div>
          <p className="mt-1.5 max-w-md type-body text-[var(--systemSecondary)]">
            {t('playlistEmptyDesc')}
          </p>
        </div>
      )}
    </div>
  );
}
