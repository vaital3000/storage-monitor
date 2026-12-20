import { FolderCode, SquareArrowOutUpRight } from 'lucide-react';
import { describeFact } from '../lib/facts';
import { openItemLink, type Item } from '../lib/ipc';
import { Fragment, useState } from 'react';
import type { Choice } from '../lib/selection';
import { itemSize } from '../lib/items';
import Button from './Button';
import VerdictBadge from './VerdictBadge';

interface ItemDetailProps {
  item: Item;
  moduleName: string;
  choice: Choice;
  onChoice: (choice: Choice) => void;
  onReveal: (path: string) => void;
  /** "Clean…" for this item alone, with the choice made here. */
  onClean: () => void;
  /** A batch is being checked or run: nothing here may start another. */
  busy: boolean;
}

const SECTION = 'flex flex-col gap-1';
const HEADING = 'text-xs font-medium tracking-wide text-muted uppercase';

function WrappedPath({ path }: { path: string }) {
  return path.split('/').map((part, index) => (
    <Fragment key={index}>
      {index > 0 && (
        <>
          /<wbr />
        </>
      )}
      {part}
    </Fragment>
  ));
}

function Workspace({ item }: { item: Item }) {
  const path = item.facts.find((f) => f.key === 'workspace');
  const status = item.facts.find((f) => f.key === 'workspaceStatus');
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center gap-1.5">
        <FolderCode className="size-4 text-muted" />
        <h4 className={HEADING}>Workspace</h4>
        {status && <span className="ml-auto text-xs text-muted">{describeFact(status.value)}</span>}
      </div>
      <p className="font-mono text-xs leading-relaxed wrap-anywhere select-text">
        {path ? (
          <WrappedPath path={describeFact(path.value)} />
        ) : (
          'No workspace path recorded by Xcode.'
        )}
      </p>
    </div>
  );
}

/**
 * Everything the module said about one item — where it is, why the verdict is what it is,
 * the facts it found — and what to do with it: the action, its options, and a button that
 * cleans this item alone. A force option is drawn in the danger style and says what it
 * overrides, because turning it on is the one way to clean an item the module wants kept.
 */
export default function ItemDetail({
  item,
  moduleName,
  choice,
  onChoice,
  onReveal,
  onClean,
  busy,
}: ItemDetailProps) {
  const [linkError, setLinkError] = useState<string | null>(null);
  const action = item.actions.find((spec) => spec.id === choice.action);
  const project = item.module === 'xcode' && item.kind === 'derivedData';
  const facts = project
    ? item.facts.filter((f) => !['workspace', 'workspaceStatus', 'state'].includes(f.key))
    : item.facts;
  const location = item.path !== null && (
    <p className="flex min-w-0 items-center gap-1">
      <span
        className={
          project ? 'font-mono text-xs wrap-anywhere select-text' : 'truncate font-mono text-xs'
        }
        title={item.path}
      >
        {project ? <WrappedPath path={item.path} /> : item.path}
      </span>
      <button
        type="button"
        aria-label="Reveal in Finder"
        title="Reveal in Finder"
        onClick={() => item.path !== null && onReveal(item.path)}
        className="shrink-0 rounded p-0.5 text-muted hover:text-neutral-700 focus-visible:outline-2 focus-visible:outline-blue-500 dark:hover:text-neutral-200"
      >
        <SquareArrowOutUpRight className="size-3.5" />
      </button>
    </p>
  );
  const toggleOption = (id: string, on: boolean) => {
    const options = on ? [...choice.options, id] : choice.options.filter((option) => option !== id);
    onChoice({ ...choice, options });
  };
  return (
    <section
      aria-label="Details"
      data-testid="item-detail"
      className="flex flex-col gap-4 rounded-lg border border-neutral-200 bg-white p-4 dark:border-neutral-800 dark:bg-neutral-900"
    >
      <header className="flex flex-col gap-1">
        <h3 className="text-base font-semibold wrap-anywhere">{item.title}</h3>
        {project ? (
          <p className="text-sm text-muted">DerivedData · {itemSize(item)}</p>
        ) : (
          <>
            <p className="text-sm text-muted">
              {[moduleName, item.subtitle]
                .filter((part) => part !== null && part !== '')
                .join(' · ')}
            </p>
            <p className="text-sm tabular-nums">{itemSize(item)}</p>
          </>
        )}
        {!project && location}
      </header>

      {project && <Workspace item={item} />}
      <div className={SECTION}>
        <div className={project ? 'flex items-center justify-between' : SECTION}>
          <h4 className={HEADING}>{project ? 'Can I delete it?' : 'Verdict'}</h4>
          <div>
            <VerdictBadge level={item.verdict.level} />
          </div>
        </div>
        <ul
          data-testid="reasons"
          className={project ? 'space-y-1.5 text-sm' : 'list-disc pl-4 text-sm'}
        >
          {item.verdict.reasons.map((reason) => (
            <li key={reason.code}>{reason.text}</li>
          ))}
        </ul>
      </div>

      {project && location && (
        <div className={SECTION}>
          <h4 className={HEADING}>Cleanup target</h4>
          {location}
          <p className="text-xs text-muted">
            Only the DerivedData folder above is targeted. Close Xcode and Simulator first.
          </p>
        </div>
      )}

      {facts.length > 0 && (
        <div className={SECTION}>
          <h4 className={HEADING}>Facts</h4>
          <dl data-testid="facts" className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-sm">
            {facts.map((fact) => (
              <div key={fact.key} className="contents">
                <dt className="text-muted">
                  {project && fact.key === 'lastUsed' ? 'Modified' : fact.label}
                </dt>
                <dd className="min-w-0 truncate" title={describeFact(fact.value)}>
                  {fact.value.type === 'link' ? (
                    <button
                      type="button"
                      className="inline-flex items-center gap-1 text-blue-600 hover:underline dark:text-blue-400"
                      title={fact.value.value.url}
                      onClick={() => {
                        setLinkError(null);
                        void openItemLink(item.id, fact.key).catch((error: unknown) =>
                          setLinkError(String(error)),
                        );
                      }}
                    >
                      {fact.value.value.label}
                      <SquareArrowOutUpRight className="size-3" />
                    </button>
                  ) : (
                    describeFact(fact.value)
                  )}
                </dd>
              </div>
            ))}
          </dl>
          {linkError && (
            <p role="alert" className="text-sm text-red-600">
              {linkError}
            </p>
          )}
        </div>
      )}

      <div className={SECTION}>
        <h4 className={HEADING}>Action</h4>
        {item.actions.length > 1 ? (
          <fieldset className="flex flex-col gap-1">
            <legend className="sr-only">What to do</legend>
            {item.actions.map((spec) => (
              <label key={spec.id} className="flex items-center gap-1.5 text-sm">
                <input
                  type="radio"
                  name={`action-${item.id}`}
                  checked={choice.action === spec.id}
                  disabled={busy}
                  // A different action has different options: start from its defaults.
                  onChange={() =>
                    onChoice({
                      action: spec.id,
                      options: spec.options.filter((o) => o.default).map((o) => o.id),
                    })
                  }
                  className="size-4 accent-blue-600"
                />
                {spec.label}
              </label>
            ))}
          </fieldset>
        ) : (
          <p className="text-sm">{action?.label ?? 'Nothing can be done with it'}</p>
        )}
        {action !== undefined &&
          action.options.map((option) => (
            <label
              key={option.id}
              className={`flex items-start gap-1.5 text-sm ${
                option.force ? 'text-red-700 dark:text-red-400' : ''
              }`}
            >
              <input
                type="checkbox"
                checked={choice.options.includes(option.id)}
                disabled={busy}
                onChange={(event) => toggleOption(option.id, event.target.checked)}
                className="mt-0.5 size-4 accent-red-600"
              />
              <span className="flex flex-col">
                {option.label}
                {option.force && (
                  <span className="text-xs">Overrides the Keep verdict of this item.</span>
                )}
              </span>
            </label>
          ))}
      </div>

      <Button disabled={busy || action === undefined} onClick={onClean}>
        Clean…
      </Button>
    </section>
  );
}
