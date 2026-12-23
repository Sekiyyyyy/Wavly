import { ChevronLeft, ChevronRight, Download, PanelRight } from 'lucide-react';
import { useLocation, useNavigate, useSearchParams } from 'react-router';
import { PrefetchLink } from '@/components/PrefetchLink';
import { SearchField } from '@/components/music/SearchField';
import { isInstalledNativeApp } from '@/lib/platform';
import { useUi } from '@/state/ui';

const ghostBtn =
  'grid size-8 flex-none cursor-pointer place-items-center rounded-full text-secondary transition-colors hover:bg-quinary hover:text-primary';

/**
 * Calm, zero-duplication top bar:
 * - Left: Back / Forward history chevrons
 * - Center: Focused global search bar
 * - Right: Now-Playing dock toggle + Download App. The account is at the foot of the sidebar.
 */
export function TopBar() {
  const navigate = useNavigate();
  const location = useLocation();
  const [params] = useSearchParams();
  const rightDockOpen = useUi((s) => s.rightDockOpen);
  const toggleRightDock = useUi((s) => s.toggleRightDock);

  const initialQuery = location.pathname === '/search' ? (params.get('q') ?? '') : '';

  const handleSearch = (query: string) => {
    const trimmed = query.trim();
    if (trimmed) {
      navigate(`/search?q=${encodeURIComponent(trimmed)}`);
    } else if (location.pathname === '/search') {
      navigate('/search');
    }
  };

  return (
    <header
      className="sticky top-0 z-[calc(var(--z-default)+8)] flex h-[56px] items-center justify-between gap-4 px-(--body-gutter) max-sm:hidden before:pointer-events-none before:absolute before:inset-0 before:-z-1 before:border-b before:border-(--header-line) before:bg-header-material before:[backdrop-filter:var(--header-filter)]"
      aria-label="Top navigation"
    >
      <div className="flex items-center gap-0.5">
        <button type="button" className={ghostBtn} onClick={() => navigate(-1)} aria-label="Back" title="Back">
          <ChevronLeft size={18} strokeWidth={2} />
        </button>
        <button type="button" className={ghostBtn} onClick={() => navigate(1)} aria-label="Forward" title="Forward">
          <ChevronRight size={18} strokeWidth={2} />
        </button>
      </div>

      <div className="flex min-w-0 flex-1 justify-center">
        <SearchField
          initial={initialQuery}
          onSearch={handleSearch}
          className="w-[min(420px,100%)]"
          placeholder="Search songs, artists, albums…"
        />
      </div>

      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={toggleRightDock}
          className={`${ghostBtn} ${rightDockOpen ? 'bg-quinary text-primary' : ''}`}
          aria-label={rightDockOpen ? 'Hide Now Playing panel' : 'Show Now Playing panel'}
          aria-pressed={rightDockOpen}
          title={rightDockOpen ? 'Hide Now Playing panel' : 'Show Now Playing panel'}
        >
          <PanelRight size={16} strokeWidth={1.9} />
        </button>

        {!isInstalledNativeApp() && (
          <PrefetchLink
            to="/download"
            className="inline-flex h-8 flex-none items-center gap-1.5 rounded-pill bg-quaternary px-3.5 type-callout-medium text-primary transition-colors hover:bg-tracklist-hover"
          >
            <Download size={14} strokeWidth={2.1} />
            <span>Download App</span>
          </PrefetchLink>
        )}
      </div>
    </header>
  );
}
