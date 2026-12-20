import { PAGES, type PageEntry, type PageId } from '../lib/pages';

interface SidebarProps {
  page: PageId;
  pages?: readonly PageEntry[];
  onNavigate: (page: PageId) => void;
  versionLabel: string;
}

export default function Sidebar({ page, pages = PAGES, onNavigate, versionLabel }: SidebarProps) {
  return (
    <aside className="flex w-44 shrink-0 flex-col border-r border-neutral-200 bg-neutral-100/90 select-none lg:w-[202px] dark:border-neutral-700/70 dark:bg-neutral-900">
      <nav aria-label="Sections" className="flex-1 overflow-y-auto p-3">
        <ul className="flex flex-col gap-1">
          {pages.map(({ id, label, icon: Icon, available }) => {
            const selected = id === page;
            return (
              <li
                key={id}
                className={
                  id === 'settings'
                    ? 'mt-2 border-t border-neutral-200 pt-3 dark:border-neutral-700/70'
                    : ''
                }
              >
                <button
                  type="button"
                  disabled={!available}
                  onClick={() => onNavigate(id)}
                  aria-current={selected ? 'page' : undefined}
                  title={available ? undefined : 'No cleanup modules available'}
                  className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-base transition-colors focus-visible:outline-2 focus-visible:outline-blue-500 disabled:opacity-50 ${
                    selected
                      ? 'bg-blue-600 font-medium text-white shadow-sm dark:bg-blue-600'
                      : 'text-neutral-700 enabled:hover:bg-neutral-200/80 dark:text-neutral-300 dark:enabled:hover:bg-neutral-800'
                  }`}
                >
                  <Icon aria-hidden="true" className="size-4 shrink-0" strokeWidth={1.85} />
                  <span className="truncate">{label}</span>
                </button>
              </li>
            );
          })}
        </ul>
      </nav>
      <footer className="border-t border-neutral-200 px-4 py-3 text-xs text-muted dark:border-neutral-800">
        Storage Monitor <span data-testid="version">{versionLabel}</span>
      </footer>
    </aside>
  );
}
