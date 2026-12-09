import { Home, Library, ListMusic, Puzzle, Search, Settings } from 'lucide-react';
import { usePlayerStore, type NavSection } from '@/stores/usePlayerStore';

interface SidebarProps {
  addonCount: number;
}

const PRIMARY_ITEMS: Array<{ id: NavSection; label: string; icon: typeof Home }> = [
  { id: 'home', label: 'Home', icon: Home },
  { id: 'search', label: 'Search', icon: Search },
];

const LIBRARY_ITEMS: Array<{ id: NavSection; label: string; icon: typeof Home }> = [
  { id: 'library', label: 'Library', icon: Library },
  { id: 'playlists', label: 'Playlists', icon: ListMusic },
];

export function Sidebar({ addonCount }: SidebarProps) {
  const activeSection = usePlayerStore((s) => s.activeSection);
  const setActiveSection = usePlayerStore((s) => s.setActiveSection);
  const setAddonModalOpen = usePlayerStore((s) => s.setAddonModalOpen);

  const renderNavButton = (id: NavSection, label: string, Icon: typeof Home) => {
    const selected = activeSection === id;
    return (
      <button
        key={id}
        type="button"
        onClick={() => setActiveSection(id)}
        className={`flex h-9 w-full items-center gap-2.5 rounded-[9px] px-2.5 text-[14px] leading-[20px] transition-colors ${
          selected
            ? 'bg-[var(--navSidebarSelectedState)] font-semibold text-[var(--systemPrimary)]'
            : 'font-normal text-[var(--systemSecondary)] hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]'
        }`}
      >
        <Icon
          className={`h-4 w-4 shrink-0 ${
            selected ? 'text-[var(--keyColor)]' : 'text-[var(--systemSecondary)]'
          }`}
        />
        <span className="truncate">{label}</span>
      </button>
    );
  };

  return (
    <aside className="glass-surface flex w-[var(--sidebar-width)] shrink-0 flex-col justify-between rounded-none border-y-0 border-l-0 px-3.5 py-4">
      <div className="space-y-6 overflow-y-auto">
        <div className="px-2 pt-0.5">
          <div className="text-[19px] font-bold tracking-[-0.02em] text-[var(--systemPrimary)]">
            BitChord
          </div>
          <div className="text-[11px] font-medium text-[var(--systemTertiary)]">
            Hi-Res Desktop Audio
          </div>
        </div>

        <nav className="space-y-1" aria-label="Discover">
          {PRIMARY_ITEMS.map(({ id, label, icon }) => renderNavButton(id, label, icon))}
        </nav>

        <div className="space-y-1">
          <div className="px-2.5 pb-1 text-[12px] font-semibold text-[var(--systemTertiary)]">
            Library
          </div>
          <nav className="space-y-1" aria-label="Library">
            {LIBRARY_ITEMS.map(({ id, label, icon }) => renderNavButton(id, label, icon))}
          </nav>
        </div>
      </div>

      <div className="space-y-1 border-t border-[var(--labelDivider)] pt-3">
        <button
          type="button"
          onClick={() => setAddonModalOpen(true)}
          className="flex h-9 w-full items-center justify-between rounded-[9px] px-2.5 text-[14px] text-[var(--systemSecondary)] transition-colors hover:bg-[var(--systemQuinary)] hover:text-[var(--systemPrimary)]"
        >
          <span className="flex items-center gap-2.5">
            <Puzzle className="h-4 w-4 text-[var(--keyColor)]" />
            <span>Add-ons</span>
          </span>
          <span className="tabular-nums rounded-full bg-[var(--systemQuaternary)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--systemSecondary)]">
            {addonCount}
          </span>
        </button>

        {renderNavButton('settings', 'Settings', Settings)}
      </div>
    </aside>
  );
}
