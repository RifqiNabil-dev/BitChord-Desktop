import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  Check,
  ChevronsUpDown,
  HardDrive,
  Heart,
  ListMusic,
  Loader2,
  LogIn,
  LogOut,
  Puzzle,
  Settings,
  User,
  UserPlus,
} from 'lucide-react';
import { LogoMark } from '@/components/icons/LogoMark';
import {
  AlbumsIcon,
  AllPlaylistsIcon,
  ArtistsIcon,
  HomeIcon,
  MadeForYouIcon,
  NewIcon,
  RecentlyAddedIcon,
  SearchIcon,
  SongsIcon,
  SpotifyIcon,
  type NavIconProps,
} from '@/components/icons/NavIcons';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import {
  useAddonsQuery,
  useLikedSongsQuery,
  useLocalPlaylistsQuery,
  useLocalTracksQuery,
  useSpotifyAuthMutations,
  useSpotifyAuthQuery,
  useUserPlaylistsQuery,
  useYouTubeAccountsQuery,
  useYouTubeAuthMutations,
  useYouTubeAuthQuery,
} from '@/hooks/useMusicQueries';
import { useI18n, type I18nKey } from '@/lib/i18n';
import { usePlayerStore, type NavSection } from '@/stores/usePlayerStore';

interface SidebarProps {
  addonCount: number;
}

interface NavItem {
  id: NavSection;
  labelKey: I18nKey;
  Icon: (props: NavIconProps) => React.ReactNode;
}

const PRIMARY: NavItem[] = [
  { id: 'search', labelKey: 'navSearch', Icon: SearchIcon },
  { id: 'home', labelKey: 'navHome', Icon: HomeIcon },
  { id: 'new', labelKey: 'navNew', Icon: NewIcon },
];

const LIBRARY: NavItem[] = [
  { id: 'library-recent', labelKey: 'navRecentlyPlayed', Icon: RecentlyAddedIcon },
  { id: 'library-artists', labelKey: 'navArtists', Icon: ArtistsIcon },
  { id: 'library-albums', labelKey: 'navAlbums', Icon: AlbumsIcon },
  { id: 'library-songs', labelKey: 'navSongs', Icon: SongsIcon },
  { id: 'library-made-for-you', labelKey: 'navMadeForYou', Icon: MadeForYouIcon },
];

const itemClass =
  'group flex h-9 w-full items-center gap-2.5 mb-0.5 px-2.5 py-1 rounded-[11px] type-body-reduced text-[var(--systemPrimary)] text-left transition-[background-color] duration-150 hover:bg-[var(--systemQuinary)] aria-[current=page]:bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)]';
const iconClass =
  'inline-grid size-6 flex-none place-items-center transition-colors duration-200 text-[var(--systemPrimary)] group-aria-[current=page]:text-[var(--keyColor)]';
const sectionHeaderClass = 'mt-4 px-2 py-1 type-callout-emphasized text-[var(--systemSecondary)]';

export function Sidebar({ addonCount }: SidebarProps) {
  const { t } = useI18n();
  const activeSection = usePlayerStore((s) => s.activeSection);
  const detailStack = usePlayerStore((s) => s.detailStack);
  const currentDetail = detailStack[detailStack.length - 1] ?? null;
  const hasDetailOpen = detailStack.length > 0;
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const openPlaylist = usePlayerStore((s) => s.openPlaylist);
  const toggleSettings = usePlayerStore((s) => s.toggleSettings);
  const setAddonModalOpen = usePlayerStore((s) => s.setAddonModalOpen);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const currentSource = usePlayerStore((s) => s.playback.currentTrack?.playbackSource ?? null);
  const isPlaying = usePlayerStore(
    (s) => s.playback.status === 'playing' || s.playback.status === 'buffering',
  );

  const { data: addons } = useAddonsQuery();
  const { data: authStatus } = useYouTubeAuthQuery();
  const { data: accounts = [] } = useYouTubeAccountsQuery();
  const { signIn, switchAccount, removeAccount } = useYouTubeAuthMutations();
  const signedIn = Boolean(authStatus?.signedIn);
  const { data: userPlaylists = [] } = useUserPlaylistsQuery(signedIn);
  const { data: likedSongs = [] } = useLikedSongsQuery(signedIn);
  const { data: localTracks = [] } = useLocalTracksQuery();
  const { data: spotifyAuth } = useSpotifyAuthQuery();
  const { signIn: signInSpotify, signOut: signOutSpotify } = useSpotifyAuthMutations();
  const spotifySignedIn = Boolean(spotifyAuth?.signedIn);
  const { data: localPlaylists = [] } = useLocalPlaylistsQuery();

  const [switcherOpen, setSwitcherOpen] = useState(false);
  const [switcherPos, setSwitcherPos] = useState<{ left: number; bottom: number } | null>(null);
  const profileBtnRef = useRef<HTMLButtonElement>(null);
  const switcherMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!switcherOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (
        switcherMenuRef.current &&
        !switcherMenuRef.current.contains(target) &&
        profileBtnRef.current &&
        !profileBtnRef.current.contains(target)
      ) {
        setSwitcherOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setSwitcherOpen(false);
    };
    const onResize = () => setSwitcherOpen(false);
    window.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onResize);
    };
  }, [switcherOpen]);

  const toggleSwitcher = () => {
    if (switcherOpen) {
      setSwitcherOpen(false);
      return;
    }
    const rect = profileBtnRef.current?.getBoundingClientRect();
    if (rect) {
      setSwitcherPos({
        left: Math.max(12, rect.left),
        bottom: Math.max(12, window.innerHeight - rect.top + 8),
      });
    }
    setSwitcherOpen(true);
  };

  const sidebarPlaylists = userPlaylists.filter((pl) => pl.id !== 'VLLM');
  const likedCount = signedIn && likedSongs.length > 0 ? likedSongs.length : favoriteTracks.length;

  const activeAddonCount = addons
    ? addons.filter((a) => a.enabled).length
    : addonCount;

  const handleNav = (id: NavSection) => {
    const samePage = !hasDetailOpen && activeSection === id;
    if (samePage) {
      document.getElementById('scrollable-page')?.scrollTo({ top: 0, behavior: 'smooth' });
      if (id === 'search') {
        window.dispatchEvent(new Event('bitchord:focus-search'));
      }
      return;
    }
    setActiveSection(id);
    if (id === 'search') {
      window.setTimeout(() => window.dispatchEvent(new Event('bitchord:focus-search')), 30);
    }
  };

  const renderNavItem = ({ id, labelKey, Icon }: NavItem) => {
    const selected = !hasDetailOpen && activeSection === id;
    return (
      <li key={id}>
        <button
          type="button"
          onClick={() => handleNav(id)}
          aria-current={selected ? 'page' : undefined}
          className={itemClass}
        >
          <Icon size={24} className={iconClass} />
          <span className="min-w-0 truncate">{t(labelKey)}</span>
        </button>
      </li>
    );
  };

  const inSettings = !hasDetailOpen && activeSection === 'settings';
  const favoritesPlaying = currentSource === 'Liked Music' || currentSource === 'Favorite Songs';

  return (
    <nav
      aria-label="Main"
      className="glass-pill absolute inset-y-0 left-0 z-30 flex w-[var(--web-navigation-width)] flex-col overflow-hidden rounded-none shadow-none! after:shadow-[inset_-1px_0_0_var(--glassMaterialInnerStroke)]!"
    >
      {/* Brand Wordmark */}
      <div className="relative z-1 mt-1 flex h-[56px] shrink-0 items-center px-[18px]">
        <button
          type="button"
          onClick={() => handleNav('home')}
          aria-label="BitChord, Home"
          className="inline-flex items-center gap-2 rounded-[6px] text-[var(--systemPrimary)]"
        >
          <LogoMark size={22} className="text-[var(--systemPrimary)]" />
          <span className="text-[19px] leading-[24px] font-bold tracking-[-0.01em]">
            BitChord
          </span>
        </button>
      </div>

      {/* Scrollable Navigation Sections */}
      <div className="relative z-1 min-h-0 flex-1 overflow-y-auto overscroll-contain px-3 py-1 [mask-image:linear-gradient(180deg,transparent_0%,#000_10px,#000_calc(100%-12px),transparent_100%)]">
        <ul className="flex flex-col">{PRIMARY.map(renderNavItem)}</ul>

        <h2 className={sectionHeaderClass}>{t('navLibrary')}</h2>
        <ul className="flex flex-col">
          {LIBRARY.map(renderNavItem)}
          <li>
            <button
              type="button"
              onClick={() => handleNav('library-local')}
              aria-current={!hasDetailOpen && activeSection === 'library-local' ? 'page' : undefined}
              className={itemClass}
            >
              <span className={iconClass}>
                <HardDrive size={17} strokeWidth={1.9} />
              </span>
              <span className="min-w-0 flex-1 truncate">{t('navLocalMusic')}</span>
              {localTracks.length > 0 && (
                <span className="tabular-nums ml-auto text-[11px] text-[var(--systemTertiary)]">
                  {localTracks.length}
                </span>
              )}
            </button>
          </li>
        </ul>

        <h2 className={sectionHeaderClass}>{t('navPlaylists')}</h2>
        <ul className="flex flex-col">
          <li>
            <button
              type="button"
              onClick={() => handleNav('library-playlists')}
              aria-current={!hasDetailOpen && activeSection === 'library-playlists' ? 'page' : undefined}
              className={itemClass}
            >
              <AllPlaylistsIcon size={24} className={iconClass} />
              <span className="min-w-0 truncate">{t('navAllPlaylists')}</span>
            </button>
          </li>
          <li>
            <button
              type="button"
              onClick={() => handleNav('playlist-favorites')}
              aria-current={!hasDetailOpen && activeSection === 'playlist-favorites' ? 'page' : undefined}
              className={itemClass}
            >
              <span className={iconClass}>
                <Heart size={16} strokeWidth={1.9} />
              </span>
              <span className="min-w-0 flex-1 truncate">
                {signedIn ? t('navLikedMusic') : t('navFavoriteSongs')}
              </span>
              {favoritesPlaying ? (
                <PlayingIndicator
                  playing={isPlaying}
                  plate={false}
                  className="ml-auto shrink-0 text-[var(--keyColor)]"
                />
              ) : likedCount > 0 ? (
                <span className="tabular-nums ml-auto text-[11px] text-[var(--systemTertiary)]">
                  {likedCount}
                </span>
              ) : null}
            </button>
          </li>

          {spotifySignedIn && (
            <li>
              <button
                type="button"
                onClick={() => handleNav('library-spotify')}
                aria-current={
                  !hasDetailOpen && activeSection === 'library-spotify' ? 'page' : undefined
                }
                className={itemClass}
              >
                <span className="inline-grid size-6 flex-none place-items-center text-[#1db954]">
                  <SpotifyIcon size={17} />
                </span>
                <span className="min-w-0 flex-1 truncate">{t('navSpotifyPlaylists')}</span>
              </button>
            </li>
          )}

          {localPlaylists.map((playlist) => {
            const selected =
              currentDetail?.kind === 'playlist' && currentDetail.browseId === playlist.id;
            const playlistPlaying = currentSource === playlist.title;
            const isSpotifySynced = Boolean(playlist.remoteBrowseId?.startsWith('spotify:'));
            return (
              <li key={playlist.id}>
                <button
                  type="button"
                  onClick={() =>
                    openPlaylist(playlist.id, {
                      title: playlist.title,
                      thumbnailUrl: playlist.thumbnailUrl,
                    })
                  }
                  aria-current={selected ? 'page' : undefined}
                  className={itemClass}
                >
                  <span
                    className={
                      isSpotifySynced
                        ? 'inline-grid size-6 flex-none place-items-center text-[#1db954]'
                        : iconClass
                    }
                  >
                    {isSpotifySynced ? (
                      <SpotifyIcon size={15} />
                    ) : (
                      <ListMusic size={16} strokeWidth={1.8} />
                    )}
                  </span>
                  <span className="min-w-0 flex-1 truncate">{playlist.title}</span>
                  {playlistPlaying ? (
                    <PlayingIndicator
                      playing={isPlaying}
                      plate={false}
                      className="ml-auto shrink-0 text-[var(--keyColor)]"
                    />
                  ) : playlist.trackCount > 0 ? (
                    <span className="tabular-nums ml-auto text-[11px] text-[var(--systemTertiary)]">
                      {playlist.trackCount}
                    </span>
                  ) : null}
                </button>
              </li>
            );
          })}

          {signedIn &&
            sidebarPlaylists.map((playlist) => {
              const selected =
                currentDetail?.kind === 'playlist' && currentDetail.browseId === playlist.id;
              const playlistPlaying = currentSource === playlist.title;
              return (
                <li key={playlist.id}>
                  <button
                    type="button"
                    onClick={() =>
                      openPlaylist(playlist.id, {
                        title: playlist.title,
                        thumbnailUrl: playlist.thumbnailUrl,
                      })
                    }
                    aria-current={selected ? 'page' : undefined}
                    className={itemClass}
                  >
                    <span className={iconClass}>
                      <ListMusic size={16} strokeWidth={1.8} />
                    </span>
                    <span className="min-w-0 flex-1 truncate">{playlist.title}</span>
                    {playlistPlaying && (
                      <PlayingIndicator
                        playing={isPlaying}
                        plate={false}
                        className="ml-auto shrink-0 text-[var(--keyColor)]"
                      />
                    )}
                  </button>
                </li>
              );
            })}
        </ul>
      </div>

      {/* Bottom Desktop Controls: Account Profile Card + Add-on Manager Trigger + Footer/Settings */}
      <div className="relative z-1 flex shrink-0 flex-col gap-2 border-t border-[var(--labelDivider)]/50 px-3 pt-2.5 pb-4">
        {signedIn ? (
          <button
            ref={profileBtnRef}
            type="button"
            onClick={toggleSwitcher}
            aria-expanded={switcherOpen}
            aria-haspopup="menu"
            title="Switch YouTube Music account"
            className="flex w-full items-center gap-2.5 rounded-[11px] border border-[var(--labelDivider)]/70 bg-[var(--systemQuinary)] px-2.5 py-2 text-left transition-colors hover:bg-[var(--systemQuaternary)]/70"
          >
            {authStatus?.avatarUrl ? (
              <img
                src={authStatus.avatarUrl}
                alt={authStatus.displayName ?? 'YouTube Music'}
                referrerPolicy="no-referrer"
                className="size-7 shrink-0 rounded-full object-cover"
              />
            ) : (
              <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/20 text-[var(--keyColor)]">
                <User size={14} strokeWidth={2.2} />
              </div>
            )}
            <div className="min-w-0 flex-1">
              <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                {authStatus?.displayName || 'YouTube Music'}
              </div>
              <div className="truncate text-[10.5px] leading-[13px] text-[var(--systemSecondary)]">
                {authStatus?.email || t('navSwitchAccountLower')}
              </div>
            </div>
            <ChevronsUpDown
              size={14}
              strokeWidth={2}
              className="shrink-0 text-[var(--systemSecondary)]"
            />
          </button>
        ) : (
          <button
            type="button"
            onClick={() => signIn.mutate(false)}
            disabled={signIn.isPending}
            className="flex h-9 w-full items-center justify-center gap-2 rounded-[11px] bg-[var(--keyColor)]/15 px-3 text-[12.5px] font-semibold text-[var(--keyColor)] transition-colors hover:bg-[var(--keyColor)]/25 disabled:opacity-50"
          >
            <LogIn size={15} strokeWidth={2.1} />
            <span className="truncate">{t('navSignInYtm')}</span>
          </button>
        )}

        <button
          type="button"
          onClick={() => setAddonModalOpen(true)}
          className={itemClass}
        >
          <span className="inline-grid size-6 flex-none place-items-center text-[var(--keyColor)]">
            <Puzzle size={17} strokeWidth={1.9} />
          </span>
          <span className="min-w-0 flex-1 truncate">{t('navAddons')}</span>
          <span
            className={`tabular-nums ml-auto rounded-full px-1.5 py-0.5 text-[10px] leading-[12px] font-semibold ${
              activeAddonCount > 0
                ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)]'
                : 'bg-[var(--systemQuaternary)] text-[var(--systemSecondary)]'
            }`}
            title={t('navActiveAddonsTitle', { count: activeAddonCount })}
          >
            {activeAddonCount}
          </span>
        </button>

        <div className="flex items-center justify-between gap-2 px-1">
          <span className="truncate type-callout text-[var(--systemTertiary)]">
            WASAPI Hi-Res Audio
          </span>
          <button
            type="button"
            onClick={toggleSettings}
            aria-label={inSettings ? t('navCloseSettings') : t('navSettings')}
            title={inSettings ? t('navCloseSettings') : t('navSettings')}
            aria-current={inSettings ? 'page' : undefined}
            className="grid size-7 flex-none place-items-center rounded-[8px] text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)] aria-[current=page]:bg-[var(--systemQuinary)] aria-[current=page]:text-[var(--keyColor)]"
          >
            <Settings size={17} strokeWidth={1.9} />
          </button>
        </div>
      </div>

      {switcherOpen &&
        switcherPos &&
        createPortal(
          <div
            ref={switcherMenuRef}
            role="menu"
            aria-label="Switch Account"
            style={{ left: `${switcherPos.left}px`, bottom: `${switcherPos.bottom}px` }}
            className="glass-pill animate-menu-in fixed z-50 w-[264px] rounded-[14px] text-[12.5px] text-[var(--systemPrimary)]"
          >
            <div className="relative max-h-[calc(100vh-24px)] overflow-y-auto rounded-[14px] p-1.5">
            <div className="px-2.5 pt-1.5 pb-1 text-[10.5px] font-semibold tracking-[0.08em] text-[var(--systemTertiary)] uppercase">
              {t('navSwitchAccount')}
            </div>

            <div className="max-h-[200px] space-y-0.5 overflow-y-auto">
              {accounts.map((acc) => {
                const isSwitchingThis =
                  switchAccount.isPending && switchAccount.variables === acc.accountId;
                const isRemovingThis =
                  removeAccount.isPending && removeAccount.variables === acc.accountId;
                return (
                  <div
                    key={acc.accountId}
                    className={`flex items-center gap-2 rounded-[9px] px-2 py-1.5 transition-colors ${
                      acc.isActive ? 'bg-white/10' : 'hover:bg-white/8'
                    }`}
                  >
                    <button
                      type="button"
                      role="menuitem"
                      disabled={switchAccount.isPending || removeAccount.isPending}
                      onClick={() => {
                        if (!acc.isActive) {
                          switchAccount.mutate(acc.accountId, {
                            onSuccess: () => setSwitcherOpen(false),
                          });
                        } else {
                          setSwitcherOpen(false);
                        }
                      }}
                      className="flex min-w-0 flex-1 items-center gap-2.5 text-left disabled:opacity-60"
                    >
                      {acc.avatarUrl ? (
                        <img
                          src={acc.avatarUrl}
                          alt={acc.displayName ?? 'YouTube Music'}
                          referrerPolicy="no-referrer"
                          className="size-7 shrink-0 rounded-full object-cover"
                        />
                      ) : (
                        <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[var(--keyColor)]/20 text-[var(--keyColor)]">
                          <User size={13} strokeWidth={2.2} />
                        </div>
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                          {acc.displayName || 'YouTube Music'}
                        </div>
                        <div className="truncate text-[10.5px] leading-[13px] text-[var(--systemSecondary)]">
                          {acc.email || `AuthUser ${acc.authUser}`}
                        </div>
                      </div>
                      {isSwitchingThis ? (
                        <Loader2 size={14} className="shrink-0 animate-spin text-[var(--keyColor)]" />
                      ) : acc.isActive ? (
                        <Check size={14} strokeWidth={2.5} className="shrink-0 text-[var(--keyColor)]" />
                      ) : null}
                    </button>

                    <button
                      type="button"
                      disabled={removeAccount.isPending || switchAccount.isPending}
                      onClick={(e) => {
                        e.stopPropagation();
                        removeAccount.mutate(acc.accountId, {
                          onSuccess: (next) => {
                            if (!next.signedIn) setSwitcherOpen(false);
                          },
                        });
                      }}
                      title={`Sign out ${acc.displayName || 'account'}`}
                      aria-label={`Remove ${acc.displayName || 'account'}`}
                      className="grid size-6 shrink-0 place-items-center rounded-[6px] text-[var(--systemTertiary)] transition-colors hover:bg-white/10 hover:text-[#ff6961] disabled:opacity-50"
                    >
                      {isRemovingThis ? (
                        <Loader2 size={12} className="animate-spin" />
                      ) : (
                        <LogOut size={12} strokeWidth={2} />
                      )}
                    </button>
                  </div>
                );
              })}
            </div>

            <div className="my-1 border-t border-[var(--vibrantDivider)]" />

            <button
              type="button"
              role="menuitem"
              disabled={signIn.isPending}
              onClick={() => {
                setSwitcherOpen(false);
                signIn.mutate(true);
              }}
              className="flex w-full items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left font-semibold text-[var(--keyColor)] transition-colors hover:bg-white/10 disabled:opacity-50"
            >
              <UserPlus size={14} strokeWidth={2.2} />
              <span>{t('navAddAnotherAccount')}</span>
            </button>

            <div className="my-1.5 border-t border-[var(--labelDivider)]" />

            <div className="px-2.5 pt-0.5 pb-1 text-[10.5px] font-semibold tracking-[0.08em] text-[var(--systemTertiary)] uppercase">
              {t('navConnectedServices')}
            </div>

            {spotifySignedIn ? (
              <div className="flex items-center gap-2 rounded-[9px] px-2 py-1.5 transition-colors hover:bg-white/8">
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setSwitcherOpen(false);
                    setActiveSection('library-spotify');
                  }}
                  className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                >
                  {spotifyAuth?.avatarUrl ? (
                    <div className="relative size-7 shrink-0">
                      <img
                        src={spotifyAuth.avatarUrl}
                        alt={spotifyAuth.displayName ?? 'Spotify'}
                        referrerPolicy="no-referrer"
                        className="size-7 rounded-full object-cover"
                      />
                      <span className="absolute -right-0.5 -bottom-0.5 grid size-3.5 place-items-center rounded-full bg-black text-[#1db954]">
                        <SpotifyIcon size={11} />
                      </span>
                    </div>
                  ) : (
                    <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
                      <SpotifyIcon size={15} />
                    </div>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                      {spotifyAuth?.displayName || t('navSpotifyConnected')}
                    </div>
                    <div className="truncate text-[10.5px] leading-[13px] text-[#1db954]">
                      {t('navSpotifyConnected')}
                    </div>
                  </div>
                </button>

                <button
                  type="button"
                  disabled={signOutSpotify.isPending}
                  onClick={(e) => {
                    e.stopPropagation();
                    signOutSpotify.mutate();
                  }}
                  title={t('navDisconnectSpotify')}
                  aria-label={t('navDisconnectSpotify')}
                  className="grid size-6 shrink-0 place-items-center rounded-[6px] text-[var(--systemTertiary)] transition-colors hover:bg-white/10 hover:text-[#ff6961] disabled:opacity-50"
                >
                  {signOutSpotify.isPending ? (
                    <Loader2 size={12} className="animate-spin" />
                  ) : (
                    <LogOut size={12} strokeWidth={2} />
                  )}
                </button>
              </div>
            ) : (
              <button
                type="button"
                role="menuitem"
                disabled={signInSpotify.isPending}
                onClick={() => {
                  setSwitcherOpen(false);
                  signInSpotify.mutate();
                }}
                className="flex w-full items-center gap-2.5 rounded-[9px] px-2 py-1.5 text-left transition-colors hover:bg-white/10 disabled:opacity-50"
              >
                <div className="grid size-7 shrink-0 place-items-center rounded-full bg-[#1db954]/15 text-[#1db954]">
                  {signInSpotify.isPending ? (
                    <Loader2 size={14} className="animate-spin" />
                  ) : (
                    <SpotifyIcon size={15} />
                  )}
                </div>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[12.5px] leading-[16px] font-semibold text-[var(--systemPrimary)]">
                    {t('navConnectSpotify')}
                  </div>
                  <div className="truncate text-[10.5px] leading-[13px] text-[var(--systemSecondary)]">
                    {t('navImportPlaylists')}
                  </div>
                </div>
              </button>
            )}
            </div>
          </div>,
          document.body,
        )}
    </nav>
  );
}
