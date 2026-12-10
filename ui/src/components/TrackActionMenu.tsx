import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type PointerEvent as ReactPointerEvent,
} from 'react';
import { createPortal } from 'react-dom';
import {
  Activity,
  ChevronLeft,
  ChevronRight,
  Cloud,
  Disc3,
  HardDrive,
  Heart,
  ListEnd,
  ListMusic,
  ListPlus,
  ListStart,
  Loader2,
  MoreHorizontal,
  Plus,
  User,
} from 'lucide-react';
import {
  useAddTrackToLocalPlaylistMutation,
  useAddTrackToYouTubePlaylistMutation,
  useCreateLocalPlaylistMutation,
  useCreateYouTubePlaylistMutation,
  useLikedSongsQuery,
  useLocalPlaylistsQuery,
  useToggleLikedTrackMutation,
  useUserPlaylistsQuery,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n } from '@/lib/i18n';
import { extractErrorMessage, type Track } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

const MENU_OPEN_EVENT = 'bitchord:track-action-menu-open';
const VIEWPORT_PADDING = 12;
const TRIGGER_GAP = 8;

export interface TrackActionMenuProps {
  track: Track;
  /** Always display "Stats for Nerds" (used in PlayerBar). Otherwise shown only for active track. */
  alwaysShowStats?: boolean;
  /** Preferred vertical direction when opening; flips automatically if constrained by viewport. */
  preferredVertical?: 'down' | 'up';
  /** Optional controlled open state (e.g. PlayerBar closing menu when volume opens). */
  open?: boolean;
  /** Fired whenever open state changes so parent rows/cards can preserve hover styling. */
  onOpenChange?: (open: boolean) => void;
  /** Fired when an action finishes and closes the menu (e.g. closing TopSearchBar dropdown). */
  onActionComplete?: () => void;
  /** Styling classes for the circular three-dots trigger button. */
  triggerClassName?: string;
  /** Icon size for MoreHorizontal (defaults to 16). */
  iconSize?: number;
  /** Optional aria-label override. */
  ariaLabel?: string;
  /** Optional title tooltip override. */
  title?: string;
}

interface PopoverCoords {
  top: number;
  left: number;
  ready: boolean;
}

interface TrackActionMenuPopoverProps {
  track: Track;
  anchorEl: HTMLElement | null;
  alwaysShowStats: boolean;
  preferredVertical: 'down' | 'up';
  onClose: () => void;
  onActionComplete?: () => void;
}

type MenuView = 'main' | 'playlists';
type PlaylistDestination = 'youtube' | 'local';

function TrackActionMenuPopover({
  track,
  anchorEl,
  alwaysShowStats,
  preferredVertical,
  onClose,
  onActionComplete,
}: TrackActionMenuPopoverProps) {
  const { t } = useI18n();
  const portalRef = useRef<HTMLDivElement>(null);
  const newNameInputRef = useRef<HTMLInputElement>(null);

  const currentTrackVideoId = usePlayerStore((s) => s.playback.currentTrack?.videoId);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openArtist = usePlayerStore((s) => s.openArtist);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const setStatsOpen = usePlayerStore((s) => s.setStatsOpen);

  const { data: authStatus } = useYouTubeAuthQuery();
  const signedIn = Boolean(authStatus?.signedIn);
  const isLocalTrack = track.videoId.startsWith('local:');
  const canUseYouTubeCloud = signedIn && !isLocalTrack;

  const { data: remoteLikedSongs = [] } = useLikedSongsQuery(signedIn);
  const { data: remotePlaylists = [], isLoading: loadingRemotePlaylists } =
    useUserPlaylistsQuery(canUseYouTubeCloud);
  const { data: localPlaylists = [], isLoading: loadingLocalPlaylists } = useLocalPlaylistsQuery();

  const toggleLikedMutation = useToggleLikedTrackMutation();
  const addToYouTubeMutation = useAddTrackToYouTubePlaylistMutation();
  const createYouTubeMutation = useCreateYouTubePlaylistMutation();
  const addToLocalMutation = useAddTrackToLocalPlaylistMutation();
  const createLocalMutation = useCreateLocalPlaylistMutation();

  const [view, setView] = useState<MenuView>('main');
  const [showNewForm, setShowNewForm] = useState(false);
  const [newTitle, setNewTitle] = useState('');
  const [destination, setDestination] = useState<PlaylistDestination>(
    canUseYouTubeCloud ? 'youtube' : 'local',
  );
  const [busyPlaylistId, setBusyPlaylistId] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [coords, setCoords] = useState<PopoverCoords>({ top: -9999, left: -9999, ready: false });

  useEffect(() => {
    if (!canUseYouTubeCloud && destination === 'youtube') {
      setDestination('local');
    }
  }, [canUseYouTubeCloud, destination]);

  useEffect(() => {
    if (showNewForm) {
      const id = window.requestAnimationFrame(() => {
        newNameInputRef.current?.focus();
      });
      return () => window.cancelAnimationFrame(id);
    }
  }, [showNewForm]);

  const userYouTubePlaylists = useMemo(
    () => remotePlaylists.filter((pl) => pl.id !== 'VLLM'),
    [remotePlaylists],
  );

  const isLiked = useMemo(
    () =>
      signedIn
        ? remoteLikedSongs.some((item) => item.videoId === track.videoId)
        : favoriteTracks.some((item) => item.videoId === track.videoId),
    [signedIn, remoteLikedSongs, favoriteTracks, track.videoId],
  );

  const firstNavigableArtist = useMemo(
    () => track.artists.find((a) => Boolean(a.browseId)) ?? null,
    [track.artists],
  );
  const hasNavigationGroup = Boolean(firstNavigableArtist || track.albumId);
  const showStats = alwaysShowStats || currentTrackVideoId === track.videoId;

  const updatePosition = useCallback(() => {
    const trigger = anchorEl;
    const menu = portalRef.current;
    if (!trigger || !menu) return;

    const triggerRect = trigger.getBoundingClientRect();
    const menuRect = menu.getBoundingClientRect();
    const menuWidth = menuRect.width || (view === 'playlists' ? 268 : 224);
    const menuHeight = menuRect.height || 260;

    // Horizontal: prefer aligning right edge with trigger; flip left if overflowing left edge.
    let left = triggerRect.right - menuWidth;
    if (left < VIEWPORT_PADDING) {
      left = triggerRect.left;
    }
    left = Math.max(
      VIEWPORT_PADDING,
      Math.min(left, window.innerWidth - menuWidth - VIEWPORT_PADDING),
    );

    // Vertical: open in preferred direction if enough room, otherwise flip to whichever side fits better.
    const spaceBelow = window.innerHeight - triggerRect.bottom - TRIGGER_GAP - VIEWPORT_PADDING;
    const spaceAbove = triggerRect.top - TRIGGER_GAP - VIEWPORT_PADDING;

    let openUp: boolean;
    if (preferredVertical === 'up') {
      openUp = spaceAbove >= menuHeight || spaceAbove >= spaceBelow;
    } else {
      openUp = !(spaceBelow >= menuHeight || spaceBelow >= spaceAbove);
    }

    let top = openUp
      ? triggerRect.top - menuHeight - TRIGGER_GAP
      : triggerRect.bottom + TRIGGER_GAP;

    top = Math.max(
      VIEWPORT_PADDING,
      Math.min(top, Math.max(VIEWPORT_PADDING, window.innerHeight - menuHeight - VIEWPORT_PADDING)),
    );

    setCoords({ top: Math.round(top), left: Math.round(left), ready: true });
  }, [anchorEl, preferredVertical, view]);

  useLayoutEffect(() => {
    updatePosition();
  }, [
    updatePosition,
    view,
    showNewForm,
    errorText,
    userYouTubePlaylists.length,
    localPlaylists.length,
  ]);

  useEffect(() => {
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (portalRef.current?.contains(target)) return;
      if (anchorEl?.contains(target)) return;
      onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        if (showNewForm) {
          setShowNewForm(false);
          setErrorText(null);
        } else if (view === 'playlists') {
          setView('main');
          setErrorText(null);
        } else {
          onClose();
        }
      }
    };
    const onResize = () => onClose();
    const onScroll = (e: Event) => {
      const target = e.target as Node | null;
      if (target && portalRef.current?.contains(target)) return;
      onClose();
    };

    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('resize', onResize);
    window.addEventListener('scroll', onScroll, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('resize', onResize);
      window.removeEventListener('scroll', onScroll, true);
    };
  }, [anchorEl, onClose, showNewForm, view]);

  const finishAction = () => {
    onClose();
    onActionComplete?.();
  };

  const handleToggleLike = () => {
    toggleLikedMutation.mutate({ track, nextLiked: !isLiked, signedIn });
    finishAction();
  };

  const handleAddToYouTubePlaylist = async (playlistId: string) => {
    if (busyPlaylistId) return;
    setErrorText(null);
    setBusyPlaylistId(playlistId);
    try {
      await addToYouTubeMutation.mutateAsync({ playlistId, videoId: track.videoId });
      finishAction();
    } catch (err) {
      setErrorText(extractErrorMessage(err));
      setBusyPlaylistId(null);
    }
  };

  const handleAddToLocalPlaylist = async (playlistId: string) => {
    if (busyPlaylistId) return;
    setErrorText(null);
    setBusyPlaylistId(playlistId);
    try {
      await addToLocalMutation.mutateAsync({ playlistId, track });
      finishAction();
    } catch (err) {
      setErrorText(extractErrorMessage(err));
      setBusyPlaylistId(null);
    }
  };

  const isCreating = createYouTubeMutation.isPending || createLocalMutation.isPending;

  const handleCreatePlaylist = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newTitle.trim();
    if (!trimmed || isCreating) return;
    setErrorText(null);
    try {
      const effectiveDest: PlaylistDestination =
        canUseYouTubeCloud && destination === 'youtube' ? 'youtube' : 'local';
      if (effectiveDest === 'youtube') {
        await createYouTubeMutation.mutateAsync({
          title: trimmed,
          description: '',
          privacyStatus: 'PRIVATE',
          videoIds: [track.videoId],
        });
      } else {
        await createLocalMutation.mutateAsync({
          title: trimmed,
          description: '',
          initialTracks: [track],
        });
      }
      finishAction();
    } catch (err) {
      setErrorText(extractErrorMessage(err));
    }
  };

  const hasAnyPlaylist =
    (canUseYouTubeCloud && userYouTubePlaylists.length > 0) || localPlaylists.length > 0;
  const loadingPlaylists =
    (canUseYouTubeCloud && loadingRemotePlaylists) || loadingLocalPlaylists;

  return createPortal(
    <div
      ref={portalRef}
      role="menu"
      data-track-action-menu="true"
      onClick={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onPointerDown={(e) => e.stopPropagation()}
      style={{
        top: `${coords.top}px`,
        left: `${coords.left}px`,
        opacity: coords.ready ? 1 : 0,
      }}
      className={`glass-pill animate-menu-in fixed z-[80] rounded-[14px] p-1.5 text-[13px] text-[var(--systemPrimary)] shadow-[0_14px_40px_rgba(0,0,0,0.48)] ${
        view === 'playlists' ? 'w-[268px]' : 'w-[224px]'
      }`}
    >
      {view === 'main' ? (
        <>
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              void queueNext(track);
              finishAction();
            }}
            className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <ListStart className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
            <span className="truncate">{t('playerPlayNext')}</span>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              void queueEnd(track);
              finishAction();
            }}
            className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <ListEnd className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
            <span className="truncate">{t('playerAddToQueue')}</span>
          </button>

          <div className="my-1 border-t border-[var(--labelDivider)]" />

          {firstNavigableArtist?.browseId && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                openArtist(firstNavigableArtist.browseId!, {
                  name: firstNavigableArtist.name,
                });
                finishAction();
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <User className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerGoToArtist')}</span>
            </button>
          )}

          {track.albumId && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                openAlbum(track.albumId!, {
                  title: track.albumName ?? undefined,
                  thumbnailUrl: track.thumbnailUrl,
                });
                finishAction();
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <Disc3 className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerGoToAlbum')}</span>
            </button>
          )}

          {hasNavigationGroup && (
            <div className="my-1 border-t border-[var(--labelDivider)]" />
          )}

          <button
            type="button"
            role="menuitem"
            onClick={handleToggleLike}
            className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <Heart
              className={`h-4 w-4 shrink-0 ${
                isLiked
                  ? 'fill-[var(--keyColor)] text-[var(--keyColor)]'
                  : 'text-[var(--systemSecondary)]'
              }`}
            />
            <span className="truncate">
              {isLiked ? t('playerRemoveLiked') : t('playerAddLiked')}
            </span>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setErrorText(null);
              setDestination(canUseYouTubeCloud ? 'youtube' : 'local');
              setView('playlists');
            }}
            className="flex w-full items-center justify-between gap-2 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
          >
            <span className="flex min-w-0 items-center gap-2.5">
              <ListPlus className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerAddToPlaylist')}</span>
            </span>
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--systemTertiary)]" />
          </button>

          {showStats && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setStatsOpen(true);
                finishAction();
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-white/10"
            >
              <Activity className="h-4 w-4 shrink-0 text-[var(--systemSecondary)]" />
              <span className="truncate">{t('playerStatsForNerds')}</span>
            </button>
          )}
        </>
      ) : (
        /* In-place Add to Playlist Submenu */
        <div className="flex flex-col">
          <div className="flex items-center gap-1.5 px-1 pb-1.5">
            <button
              type="button"
              onClick={() => {
                setView('main');
                setShowNewForm(false);
                setErrorText(null);
              }}
              className="inline-flex items-center gap-0.5 rounded-[7px] px-1.5 py-1 text-[12px] font-medium text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
              <span>{t('commonBack')}</span>
            </button>
            <span className="min-w-0 flex-1 truncate text-right pr-1 text-[12px] font-semibold text-[var(--systemPrimary)]">
              {t('playerAddToPlaylist')}
            </span>
          </div>

          <div className="mb-1 border-t border-[var(--labelDivider)]" />

          {/* + New Playlist trigger / inline form */}
          {!showNewForm ? (
            <button
              type="button"
              onClick={() => {
                setErrorText(null);
                setShowNewForm(true);
              }}
              className="flex w-full items-center gap-2 rounded-[9px] px-2.5 py-2 text-left font-medium text-[var(--keyColor)] transition-colors hover:bg-white/10"
            >
              <Plus className="h-4 w-4 shrink-0" />
              <span className="truncate">{t('playlistNewPlaylist')}</span>
            </button>
          ) : (
            <form
              onSubmit={handleCreatePlaylist}
              className="mb-1 space-y-2 rounded-[10px] border border-[var(--labelDivider)] bg-black/20 p-2"
            >
              <input
                ref={newNameInputRef}
                type="text"
                value={newTitle}
                onChange={(e) => setNewTitle(e.target.value)}
                placeholder={t('playlistNamePlaceholder')}
                disabled={isCreating}
                className="h-8 w-full rounded-[7px] border border-[var(--labelDivider)] bg-black/25 px-2.5 text-[12.5px] text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] focus:border-[var(--keyColor)]"
              />

              {canUseYouTubeCloud ? (
                <div className="grid grid-cols-2 gap-1 rounded-[8px] bg-black/25 p-0.5 text-[11px]">
                  <button
                    type="button"
                    disabled={isCreating}
                    onClick={() => setDestination('youtube')}
                    className={`flex items-center justify-center gap-1 rounded-[6px] px-1.5 py-1 font-medium transition-colors ${
                      destination === 'youtube'
                        ? 'bg-[var(--keyColor)] text-white'
                        : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    <Cloud className="h-3 w-3 shrink-0" />
                    <span className="truncate">{t('playlistDestYoutube')}</span>
                  </button>
                  <button
                    type="button"
                    disabled={isCreating}
                    onClick={() => setDestination('local')}
                    className={`flex items-center justify-center gap-1 rounded-[6px] px-1.5 py-1 font-medium transition-colors ${
                      destination === 'local'
                        ? 'bg-[var(--keyColor)] text-white'
                        : 'text-[var(--systemSecondary)] hover:text-[var(--systemPrimary)]'
                    }`}
                  >
                    <HardDrive className="h-3 w-3 shrink-0" />
                    <span className="truncate">{t('playlistDestLocalShort')}</span>
                  </button>
                </div>
              ) : (
                <div className="flex items-center gap-1.5 px-0.5 text-[11px] text-[var(--systemSecondary)]">
                  <HardDrive className="h-3 w-3 shrink-0 text-[var(--systemTertiary)]" />
                  <span>{t('playlistDestLocal')}</span>
                </div>
              )}

              <div className="flex items-center justify-end gap-1.5">
                <button
                  type="button"
                  disabled={isCreating}
                  onClick={() => {
                    setShowNewForm(false);
                    setNewTitle('');
                    setErrorText(null);
                  }}
                  className="rounded-[7px] px-2.5 py-1 text-[11.5px] font-medium text-[var(--systemSecondary)] transition-colors hover:bg-white/10 hover:text-[var(--systemPrimary)]"
                >
                  {t('commonCancel')}
                </button>
                <button
                  type="submit"
                  disabled={!newTitle.trim() || isCreating}
                  className="inline-flex items-center gap-1 rounded-[7px] bg-[var(--keyColor)] px-2.5 py-1 text-[11.5px] font-semibold text-white transition-opacity hover:opacity-90 disabled:opacity-45"
                >
                  {isCreating && <Loader2 className="h-3 w-3 animate-spin" />}
                  <span>{isCreating ? t('playlistCreating') : t('playlistCreateBtn')}</span>
                </button>
              </div>
            </form>
          )}

          {errorText && (
            <div className="mx-1 mb-1 rounded-[8px] border border-[#ff6961]/35 bg-[#ff6961]/15 px-2 py-1.5 text-[11.5px] leading-snug text-[#ff8a80]">
              {errorText}
            </div>
          )}

          <div className="my-1 border-t border-[var(--labelDivider)]" />

          {/* Scrollable list of existing playlists */}
          <div className="max-h-60 overflow-y-auto pr-0.5">
            {loadingPlaylists && !hasAnyPlaylist ? (
              <div className="flex items-center justify-center gap-2 py-5 text-[12px] text-[var(--systemSecondary)]">
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                <span>{t('commonLoading')}</span>
              </div>
            ) : !hasAnyPlaylist ? (
              <div className="px-2.5 py-4 text-center text-[12px] text-[var(--systemSecondary)]">
                {t('playlistNoneYet')}
              </div>
            ) : (
              <div className="space-y-0.5">
                {canUseYouTubeCloud &&
                  userYouTubePlaylists.map((pl) => {
                    const isBusy = busyPlaylistId === pl.id;
                    return (
                      <button
                        key={`yt-${pl.id}`}
                        type="button"
                        role="menuitem"
                        disabled={Boolean(busyPlaylistId)}
                        onClick={() => void handleAddToYouTubePlaylist(pl.id)}
                        className="flex w-full items-center gap-2 rounded-[9px] px-2 py-1.5 text-left transition-colors hover:bg-white/10 disabled:opacity-55"
                      >
                        <div className="relative size-6 shrink-0 overflow-hidden rounded-[5px] bg-[var(--genericJoeColor)]">
                          {pl.thumbnailUrl ? (
                            <img
                              src={sizedArtwork(pl.thumbnailUrl, 48) ?? pl.thumbnailUrl}
                              alt=""
                              referrerPolicy="no-referrer"
                              className="size-full object-cover"
                            />
                          ) : (
                            <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                              <ListMusic size={12} />
                            </div>
                          )}
                        </div>
                        <span className="min-w-0 flex-1 truncate text-[12.5px] text-[var(--systemPrimary)]">
                          {pl.title}
                        </span>
                        {isBusy ? (
                          <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--keyColor)]" />
                        ) : (
                          <span
                            title={t('playlistDestYoutube')}
                            className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-white/8 px-1.5 py-0.5 text-[9.5px] font-medium text-[var(--systemSecondary)]"
                          >
                            <Cloud className="h-2.5 w-2.5" />
                            <span>YT</span>
                          </span>
                        )}
                      </button>
                    );
                  })}

                {localPlaylists.map((pl) => {
                  const isBusy = busyPlaylistId === pl.id;
                  return (
                    <button
                      key={`local-${pl.id}`}
                      type="button"
                      role="menuitem"
                      disabled={Boolean(busyPlaylistId)}
                      onClick={() => void handleAddToLocalPlaylist(pl.id)}
                      className="flex w-full items-center gap-2 rounded-[9px] px-2 py-1.5 text-left transition-colors hover:bg-white/10 disabled:opacity-55"
                    >
                      <div className="relative size-6 shrink-0 overflow-hidden rounded-[5px] bg-[var(--genericJoeColor)]">
                        {pl.thumbnailUrl ? (
                          <img
                            src={sizedArtwork(pl.thumbnailUrl, 48) ?? pl.thumbnailUrl}
                            alt=""
                            referrerPolicy="no-referrer"
                            className="size-full object-cover"
                          />
                        ) : (
                          <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                            <ListMusic size={12} />
                          </div>
                        )}
                      </div>
                      <span className="min-w-0 flex-1 truncate text-[12.5px] text-[var(--systemPrimary)]">
                        {pl.title}
                      </span>
                      {isBusy ? (
                        <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--keyColor)]" />
                      ) : (
                        <span
                          title={t('playlistDestLocal')}
                          className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-white/8 px-1.5 py-0.5 text-[9.5px] font-medium text-[var(--systemSecondary)]"
                        >
                          <HardDrive className="h-2.5 w-2.5" />
                          <span>{t('playlistDestLocalShort')}</span>
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      )}
    </div>,
    document.body,
  );
}

export function TrackActionMenu({
  track,
  alwaysShowStats = false,
  preferredVertical = 'down',
  open: controlledOpen,
  onOpenChange,
  onActionComplete,
  triggerClassName = 'grid size-7 place-items-center rounded-full text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]',
  iconSize = 16,
  ariaLabel,
  title,
}: TrackActionMenuProps) {
  const { t } = useI18n();
  const instanceId = useId();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const [uncontrolledOpen, setUncontrolledOpen] = useState(false);

  const isControlled = controlledOpen !== undefined;
  const isOpen = isControlled ? controlledOpen : uncontrolledOpen;

  const setOpen = useCallback(
    (next: boolean) => {
      if (!isControlled) {
        setUncontrolledOpen(next);
      }
      onOpenChange?.(next);
    },
    [isControlled, onOpenChange],
  );

  // Ensure only one track action menu is open at a time across the entire window.
  useEffect(() => {
    if (!isOpen) return;
    const onOtherMenuOpen = (e: Event) => {
      const detail = (e as CustomEvent<string>).detail;
      if (detail !== instanceId) {
        setOpen(false);
      }
    };
    window.addEventListener(MENU_OPEN_EVENT, onOtherMenuOpen);
    return () => window.removeEventListener(MENU_OPEN_EVENT, onOtherMenuOpen);
  }, [instanceId, isOpen, setOpen]);

  const handleClick = (e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    const next = !isOpen;
    if (next) {
      window.dispatchEvent(new CustomEvent(MENU_OPEN_EVENT, { detail: instanceId }));
    }
    setOpen(next);
  };

  const handlePointerDown = (e: ReactPointerEvent<HTMLButtonElement>) => {
    e.stopPropagation();
  };

  const label = ariaLabel ?? `${t('playerMoreActions')} — ${track.title}`;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        onPointerDown={handlePointerDown}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={handleClick}
        aria-label={label}
        title={title ?? t('playerMoreActions')}
        aria-haspopup="menu"
        aria-expanded={isOpen}
        data-menu-open={isOpen || undefined}
        className={triggerClassName}
      >
        <MoreHorizontal size={iconSize} />
      </button>

      {isOpen && (
        <TrackActionMenuPopover
          track={track}
          anchorEl={triggerRef.current}
          alwaysShowStats={alwaysShowStats}
          preferredVertical={preferredVertical}
          onClose={() => setOpen(false)}
          onActionComplete={onActionComplete}
        />
      )}
    </>
  );
}
