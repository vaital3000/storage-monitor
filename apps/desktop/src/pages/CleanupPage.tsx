import { useMemo, useState } from 'react';
import Button from '../components/Button';
import { useCleanupBatch } from '../hooks/useCleanupBatch';
import ItemDetail from '../components/ItemDetail';
import ItemTable from '../components/ItemTable';
import ModulePage from './ModulePage';
import DockerSummary from '../components/DockerSummary';
import ModuleStrip from '../components/ModuleStrip';
import { useModules } from '../hooks/useModules';
import { countLabel, formatBytes } from '../lib/format';
import { VERDICT_LABELS } from '../lib/items';
import { VERDICT_LEVELS, revealInFinder, type Item, type VerdictLevel } from '../lib/ipc';
import { choiceFor, prune, requestsOf, selectedBytes, type Choice } from '../lib/selection';

/** Safe and Review; Keep is what the design means by "do not offer by default". */
const DEFAULT_LEVELS: ReadonlySet<VerdictLevel> = new Set(['safe', 'review']);

const ALL_MODULES = 'all';

/** The items the filters let through, in the order they came: largest first. */
function filtered(
  items: readonly Item[],
  levels: ReadonlySet<VerdictLevel>,
  module: string,
): Item[] {
  return items.filter(
    (item) => levels.has(item.verdict.level) && (module === ALL_MODULES || item.module === module),
  );
}

/**
 * What the ticked rows are, and the one thing to do with them. It keeps its place in the
 * layout when it has nothing to say, for the reason the Explorer's bar does: a first tick
 * must not slide the next row up under the pointer.
 */
function CleanupBar({
  summary,
  ticked,
  busy,
  error,
  onClean,
  onDismiss,
}: {
  summary: string;
  ticked: number;
  busy: boolean;
  error: string | null;
  onClean: () => void;
  onDismiss: () => void;
}) {
  const shown = ticked > 0 || error !== null;
  return (
    <div
      data-testid="cleanup-bar"
      role="group"
      aria-label="Selection"
      aria-hidden={shown ? undefined : true}
      className={`flex items-center gap-3 rounded-lg border border-neutral-200 bg-white px-3 py-2 dark:border-neutral-800 dark:bg-neutral-900 ${
        shown ? '' : 'invisible'
      }`}
    >
      {error === null ? (
        <p aria-hidden="true" className="truncate text-sm font-medium tabular-nums">
          {summary}
        </p>
      ) : (
        <p role="alert" data-testid="preview-error" className="min-w-0 text-sm">
          <span className="font-medium text-red-700 dark:text-red-400">
            Could not check what would be cleaned
          </span>{' '}
          <span className="font-mono text-xs break-words text-red-700 dark:text-red-300">
            {error}
          </span>{' '}
          <span className="text-muted">Nothing was cleaned.</span>
        </p>
      )}
      <div className="ml-auto flex shrink-0 gap-2">
        {error !== null && <Button onClick={onDismiss}>Dismiss</Button>}
        <Button variant="primary" disabled={busy || ticked === 0} onClick={onClean}>
          Clean…
        </Button>
      </div>
    </div>
  );
}

/**
 * What the modules found, across all of them: filters by verdict and by module, a table to
 * tick from, a detail panel for the row in focus, and batches through the one confirmation
 * dialog of the app (phase 2b design, section 11).
 */
export default function CleanupPage({
  initialModule = ALL_MODULES,
}: { initialModule?: string } = {}) {
  const { modules, items, refresh } = useModules();
  const [levels, setLevels] = useState<ReadonlySet<VerdictLevel>>(DEFAULT_LEVELS);
  const [module, setModule] = useState<string>(initialModule);
  const [selection, setSelection] = useState<ReadonlySet<string>>(new Set());
  const [choices, setChoices] = useState<ReadonlyMap<string, Choice>>(new Map());
  const [focused, setFocused] = useState<string | null>(null);
  const views = useMemo(() => modules.data ?? [], [modules.data]);
  const active = views.find((view) => view.id === module && view.presentation);
  const names = useMemo(() => new Map(views.map((view) => [view.id, view.name])), [views]);
  const all = useMemo(
    () => items.data?.items.filter((item) => item.kind !== 'maintenance') ?? [],
    [items.data],
  );
  const maintenance = items.data?.items.filter((item) => item.kind === 'maintenance') ?? [];
  const visible = useMemo(() => filtered(all, levels, module), [all, levels, module]);
  // Ticks of items that are gone — a batch, a rediscovery — tick nothing on screen, and a
  // batch is only ever the ticked rows the user can see.
  const ticked = useMemo(() => prune(selection, visible), [selection, visible]);
  const focusedItem = visible.find((item) => item.id === focused) ?? null;
  const { busy, previewError, askAbout, dismiss, dialog } = useCleanupBatch(names, () =>
    setSelection(new Set()),
  );

  const changeFilters = (nextLevels: ReadonlySet<VerdictLevel>, nextModule: string) => {
    setLevels(nextLevels);
    setModule(nextModule);
    // Pruned for good, not only hidden: a filter turned back on does not bring back ticks
    // the user stopped seeing.
    setSelection((current) => prune(current, filtered(all, nextLevels, nextModule)));
  };

  const toggleLevel = (level: VerdictLevel) => {
    const next = new Set(levels);
    if (next.has(level)) next.delete(level);
    else next.add(level);
    changeFilters(next, module);
  };

  const requests = requestsOf(visible, ticked, choices);
  const bytes = selectedBytes(visible, ticked, choices);
  const summary =
    ticked.size === 0 ? '' : `${countLabel(ticked.size, 'item')} selected · ${formatBytes(bytes)}`;
  const counts = new Map(
    VERDICT_LEVELS.map((level) => [
      level,
      all.filter(
        (item) =>
          item.verdict.level === level && (module === ALL_MODULES || item.module === module),
      ).length,
    ]),
  );

  if (modules.isError) {
    return (
      <section className="flex h-full flex-col items-center justify-center gap-3 p-8">
        <p role="alert" className="font-mono text-sm text-red-700 dark:text-red-300">
          {String(modules.error)}
        </p>
        <Button onClick={() => void modules.refetch()}>Try again</Button>
      </section>
    );
  }

  if (modules.data !== undefined && views.length === 0) {
    return (
      // The sidebar keeps this page out of reach in such a build; this is for the one that
      // reaches it anyway, before the list that says so has arrived.
      <section className="flex h-full flex-col items-center justify-center gap-2 p-8 text-center">
        <h2 className="text-2xl font-semibold tracking-tight">No cleanup modules in this build</h2>
        <p className="text-sm text-muted">Modules arrive with the next releases.</p>
      </section>
    );
  }

  return (
    <section className="flex h-full min-h-0 flex-col gap-3 p-4" aria-label="Cleanup">
      <header className="flex flex-col gap-2">
        {active ? (
          <div className="flex items-center gap-3">
            <Button onClick={() => changeFilters(levels, ALL_MODULES)}>All modules</Button>
            <h2 className="text-2xl font-semibold tracking-tight">{active.name}</h2>
            <span className="text-sm text-muted">
              {active.id === 'docker' ? '~' : ''}
              {formatBytes(active.totalBytes)} total · {active.id === 'docker' ? '~' : ''}
              {formatBytes(active.safeBytes)} safe
            </span>
            <Button
              className="ml-auto"
              onClick={() => void refresh([active.id])}
              disabled={active.status === 'discovering'}
            >
              {active.status === 'discovering' ? 'Discovering…' : 'Refresh'}
            </Button>
          </div>
        ) : (
          <>
            <h2 className="text-2xl font-semibold tracking-tight">Cleanup</h2>
            <ModuleStrip
              modules={views}
              onOpen={(id) => changeFilters(levels, id)}
              onRefresh={(ids) => void refresh(ids)}
            />
          </>
        )}
        {active?.reason && (
          <p role="alert" className="text-sm text-amber-700">
            {active.reason}
          </p>
        )}
      </header>

      {active?.id === 'docker' && active.status === 'ready' && (
        <DockerSummary
          items={items.data?.items ?? []}
          actions={maintenance.filter((i) => i.module === active.id)}
          disabled={busy || ticked.size > 0}
          onPreview={(item) => askAbout(requestsOf([item], new Set([item.id]), choices))}
        />
      )}
      {active?.id === 'xcode' && active.status === 'ready' && (
        <section
          aria-label="Xcode cleanup"
          className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-neutral-200 bg-white px-3 py-2 text-sm dark:border-neutral-800 dark:bg-neutral-900"
        >
          <p className="text-muted">
            Close Xcode and Simulator before cleaning. Simulator and runtime deletion is permanent.
          </p>
          {maintenance
            .filter((i) => i.module === active.id)
            .map((item) => (
              <Button
                key={item.id}
                title={item.actions[0]?.label}
                disabled={busy || ticked.size > 0}
                onClick={() => askAbout(requestsOf([item], new Set([item.id]), choices))}
              >
                {item.title}
              </Button>
            ))}
        </section>
      )}
      <div className="flex flex-wrap items-center gap-2" data-testid="filters">
        <div role="group" aria-label="Verdicts" className="flex gap-1">
          {VERDICT_LEVELS.map((level) => (
            <button
              key={level}
              type="button"
              aria-pressed={levels.has(level)}
              onClick={() => toggleLevel(level)}
              className={`rounded-md border px-2 py-0.5 text-sm focus-visible:outline-2 focus-visible:outline-blue-500 ${
                levels.has(level)
                  ? 'border-blue-600 bg-blue-50 text-blue-800 dark:border-blue-500 dark:bg-blue-950 dark:text-blue-200'
                  : 'border-neutral-300 text-muted dark:border-neutral-700'
              }`}
            >
              {VERDICT_LABELS[level]} <span className="tabular-nums">{counts.get(level)}</span>
            </button>
          ))}
        </div>
        {!active && views.length > 1 && (
          <label className="flex items-center gap-1.5 text-sm">
            Module
            <select
              value={module}
              onChange={(event) => changeFilters(levels, event.target.value)}
              className="rounded-md border border-neutral-300 bg-white px-1.5 py-0.5 dark:border-neutral-700 dark:bg-neutral-900"
            >
              <option value={ALL_MODULES}>All modules</option>
              {views.map((view) => (
                <option key={view.id} value={view.id}>
                  {view.name}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>

      {/* The count of the selection, announced once: the bar's own copy is `aria-hidden`. */}
      <p role="status" className="sr-only">
        {summary}
      </p>
      <CleanupBar
        summary={summary}
        ticked={ticked.size}
        busy={busy}
        error={previewError}
        onClean={() => askAbout(requests)}
        onDismiss={dismiss}
      />

      {items.data === undefined ? (
        <p className="text-sm text-muted">Loading…</p>
      ) : all.length === 0 && views.some((view) => view.status === 'discovering') ? (
        <p className="text-sm text-muted">Looking for things to clean…</p>
      ) : (
        <div className="flex min-h-0 flex-1 gap-3">
          <div className="min-w-0 flex-1 overflow-auto">
            {active?.presentation ? (
              <ModulePage
                layout={active.presentation}
                items={visible}
                total={active.itemCount}
                moduleNames={names}
                selection={ticked}
                onSelectionChange={setSelection}
                focused={focusedItem?.id ?? null}
                onFocus={setFocused}
              />
            ) : (
              <ItemTable
                items={visible}
                total={items.data.total - maintenance.length}
                moduleNames={names}
                selection={ticked}
                onSelectionChange={setSelection}
                focused={focusedItem?.id ?? null}
                onFocus={setFocused}
              />
            )}
          </div>
          {focusedItem !== null && (
            <aside className="w-72 shrink-0 overflow-auto">
              <ItemDetail
                key={focusedItem.id}
                item={focusedItem}
                moduleName={names.get(focusedItem.module) ?? focusedItem.module}
                choice={choiceFor(focusedItem, choices)}
                onChoice={(choice) =>
                  setChoices((current) => new Map(current).set(focusedItem.id, choice))
                }
                onReveal={(path) => void revealInFinder(path)}
                onClean={() =>
                  askAbout(requestsOf([focusedItem], new Set([focusedItem.id]), choices))
                }
                busy={busy}
              />
            </aside>
          )}
        </div>
      )}

      {dialog}
    </section>
  );
}
