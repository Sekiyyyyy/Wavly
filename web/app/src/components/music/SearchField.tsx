import { Search, X } from 'lucide-react';
import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { useSuggestions } from '@/data/music/queries';
import type { MusicItem } from '@/data/music/types';
import { Artwork } from './Artwork';
import { hrefFor } from './links';
import { playTrack, toTrack } from './play';
import { TrackMenu } from './TrackMenu';

type Option = { kind: 'query'; text: string; typed: string; rest: string } | { kind: 'item'; item: MusicItem };

/**
 * Modern Spotlight-inspired search field and suggestion popover:
 * - Soft focus elevation, generous icon padding, quiet clear button
 * - Flush-width animated rounded dropdown with semantic theme surfaces
 * - Calm tonal keyboard/hover highlight (no harsh neon brick) & grouped divider
 */
export function SearchField({
  initial,
  onSearch,
  className = 'w-[min(460px,100%)]',
  placeholder = 'Artists, Songs, Lyrics, and More',
}: {
  initial: string;
  onSearch: (query: string) => void;
  className?: string;
  placeholder?: string;
}) {
  const [value, setValue] = useState(initial);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const input = useRef<HTMLInputElement>(null);
  const listId = useId();
  const navigate = useNavigate();
  const suggestions = useSuggestions(open ? value : '');
  const menuOpen = useRef(false);
  const onMenuOpenChange = useCallback((isOpen: boolean) => {
    const wasOpen = menuOpen.current;
    menuOpen.current = isOpen;
    if (!isOpen && wasOpen) setOpen(false);
  }, []);

  useEffect(() => setValue(initial), [initial]);

  const queryOptions = (suggestions.data?.queries ?? []).map((q) => ({ kind: 'query' as const, ...q }));
  const itemOptions = (suggestions.data?.items ?? []).map((item) => ({ kind: 'item' as const, item }));
  const options: Option[] = [...queryOptions, ...itemOptions];
  const showList = open && value.trim().length > 0 && options.length > 0;

  const pick = (option: Option | undefined) => {
    if (menuOpen.current) return;
    setOpen(false);
    setActive(-1);
    if (!option) return onSearch(value.trim());
    if (option.kind === 'query') {
      setValue(option.text);
      return onSearch(option.text);
    }
    const href = hrefFor(option.item);
    if (href) navigate(href);
    else playTrack(option.item);
  };

  return (
    <div className={`relative ${className}`}>
      <form
        className="group/search relative flex items-center"
        role="search"
        onSubmit={(e) => {
          e.preventDefault();
          pick(active >= 0 ? options[active] : undefined);
        }}
      >
        <Search
          size={15}
          strokeWidth={2.1}
          className="pointer-events-none absolute left-3.5 text-tertiary transition-colors duration-150 group-focus-within/search:text-primary"
          aria-hidden="true"
        />
        <input
          ref={input}
          className="h-[38px] w-full rounded-pill border border-(--panel-stroke) bg-(--field-bg) [box-shadow:var(--field-edge)] pr-9 pl-10 type-body text-primary placeholder:text-tertiary transition-[background-color,border-color,box-shadow] duration-180 ease-out hover:bg-quaternary/60 focus:border-divider focus:bg-opaque-shelf focus:shadow-[0_4px_20px_rgba(0,0,0,0.22)] [&::-webkit-search-cancel-button]:hidden"
          type="search"
          value={value}
          placeholder={placeholder}
          aria-label="Search"
          role="combobox"
          aria-expanded={showList}
          aria-controls={listId}
          aria-activedescendant={active >= 0 ? `${listId}-${active}` : undefined}
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => {
            setValue(e.target.value);
            setOpen(true);
            setActive(-1);
          }}
          onFocus={() => setOpen(true)}
          onBlur={() =>
            setTimeout(() => {
              if (!menuOpen.current) setOpen(false);
            }, 130)
          }
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') {
              e.preventDefault();
              setActive((i) => Math.min(i + 1, options.length - 1));
            } else if (e.key === 'ArrowUp') {
              e.preventDefault();
              setActive((i) => Math.max(i - 1, -1));
            } else if (e.key === 'Escape') {
              setOpen(false);
            }
          }}
        />
        {value && (
          <button
            type="button"
            className="absolute right-2.5 grid size-5 cursor-pointer place-items-center rounded-full bg-quaternary text-secondary transition-colors hover:bg-tracklist-hover hover:text-primary"
            aria-label="Clear"
            onClick={() => {
              setValue('');
              input.current?.focus();
            }}
          >
            <X size={11} strokeWidth={2.5} />
          </button>
        )}
      </form>

      {showList && (
        <ul
          id={listId}
          className="absolute top-[calc(100%+8px)] left-0 z-(--z-contextual-menus) max-h-[min(560px,68vh)] w-full min-w-[320px] origin-top animate-[menu-in_0.16s_cubic-bezier(0.22,1,0.36,1)] overflow-y-auto overscroll-none rounded-[14px] border border-(--panel-stroke) bg-(--popover-bg) p-1.5 shadow-[0_24px_60px_var(--dialogShadowColor)] backdrop-blur-2xl [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
          role="listbox"
        >
          {options.map((option, i) => {
            const item = option.kind === 'item' ? option.item : null;
            const playable = item !== null && (item.kind === 'song' || item.kind === 'video');
            const isFirstItem = option.kind === 'item' && queryOptions.length > 0 && i === queryOptions.length;

            return (
              <li
                key={option.kind === 'query' ? `q-${option.text}` : `i-${option.item.id}`}
                id={`${listId}-${i}`}
                role="option"
                aria-selected={i === active}
                data-active={i === active || undefined}
                onMouseDown={(e) => e.preventDefault()}
                onMouseEnter={() => setActive(i)}
                onClick={() => pick(option)}
                className={isFirstItem ? 'mt-1.5 border-t border-divider/80 pt-1.5' : undefined}
              >
                {option.kind === 'query' ? (
                  <div
                    className={`flex h-8 cursor-pointer items-center gap-2.5 rounded-[8px] px-2.5 type-body transition-colors duration-100 ${
                      i === active ? 'bg-quaternary text-primary' : 'text-secondary'
                    }`}
                  >
                    <Search size={13} strokeWidth={2} className="flex-none text-tertiary" aria-hidden="true" />
                    <span className="truncate">
                      <span className="font-medium text-primary">{option.typed}</span>
                      <span>{option.rest}</span>
                    </span>
                  </div>
                ) : (
                  <div
                    className={`group/option grid cursor-pointer items-center gap-x-3 rounded-[9px] px-2 py-1.5 transition-colors duration-100 ${
                      playable ? 'grid-cols-[42px_minmax(0,1fr)_auto]' : 'grid-cols-[42px_minmax(0,1fr)]'
                    } ${i === active ? 'bg-quaternary' : ''}`}
                  >
                    <div className="size-[42px] flex-none overflow-hidden rounded-[7px]">
                      <Artwork
                        src={option.item.thumbnail}
                        displayWidth={42}
                        radius={option.item.kind === 'artist' ? '50%' : '7px'}
                      />
                    </div>
                    <div className="flex min-w-0 flex-col">
                      <span className="truncate type-body font-medium text-primary">{option.item.title}</span>
                      <span className="mt-0.5 truncate type-caption-2 text-secondary">
                        {option.item.subtitle || kindLabel(option.item.kind)}
                      </span>
                    </div>
                    {playable && item && (
                      <TrackMenu
                        track={toTrack(item)}
                        onOpenChange={onMenuOpenChange}
                        className="grid size-7 place-items-center rounded-full text-secondary opacity-0 transition-opacity duration-120 group-hover/option:opacity-100 focus-visible:opacity-100 hover:bg-quinary hover:text-primary data-open:opacity-100"
                      />
                    )}
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function kindLabel(kind: MusicItem['kind']): string {
  return {
    song: 'Song',
    video: 'Video',
    album: 'Album',
    playlist: 'Playlist',
    'spotify-playlist': 'Spotify Playlist',
    artist: 'Artist',
    episode: 'Episode',
    podcast: 'Podcast',
    unknown: '',
  }[kind];
}
