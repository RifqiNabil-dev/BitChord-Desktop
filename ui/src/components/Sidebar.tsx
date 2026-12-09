import { Home, Library, ListMusic, Puzzle, Search } from 'lucide-react';

export type NavSection = 'home' | 'search' | 'library' | 'playlists' | 'addons';

interface SidebarProps {
  active: NavSection;
  onSelect: (section: NavSection) => void;
  addonCount: number;
}

const PRIMARY_ITEMS: Array<{ id: NavSection; label: string; icon: typeof Home }> = [
  { id: 'home', label: 'Home', icon: Home },
  { id: 'search', label: 'Search', icon: Search },
  { id: 'library', label: 'Library', icon: Library },
  { id: 'playlists', label: 'Playlists', icon: ListMusic },
  { id: 'addons', label: 'Add-ons', icon: Puzzle },
];

export function Sidebar({ active, onSelect, addonCount }: SidebarProps) {
  return (
    <aside className="glass-surface flex w-[260px] shrink-0 flex-col justify-between rounded-none border-y-0 border-l-0 p-4">
      <div className="space-y-6">
        <div className="px-2 pt-1">
          <div className="text-[19px] font-bold tracking-[-0.01em] text-[var(--systemPrimary)]">
            BitChord
          </div>
          <div className="text-[11px] font-medium text-[var(--systemTertiary)]">
            Windows Native Audio
          </div>
        </div>

        <nav className="space-y-1" aria-label="Primary navigation">
          {PRIMARY_ITEMS.map(({ id, label, icon: Icon }) => {
            const selected = active === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => onSelect(id)}
                className={`flex h-9 w-full items-center justify-between rounded-[8px] px-2.5 text-[14px] transition-colors ${
                  selected
                    ? 'bg-[var(--navSidebarSelectedState)] font-semibold text-[var(--systemPrimary)]'
                    : 'font-normal text-[var(--systemSecondary)] hover:bg-white/5 hover:text-[var(--systemPrimary)]'
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Icon
                    className={`h-4 w-4 ${
                      selected ? 'text-[var(--keyColor)]' : 'text-[var(--systemSecondary)]'
                    }`}
                  />
                  <span>{label}</span>
                </span>
                {id === 'addons' && addonCount > 0 ? (
                  <span className="rounded-full bg-[var(--systemQuaternary)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--systemSecondary)]">
                    {addonCount}
                  </span>
                ) : null}
              </button>
            );
          })}
        </nav>
      </div>

      <div className="rounded-[10px] bg-[var(--systemQuinary)] p-3 text-[11px] text-[var(--systemTertiary)]">
        <div className="font-semibold text-[var(--systemSecondary)]">Pure Rust Core</div>
        <div className="mt-0.5">Symphonia · WASAPI · SQLite</div>
      </div>
    </aside>
  );
}
