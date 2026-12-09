import { ListMusic, Puzzle, Settings } from 'lucide-react';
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
  type NavIconProps,
} from '@/components/icons/NavIcons';
import { PlayingIndicator } from '@/components/PlayingIndicator';
import { useAddonsQuery } from '@/hooks/useMusicQueries';
import { usePlayerStore, type NavSection } from '@/stores/usePlayerStore';

interface SidebarProps {
  addonCount: number;
}

interface NavItem {
  id: NavSection;
  label: string;
  Icon: (props: NavIconProps) => React.ReactNode;
}

const PRIMARY: NavItem[] = [
  { id: 'search', label: 'Search', Icon: SearchIcon },
  { id: 'home', label: 'Home', Icon: HomeIcon },
  { id: 'new', label: 'New', Icon: NewIcon },
];

const LIBRARY: NavItem[] = [
  { id: 'library-recent', label: 'Recently Played', Icon: RecentlyAddedIcon },
  { id: 'library-artists', label: 'Artists', Icon: ArtistsIcon },
  { id: 'library-albums', label: 'Albums', Icon: AlbumsIcon },
  { id: 'library-songs', label: 'Songs', Icon: SongsIcon },
  { id: 'library-made-for-you', label: 'Made for You', Icon: MadeForYouIcon },
];

const itemClass =
  'group flex h-9 w-full items-center gap-2.5 mb-0.5 px-2.5 py-1 rounded-[11px] type-body-reduced text-[var(--systemPrimary)] text-left transition-[background-color] duration-150 hover:bg-[var(--systemQuinary)] aria-[current=page]:bg-[color-mix(in_srgb,var(--systemPrimary)_10%,transparent)]';
const iconClass =
  'inline-grid size-6 flex-none place-items-center transition-colors duration-200 text-[var(--systemPrimary)] group-aria-[current=page]:text-[var(--keyColor)]';
const sectionHeaderClass = 'mt-4 px-2 py-1 type-callout-emphasized text-[var(--systemSecondary)]';

export function Sidebar({ addonCount }: SidebarProps) {
  const activeSection = usePlayerStore((s) => s.activeSection);
  const hasDetailOpen = usePlayerStore((s) => s.detailStack.length > 0);
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const toggleSettings = usePlayerStore((s) => s.toggleSettings);
  const setAddonModalOpen = usePlayerStore((s) => s.setAddonModalOpen);
  const favoriteTracks = usePlayerStore((s) => s.favoriteTracks);
  const currentSource = usePlayerStore((s) => s.playback.currentTrack?.playbackSource ?? null);
  const isPlaying = usePlayerStore(
    (s) => s.playback.status === 'playing' || s.playback.status === 'buffering',
  );

  const { data: addons } = useAddonsQuery();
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

  const renderNavItem = ({ id, label, Icon }: NavItem) => {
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
          <span className="min-w-0 truncate">{label}</span>
        </button>
      </li>
    );
  };

  const inSettings = !hasDetailOpen && activeSection === 'settings';
  const favoritesPlaying = currentSource === 'Favorite Songs';

  return (
    <nav
      aria-label="Main"
      className="glass-pill absolute inset-y-0 left-0 z-30 flex w-[var(--web-navigation-width)] flex-col overflow-hidden rounded-none shadow-none! [contain:layout_style] after:shadow-[inset_-1px_0_0_var(--glassMaterialInnerStroke)]!"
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

        <h2 className={sectionHeaderClass}>Library</h2>
        <ul className="flex flex-col">{LIBRARY.map(renderNavItem)}</ul>

        <h2 className={sectionHeaderClass}>Playlists</h2>
        <ul className="flex flex-col">
          <li>
            <button
              type="button"
              onClick={() => handleNav('library-playlists')}
              aria-current={!hasDetailOpen && activeSection === 'library-playlists' ? 'page' : undefined}
              className={itemClass}
            >
              <AllPlaylistsIcon size={24} className={iconClass} />
              <span className="min-w-0 truncate">All Playlists</span>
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
                <ListMusic size={17} strokeWidth={1.8} />
              </span>
              <span className="min-w-0 flex-1 truncate">Favorite Songs</span>
              {favoritesPlaying ? (
                <PlayingIndicator
                  playing={isPlaying}
                  plate={false}
                  className="ml-auto shrink-0 text-[var(--keyColor)]"
                />
              ) : favoriteTracks.length > 0 ? (
                <span className="tabular-nums ml-auto text-[11px] text-[var(--systemTertiary)]">
                  {favoriteTracks.length}
                </span>
              ) : null}
            </button>
          </li>
        </ul>
      </div>

      {/* Bottom Desktop Controls: Add-on Manager Trigger + Footer/Settings */}
      <div className="relative z-1 flex shrink-0 flex-col gap-2 border-t border-[var(--labelDivider)]/50 px-3 pt-2.5 pb-4">
        <button
          type="button"
          onClick={() => setAddonModalOpen(true)}
          className={itemClass}
        >
          <span className="inline-grid size-6 flex-none place-items-center text-[var(--keyColor)]">
            <Puzzle size={17} strokeWidth={1.9} />
          </span>
          <span className="min-w-0 flex-1 truncate">Add-ons</span>
          <span
            className={`tabular-nums ml-auto rounded-full px-1.5 py-0.5 text-[10px] leading-[12px] font-semibold ${
              activeAddonCount > 0
                ? 'bg-[var(--keyColor)]/20 text-[var(--keyColor)]'
                : 'bg-[var(--systemQuaternary)] text-[var(--systemSecondary)]'
            }`}
            title={`${activeAddonCount} active add-on(s)`}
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
            aria-label={inSettings ? 'Close Settings' : 'Settings'}
            title={inSettings ? 'Back to previous page' : 'Settings'}
            aria-current={inSettings ? 'page' : undefined}
            className="grid size-7 flex-none place-items-center rounded-[8px] text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)] aria-[current=page]:bg-[var(--systemQuinary)] aria-[current=page]:text-[var(--keyColor)]"
          >
            <Settings size={17} strokeWidth={1.9} />
          </button>
        </div>
      </div>
    </nav>
  );
}
