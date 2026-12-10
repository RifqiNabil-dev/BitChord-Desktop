import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { Disc3, ListEnd, ListStart, Play, Search, User, X } from 'lucide-react';
import { catalogItemToTrack } from '@/components/CatalogShelfView';
import { useSearchSuggestionsQuery } from '@/hooks/useMusicQueries';
import { sizedArtwork } from '@/lib/artwork';
import { useI18n, type I18nKey } from '@/lib/i18n';
import type { CatalogItem, SearchSuggestionQuery } from '@/lib/tauri';
import { usePlayerStore } from '@/stores/usePlayerStore';

type SuggestionOption =
  | { kind: 'query'; query: SearchSuggestionQuery }
  | { kind: 'item'; item: CatalogItem };

function kindLabelKey(kind: CatalogItem['kind']): I18nKey {
  switch (kind) {
    case 'song':
      return 'commonSong';
    case 'album':
      return 'commonAlbum';
    case 'artist':
      return 'commonArtist';
    case 'playlist':
      return 'commonPlaylist';
  }
}

/**
 * Global Top Search Bar permanently centered at the top of the main view,
 * with a frosted-glass floating autocomplete dropdown showing live query
 * completions and instant playable/navigable items from InnerTube
 * `music/get_search_suggestions`.
 */
export function TopSearchBar() {
  const { t } = useI18n();
  const searchDraft = usePlayerStore((s) => s.searchDraft);
  const setSearchDraft = usePlayerStore((s) => s.setSearchDraft);
  const submitSearch = usePlayerStore((s) => s.submitSearch);
  const clearSearch = usePlayerStore((s) => s.clearSearch);
  const playTrackNow = usePlayerStore((s) => s.playTrackNow);
  const queueNext = usePlayerStore((s) => s.queueNext);
  const queueEnd = usePlayerStore((s) => s.queueEnd);
  const openAlbum = usePlayerStore((s) => s.openAlbum);
  const openArtist = usePlayerStore((s) => s.openArtist);

  const [debouncedDraft, setDebouncedDraft] = useState(searchDraft);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const inputRef = useRef<HTMLInputElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const listId = useId();

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedDraft(searchDraft.trim()), 170);
    return () => window.clearTimeout(timer);
  }, [searchDraft]);

  useEffect(() => {
    const onFocusSearch = () => {
      inputRef.current?.focus();
      inputRef.current?.select();
      setOpen(true);
    };
    window.addEventListener('bitchord:focus-search', onFocusSearch);
    return () => window.removeEventListener('bitchord:focus-search', onFocusSearch);
  }, []);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    window.addEventListener('pointerdown', onPointerDown);
    return () => window.removeEventListener('pointerdown', onPointerDown);
  }, [open]);

  const suggestions = useSearchSuggestionsQuery(open ? debouncedDraft : '');

  const options = useMemo<SuggestionOption[]>(() => {
    const queries = (suggestions.data?.queries ?? []).map((query) => ({
      kind: 'query' as const,
      query,
    }));
    const items = (suggestions.data?.items ?? []).map((item) => ({
      kind: 'item' as const,
      item,
    }));
    return [...queries, ...items];
  }, [suggestions.data]);

  const showList = open && searchDraft.trim().length > 0 && options.length > 0;

  const pick = (option: SuggestionOption | undefined) => {
    setOpen(false);
    setActive(-1);
    if (!option) {
      submitSearch(searchDraft);
      return;
    }
    if (option.kind === 'query') {
      submitSearch(option.query.text);
      return;
    }
    const { item } = option;
    if (item.kind === 'album') {
      openAlbum(item.id, { title: item.title, thumbnailUrl: item.thumbnailUrl });
    } else if (item.kind === 'artist') {
      openArtist(item.id, { name: item.title, thumbnailUrl: item.thumbnailUrl });
    } else if (item.kind === 'song') {
      playTrackNow(catalogItemToTrack(item));
    } else {
      submitSearch(item.title);
    }
  };

  return (
    /*
     * Upstream SearchPage pattern: glass backing lives on ::before so the
     * floating autocomplete listbox isn't trapped inside a backdrop root and
     * blurs the scrolling page directly behind it.
     */
    <div className="sticky top-0 z-25 flex justify-center px-[var(--body-gutter)] py-3 before:pointer-events-none before:absolute before:inset-0 before:-z-10 before:bg-[var(--systemHeaderMaterialSover)] before:[backdrop-filter:saturate(180%)_blur(20px)] before:[-webkit-backdrop-filter:saturate(180%)_blur(20px)]">
      <div ref={containerRef} className="relative w-[min(492px,100%)]">
        <form
          className="relative flex items-center"
          role="search"
          onSubmit={(e) => {
            e.preventDefault();
            pick(active >= 0 ? options[active] : undefined);
          }}
        >
          <Search
            size={15}
            strokeWidth={2.4}
            className="pointer-events-none absolute left-3 text-[var(--systemSecondary)]"
            aria-hidden="true"
          />
          <input
            ref={inputRef}
            className="h-[38px] w-full rounded-full border border-[var(--searchBarBorderColor)] bg-[var(--pageBG)] pt-[5px] pr-[34px] pb-[5px] pl-9 type-body text-[var(--systemPrimary)] outline-none placeholder:text-[var(--systemTertiary)] transition-[border-color,box-shadow] duration-200 ease-out focus:border-[var(--keyColor)]/70 focus:shadow-[0_0_0_3px_rgba(var(--keyColor-rgb),0.2)] focus:outline-none [&::-webkit-search-cancel-button]:hidden"
            type="search"
            value={searchDraft}
            placeholder={t('searchPlaceholder')}
            aria-label={t('searchAria')}
            role="combobox"
            aria-expanded={showList}
            aria-controls={listId}
            aria-activedescendant={active >= 0 ? `${listId}-${active}` : undefined}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => {
              setSearchDraft(e.target.value);
              setOpen(true);
              setActive(-1);
            }}
            onFocus={() => setOpen(true)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setOpen(true);
                setActive((i) => Math.min(i + 1, options.length - 1));
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setActive((i) => Math.max(i - 1, -1));
              } else if (e.key === 'Escape') {
                setOpen(false);
                setActive(-1);
                inputRef.current?.blur();
              }
            }}
          />
          {searchDraft && (
            <button
              type="button"
              className="absolute right-2.5 grid size-4 place-items-center rounded-full bg-[var(--systemTertiary)] text-[var(--pageBG)] transition-opacity hover:opacity-90"
              aria-label={t('searchClear')}
              onClick={() => {
                clearSearch();
                setOpen(false);
                setActive(-1);
                inputRef.current?.focus();
              }}
            >
              <X size={11} strokeWidth={3} />
            </button>
          )}
        </form>

        {showList && (
          <ul
            id={listId}
            role="listbox"
            className="animate-menu-in absolute top-[calc(100%+4px)] left-0 z-50 max-h-[min(640px,70vh)] w-[min(420px,100%)] overflow-y-auto rounded-[10px] border border-black/20 bg-[var(--systemStandardThickMaterialSover)] py-1.5 shadow-[inset_0_0_0_1px_rgba(255,255,255,0.2),0_10px_40px_rgba(0,0,0,0.55)] [backdrop-filter:blur(60px)_saturate(2.2)] [-webkit-backdrop-filter:blur(60px)_saturate(2.2)]"
          >
            {options.map((option, i) => {
              const isActive = i === active;
              if (option.kind === 'query') {
                return (
                  <li
                    key={`q-${option.query.text}`}
                    id={`${listId}-${i}`}
                    role="option"
                    aria-selected={isActive}
                    data-active={isActive || undefined}
                    onMouseDown={(e) => e.preventDefault()}
                    onMouseEnter={() => setActive(i)}
                    onClick={() => pick(option)}
                    className="group/option mx-1.5 grid cursor-default grid-cols-[18px_minmax(0,1fr)] items-center gap-x-2 rounded-[5px] px-2 py-1.5 type-body text-[var(--systemSecondary)] data-active:bg-[var(--keyColorBG)] data-active:text-white"
                  >
                    <Search size={13} strokeWidth={2.4} aria-hidden="true" />
                    <span className="truncate">
                      <span className="font-medium text-[var(--systemPrimary)] group-data-active/option:text-white">
                        {option.query.typed}
                      </span>
                      <span>{option.query.rest || (!option.query.typed ? option.query.text : '')}</span>
                    </span>
                  </li>
                );
              }

              const { item } = option;
              const isSong = item.kind === 'song';
              const isArtist = item.kind === 'artist';
              return (
                <li
                  key={`i-${item.kind}-${item.id}`}
                  id={`${listId}-${i}`}
                  role="option"
                  aria-selected={isActive}
                  data-active={isActive || undefined}
                  onMouseDown={(e) => e.preventDefault()}
                  onMouseEnter={() => setActive(i)}
                  onClick={() => pick(option)}
                  className="group/option mx-1.5 mt-1 grid cursor-default grid-cols-[46px_minmax(0,1fr)_auto] items-center gap-x-2.5 rounded-[6px] p-1.5 text-[var(--systemPrimary)] data-active:bg-[var(--keyColorBG)] data-active:text-white"
                >
                  <div
                    className={`artwork-stroke relative size-[46px] shrink-0 overflow-hidden bg-[var(--genericJoeColor)] ${
                      isArtist ? 'rounded-full' : 'rounded-[5px]'
                    }`}
                  >
                    {item.thumbnailUrl ? (
                      <img
                        src={sizedArtwork(item.thumbnailUrl, 60) ?? item.thumbnailUrl}
                        alt={item.title}
                        referrerPolicy="no-referrer"
                        className="size-full object-cover"
                      />
                    ) : (
                      <div className="grid size-full place-items-center text-[var(--systemTertiary)]">
                        {isArtist ? <User size={18} /> : <Disc3 size={18} />}
                      </div>
                    )}
                    {isSong && (
                      <span className="absolute inset-0 grid place-items-center bg-black/45 text-white opacity-0 transition-opacity group-hover/option:opacity-100">
                        <Play size={16} className="ml-0.5 fill-current" />
                      </span>
                    )}
                  </div>

                  <div className="flex min-w-0 flex-col">
                    <span className="truncate type-body-emphasized">{item.title}</span>
                    <span className="mt-px truncate type-callout text-[var(--systemSecondary)] group-data-active/option:text-white/90">
                      {item.subtitle || t(kindLabelKey(item.kind))}
                    </span>
                  </div>

                  {isSong && (
                    <div className="flex items-center gap-0.5 opacity-0 transition-opacity group-hover/option:opacity-100">
                      <button
                        type="button"
                        title={t('playerPlayNext')}
                        aria-label={`${t('playerPlayNext')} ${item.title}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          queueNext(catalogItemToTrack(item));
                          setOpen(false);
                        }}
                        className="grid size-7 place-items-center rounded-full text-[var(--systemSecondary)] hover:bg-white/20 group-data-active/option:text-white"
                      >
                        <ListStart size={14} />
                      </button>
                      <button
                        type="button"
                        title={t('playerAddToQueue')}
                        aria-label={`${t('playerAddToQueue')} ${item.title}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          queueEnd(catalogItemToTrack(item));
                          setOpen(false);
                        }}
                        className="grid size-7 place-items-center rounded-full text-[var(--systemSecondary)] hover:bg-white/20 group-data-active/option:text-white"
                      >
                        <ListEnd size={14} />
                      </button>
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}
