import { Disc3, Headphones, Loader2, Music2, Play, RefreshCw, Sparkles, User, X } from 'lucide-react';
import { useReplayStatsQuery } from '@/hooks/useMusicQueries';
import { useI18n } from '@/lib/i18n';
import type { ReplaySongStat, Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

function songStatToTrack(song: ReplaySongStat): Track {
  return {
    videoId: song.videoId,
    title: song.title,
    artist: song.artist,
    artists: song.artist ? [{ name: song.artist, browseId: null }] : [],
    albumId: null,
    albumName: song.album,
    durationMs: null,
    thumbnailUrl: song.thumbnailUrl,
    isVideo: false,
    isExplicit: null,
    queueTier: 'CONTEXT',
    queueEntryId: null,
    playbackSource: 'Replay',
  };
}

function formatMinutesLabel(minutes: number, durationMs: number, minShort: string): string {
  if (minutes > 0) {
    return `${minutes.toLocaleString()} ${minShort}`;
  }
  if (durationMs > 0) {
    return `< 1 ${minShort}`;
  }
  return `0 ${minShort}`;
}

export function ReplayModal() {
  const { t } = useI18n();
  const open = usePlayerStore((s) => s.replayModalOpen);
  const setOpen = usePlayerStore((s) => s.setReplayModalOpen);
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);

  const currentYear = new Date().getFullYear();
  const { data: stats, isLoading, isFetching, refetch } = useReplayStatsQuery(currentYear, open);

  if (!open) return null;

  const year = stats?.year ?? currentYear;
  const totalMinutes = stats?.totalMinutesListened ?? 0;
  const totalPlays = stats?.totalPlays ?? 0;
  const topArtists = stats?.topArtists ?? [];
  const topSongs = stats?.topSongs ?? [];
  const topAlbums = stats?.topAlbums ?? [];
  const hasHistory = Boolean(stats?.hasHistory);

  const handlePlaySong = (song: ReplaySongStat) => {
    void playTrackNow(songStatToTrack(song));
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[var(--modalScrimColor)] p-4 backdrop-blur-md"
      onClick={() => setOpen(false)}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={`BitChord Replay ${year}`}
        onClick={(e) => e.stopPropagation()}
        className="liquid-glass relative flex max-h-[85vh] w-full max-w-[740px] flex-col overflow-hidden rounded-[20px] border border-white/15 text-[var(--systemPrimary)] shadow-[0_24px_80px_rgba(0,0,0,0.55)]"
      >
        {/* Subtle Apple Music Replay ambient header glow */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 top-0 h-56 opacity-40"
          style={{
            background:
              'radial-gradient(ellipse 85% 90% at 15% -10%, var(--keyColor), transparent 70%), radial-gradient(ellipse 65% 80% at 88% 0%, rgba(255, 107, 139, 0.45), transparent 70%)',
          }}
        />

        {/* Header */}
        <div className="relative flex items-center justify-between border-b border-[var(--labelDivider)] px-6 py-4">
          <div className="flex items-center gap-3">
            <div className="flex size-9 items-center justify-center rounded-[11px] bg-[var(--keyColor)]/20 text-[var(--keyColor)] shadow-inner">
              <Sparkles className="h-4.5 w-4.5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-[18px] leading-[22px] font-bold tracking-[-0.015em]">
                  Replay {year}
                </h2>
                {stats?.isDecemberSeason && (
                  <span className="rounded-full bg-[var(--keyColor)]/20 px-2.5 py-0.5 text-[10.5px] font-semibold text-[var(--keyColor)]">
                    {t('replayDecemberSeason')}
                  </span>
                )}
              </div>
              <p className="text-[12px] text-[var(--systemSecondary)]">{t('replaySubtitle')}</p>
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => refetch()}
              disabled={isFetching}
              aria-label={t('commonRefresh')}
              className="rounded-full p-2 text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)] disabled:opacity-50"
            >
              <RefreshCw className={`h-4 w-4 ${isFetching ? 'animate-spin' : ''}`} />
            </button>
            <button
              type="button"
              onClick={() => setOpen(false)}
              aria-label={t('commonClose')}
              className="rounded-full p-2 text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Scrollable Content */}
        <div className="relative min-h-0 flex-1 overflow-y-auto px-6 py-5">
          {isLoading ? (
            <div className="flex flex-col items-center justify-center gap-3 py-16 text-[var(--systemSecondary)]">
              <Loader2 className="h-6 w-6 animate-spin text-[var(--keyColor)]" />
              <span className="text-[13px]">{t('replayCalculating', { year })}</span>
            </div>
          ) : !hasHistory ? (
            <div className="rounded-[16px] border border-dashed border-[var(--labelDivider)] bg-[var(--systemQuinary)]/60 px-6 py-14 text-center">
              <Headphones className="mx-auto mb-3 h-9 w-9 text-[var(--systemTertiary)]" />
              <div className="text-[16px] font-bold text-[var(--systemPrimary)]">
                {t('replayNoHistoryTitle', { year })}
              </div>
              <p className="mx-auto mt-1.5 max-w-md text-[12.5px] leading-relaxed text-[var(--systemSecondary)]">
                {t('replayNoHistoryDesc', { year })}
              </p>
            </div>
          ) : (
            <div className="space-y-6">
              {/* Hero Summary Card: Minutes Listened */}
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div className="rounded-[16px] border border-white/12 bg-white/[0.06] p-5 backdrop-blur-md sm:col-span-2">
                  <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--systemSecondary)] uppercase">
                    {t('replayMinutesListenedHeading')}
                  </div>
                  <div className="mt-1.5 flex items-baseline gap-2.5">
                    <span className="tabular-nums text-[44px] leading-none font-bold tracking-[-0.03em] text-[var(--systemPrimary)]">
                      {totalMinutes > 0
                        ? totalMinutes.toLocaleString()
                        : stats && stats.totalDurationMs > 0
                          ? '< 1'
                          : '0'}
                    </span>
                    <span className="text-[14px] font-medium text-[var(--systemSecondary)]">
                      {t('replayMinutesInYear', { year })}
                    </span>
                  </div>
                  <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-[12px] text-[var(--systemSecondary)]">
                    <span className="tabular-nums">
                      <strong className="font-semibold text-[var(--systemPrimary)]">
                        {totalPlays.toLocaleString()}
                      </strong>{' '}
                      {t('replayPlaysRecorded')}
                    </span>
                    <span className="tabular-nums">
                      <strong className="font-semibold text-[var(--systemPrimary)]">
                        {topArtists.length}
                      </strong>{' '}
                      {t('replayTopArtistsCount')}
                    </span>
                  </div>
                </div>

                {/* #1 Highlight Pill */}
                <div className="flex flex-col justify-between rounded-[16px] border border-white/12 bg-white/[0.06] p-5 backdrop-blur-md">
                  <div className="text-[11px] font-semibold tracking-[0.12em] text-[var(--keyColor)] uppercase">
                    {t('replayTopArtistBadge')}
                  </div>
                  <div className="mt-2">
                    <div className="truncate text-[17px] font-bold text-[var(--systemPrimary)]">
                      {topArtists[0]?.artist ?? '—'}
                    </div>
                    {topArtists[0] && (
                      <div className="tabular-nums mt-0.5 text-[12px] text-[var(--systemSecondary)]">
                        {formatMinutesLabel(
                          topArtists[0].minutesListened,
                          topArtists[0].totalDurationMs,
                          t('replayMinShort'),
                        )}{' '}
                        · {topArtists[0].playCount}{' '}
                        {topArtists[0].playCount === 1
                          ? t('replayPlaySingular')
                          : t('replayPlayPlural')}
                      </div>
                    )}
                  </div>
                </div>
              </div>

              {/* Top Artists */}
              {topArtists.length > 0 && (
                <section className="space-y-2.5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-[13px] font-bold tracking-[0.04em] text-[var(--systemPrimary)] uppercase">
                      {t('replayTopArtistsHeading')}
                    </h3>
                    <span className="text-[11px] text-[var(--systemTertiary)]">
                      {t('replayByTimeListened')}
                    </span>
                  </div>
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    {topArtists.slice(0, 6).map((artist, idx) => (
                      <div
                        key={artist.artist}
                        className="flex items-center gap-3 rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]/80 px-3.5 py-2.5"
                      >
                        <span className="tabular-nums w-5 shrink-0 text-center text-[13px] font-bold text-[var(--systemTertiary)]">
                          {idx + 1}
                        </span>
                        {artist.thumbnailUrl ? (
                          <img
                            src={artist.thumbnailUrl}
                            alt={artist.artist}
                            referrerPolicy="no-referrer"
                            className="size-10 shrink-0 rounded-full object-cover"
                          />
                        ) : (
                          <div className="grid size-10 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/15 text-[var(--keyColor)]">
                            <User className="h-4.5 w-4.5" />
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                            {artist.artist}
                          </div>
                          <div className="tabular-nums truncate text-[11.5px] text-[var(--systemSecondary)]">
                            {formatMinutesLabel(
                              artist.minutesListened,
                              artist.totalDurationMs,
                              t('replayMinShort'),
                            )}{' '}
                            · {artist.playCount}{' '}
                            {artist.playCount === 1
                              ? t('replayPlaySingular')
                              : t('replayPlayPlural')}
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                </section>
              )}

              {/* Top Songs */}
              {topSongs.length > 0 && (
                <section className="space-y-2.5">
                  <div className="flex items-center justify-between">
                    <h3 className="text-[13px] font-bold tracking-[0.04em] text-[var(--systemPrimary)] uppercase">
                      {t('replayTopSongsHeading')}
                    </h3>
                    <span className="text-[11px] text-[var(--systemTertiary)]">
                      {t('replayClickToPlay')}
                    </span>
                  </div>
                  <div className="divide-y divide-[var(--labelDivider)] overflow-hidden rounded-[14px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]/80">
                    {topSongs.slice(0, 10).map((song, idx) => (
                      <button
                        key={song.videoId}
                        type="button"
                        onClick={() => handlePlaySong(song)}
                        className="group flex w-full items-center gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-white/[0.06]"
                      >
                        <span className="tabular-nums w-5 shrink-0 text-center text-[13px] font-bold text-[var(--systemTertiary)]">
                          {idx + 1}
                        </span>
                        <div className="relative size-10 shrink-0 overflow-hidden rounded-[7px] bg-[var(--systemQuaternary)]">
                          {song.thumbnailUrl ? (
                            <img
                              src={song.thumbnailUrl}
                              alt={song.title}
                              referrerPolicy="no-referrer"
                              className="h-full w-full object-cover"
                            />
                          ) : (
                            <div className="grid h-full w-full place-items-center text-[var(--systemTertiary)]">
                              <Music2 className="h-4 w-4" />
                            </div>
                          )}
                          <div className="absolute inset-0 grid place-items-center bg-black/45 opacity-0 transition-opacity group-hover:opacity-100">
                            <Play className="h-4 w-4 fill-white text-white" />
                          </div>
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[13.5px] font-semibold text-[var(--systemPrimary)]">
                            {song.title}
                          </div>
                          <div className="truncate text-[11.5px] text-[var(--systemSecondary)]">
                            {song.artist}
                            {song.album ? ` · ${song.album}` : ''}
                          </div>
                        </div>
                        <div className="tabular-nums shrink-0 text-right">
                          <div className="text-[12px] font-semibold text-[var(--systemPrimary)]">
                            {song.playCount}{' '}
                            {song.playCount === 1
                              ? t('replayPlaySingular')
                              : t('replayPlayPlural')}
                          </div>
                          <div className="text-[11px] text-[var(--systemTertiary)]">
                            {formatMinutesLabel(
                              song.minutesListened,
                              song.totalDurationMs,
                              t('replayMinShort'),
                            )}
                          </div>
                        </div>
                      </button>
                    ))}
                  </div>
                </section>
              )}

              {/* Top Albums */}
              {topAlbums.length > 0 && (
                <section className="space-y-2.5">
                  <h3 className="text-[13px] font-bold tracking-[0.04em] text-[var(--systemPrimary)] uppercase">
                    {t('replayTopAlbumsHeading')}
                  </h3>
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    {topAlbums.slice(0, 6).map((album, idx) => (
                      <div
                        key={`${album.album}-${album.artist}`}
                        className="flex items-center gap-3 rounded-[12px] border border-[var(--labelDivider)] bg-[var(--systemQuinary)]/80 px-3.5 py-2.5"
                      >
                        <span className="tabular-nums w-5 shrink-0 text-center text-[13px] font-bold text-[var(--systemTertiary)]">
                          {idx + 1}
                        </span>
                        {album.thumbnailUrl ? (
                          <img
                            src={album.thumbnailUrl}
                            alt={album.album}
                            referrerPolicy="no-referrer"
                            className="size-10 shrink-0 rounded-[7px] object-cover"
                          />
                        ) : (
                          <div className="grid size-10 shrink-0 place-items-center rounded-[7px] bg-[var(--systemQuaternary)] text-[var(--systemTertiary)]">
                            <Disc3 className="h-4.5 w-4.5" />
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[13px] font-semibold text-[var(--systemPrimary)]">
                            {album.album}
                          </div>
                          <div className="tabular-nums truncate text-[11.5px] text-[var(--systemSecondary)]">
                            {album.artist} ·{' '}
                            {formatMinutesLabel(
                              album.minutesListened,
                              album.totalDurationMs,
                              t('replayMinShort'),
                            )}
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                </section>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
