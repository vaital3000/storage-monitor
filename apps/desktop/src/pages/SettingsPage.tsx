import { useQueryClient } from '@tanstack/react-query';
import { Check, Folder, FolderPlus, House, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import Button from '../components/Button';
import { useSettings } from '../hooks/useSettings';
import {
  DEFAULT_SETTINGS,
  pickFolder,
  settingsSave,
  type Settings,
  type SettingsView,
} from '../lib/ipc';

const panel =
  'rounded-xl border border-neutral-200 bg-white p-4 dark:border-neutral-800 dark:bg-neutral-900';
const field =
  'rounded-md border border-neutral-300 bg-transparent px-3 py-2 focus:outline-2 focus:outline-blue-500 dark:border-neutral-700';
const radio = 'size-4 shrink-0 accent-blue-600';

export default function SettingsPage({ hasDemo }: { hasDemo: boolean }) {
  const view = useSettings();
  if (view.error)
    return (
      <p className="p-5" role="alert">
        {String(view.error)}
      </p>
    );
  if (!view.data) return <p className="p-5 text-muted">Loading…</p>;
  return <SettingsForm view={view.data} hasDemo={hasDemo} />;
}

function SettingsForm({ view, hasDemo }: { view: SettingsView; hasDemo: boolean }) {
  const client = useQueryClient();
  const { home, settings, warning } = view;
  const [draft, setDraft] = useState(settings);
  const [patterns, setPatterns] = useState(settings.exclusions.join('\n'));
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const dirty =
    JSON.stringify(draft) !== JSON.stringify(settings) ||
    patterns !== settings.exclusions.join('\n');
  const update = (patch: Partial<Settings>) => {
    setDraft({ ...draft, ...patch });
    setSaved(false);
    setError(null);
  };

  async function addFolder() {
    setBusy(true);
    try {
      const folder = await pickFolder();
      if (folder === null) return;
      const folders =
        draft.folders.includes(folder) || folder === home
          ? draft.folders
          : [...draft.folders, folder];
      update({ folders, defaultRoot: folder === home ? null : folder });
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  async function save() {
    setBusy(true);
    setError(null);
    const exclusions = [
      ...new Set(
        patterns
          .split('\n')
          .map((line) => line.trim())
          .filter(Boolean),
      ),
    ];
    const next = { ...draft, exclusions };
    try {
      await settingsSave(next);
      client.setQueryData(['settings'], { home, settings: next, warning: null });
      client.setQueryData(['defaultRoot'], next.defaultRoot ?? home);
      client.removeQueries({ queryKey: ['cleanupItems'] });
      await client.invalidateQueries({ queryKey: ['modules'] });
      setDraft(next);
      setPatterns(exclusions.join('\n'));
      setSaved(true);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form
      className="mx-auto max-w-4xl space-y-4 p-5 text-sm"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <header className="flex items-center justify-between gap-3">
        <h2 className="text-2xl font-semibold tracking-tight">Settings</h2>
        <div className="flex items-center gap-3">
          <span role="status" className="flex items-center gap-1 text-muted">
            {saved && (
              <>
                <Check className="size-4 text-emerald-600" />
                Saved
              </>
            )}
          </span>
          <Button
            disabled={busy}
            onClick={() => {
              update(DEFAULT_SETTINGS);
              setPatterns('');
            }}
          >
            Reset to defaults
          </Button>
          <Button type="submit" variant="primary" disabled={busy || (!dirty && !warning)}>
            Save changes
          </Button>
        </div>
      </header>
      {warning && <p className="rounded-lg bg-amber-100 p-3 text-amber-950">{warning}</p>}
      {error && (
        <p
          role="alert"
          className="rounded-lg bg-red-50 p-3 break-words text-red-800 dark:bg-red-950 dark:text-red-200"
        >
          {error}
        </p>
      )}
      <fieldset disabled={busy} className="min-w-0 space-y-4">
        <section className={panel}>
          <div className="flex items-start justify-between gap-4">
            <div>
              <h3 className="text-base font-semibold">Scan folders</h3>
              <p className="mt-1 text-muted">
                Choose a folder for Overview and Explorer. Cleanup can use all listed folders.
                Protected paths stay blocked.
              </p>
            </div>
            <Button className="shrink-0" onClick={() => void addFolder()}>
              <FolderPlus className="size-4" />
              Add folder
            </Button>
          </div>
          <div className="mt-3 space-y-1" role="radiogroup" aria-label="Scan folder">
            {[home, ...draft.folders].map((path) => {
              const selected = (draft.defaultRoot ?? home) === path;
              const Icon = path === home ? House : Folder;
              return (
                <div
                  key={path}
                  className={`flex min-h-10 items-center rounded-lg border px-3 ${selected ? 'border-blue-200 bg-blue-50 dark:border-blue-900 dark:bg-blue-950/40' : 'border-transparent'}`}
                >
                  <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3 py-2">
                    <input
                      type="radio"
                      className={radio}
                      name="folder"
                      checked={selected}
                      aria-label={path}
                      onChange={() => update({ defaultRoot: path === home ? null : path })}
                    />
                    <Icon className="size-4 shrink-0 text-muted" />
                    <span className="font-mono break-all">{path}</span>
                  </label>
                  {path === home ? (
                    <span className="pl-2 text-xs text-muted">Home</span>
                  ) : (
                    <button
                      type="button"
                      className="ml-2 rounded p-1 text-muted hover:bg-neutral-200 dark:hover:bg-neutral-700"
                      aria-label={`Remove ${path}`}
                      title="Remove from list"
                      onClick={() =>
                        update({
                          folders: draft.folders.filter((item) => item !== path),
                          defaultRoot: selected ? null : draft.defaultRoot,
                        })
                      }
                    >
                      <X className="size-4" />
                    </button>
                  )}
                </div>
              );
            })}
          </div>
          <div className="mt-4 border-t border-neutral-200 pt-4 dark:border-neutral-800">
            <label htmlFor="exclusions" className="font-semibold">
              Exclusion patterns
            </label>
            <p className="mt-1 text-muted">
              One per line. Names match anywhere. Paths start at the scan folder.
            </p>
            <textarea
              id="exclusions"
              rows={3}
              spellCheck={false}
              placeholder={'node_modules\n*.tmp\nProjects/**/build'}
              className={`${field} mt-2 block w-full resize-y font-mono`}
              value={patterns}
              onChange={(event) => {
                setPatterns(event.target.value);
                update({});
              }}
            />
            <p className="mt-2 text-xs text-muted">
              Exclusions only hide scan results. Deleting a parent folder also deletes its hidden
              contents.
            </p>
          </div>
        </section>
        <section className={panel}>
          <h3 className="flex items-center gap-2 text-base font-semibold">
            <Trash2 className="size-4 text-muted" />
            Default deletion mode
          </h3>
          <p className="mt-1 text-muted">
            Sets the first action in Explorer and the initial choice in Overview and Cleanup.
          </p>
          <div className="mt-3 flex gap-6" role="radiogroup" aria-label="Default deletion mode">
            {(['trash', 'permanent'] as const).map((mode) => (
              <label key={mode} className="flex cursor-pointer items-center gap-2 font-medium">
                <input
                  className={radio}
                  type="radio"
                  name="mode"
                  checked={draft.deletionMode === mode}
                  onChange={() => update({ deletionMode: mode })}
                />
                {mode === 'trash' ? 'Move to Trash' : 'Permanent'}
              </label>
            ))}
          </div>
          <p
            className={`mt-2 ${draft.deletionMode === 'trash' ? 'text-muted' : 'text-red-700 dark:text-red-300'}`}
          >
            {draft.deletionMode === 'trash'
              ? 'Empty the Trash to free space.'
              : 'Permanent deletion cannot be undone. Each batch still requires confirmation.'}
          </p>
        </section>
        <section className={panel}>
          <div className="flex items-center justify-between gap-4">
            <div>
              <h3 className="text-base font-semibold">Git Worktrees</h3>
              <p className="mt-1 text-muted">
                Flag inactive, pushed branches for review after this many days.
              </p>
            </div>
            <label className="flex items-center gap-2 text-muted">
              <input
                aria-label="Worktree threshold in days"
                type="number"
                min={1}
                max={3650}
                required
                className={field + ' w-24 text-right tabular-nums'}
                value={draft.worktreeStaleDays || ''}
                onChange={(event) => update({ worktreeStaleDays: Number(event.target.value) })}
              />{' '}
              days
            </label>
          </div>
          <label className="mt-3 flex items-center gap-2 font-medium">
            <input
              type="checkbox"
              className={radio}
              checked={draft.githubPrLookup}
              onChange={(event) => update({ githubPrLookup: event.target.checked })}
            />
            Look up pull requests on GitHub
          </label>
          <p className="mt-1 ml-6 text-xs text-muted">
            Uses the signed-in GitHub CLI to send repository and branch names to github.com. Results
            are cached for five minutes.
          </p>
        </section>
        {(
          [
            {
              name: 'Docker',
              description:
                'Review unused images and exited containers after these periods. Docker cleanup is permanent.',
              fields: [
                ['dockerImageDays', 'Unused images', 'Docker image age in days'],
                ['dockerContainerDays', 'Exited containers', 'Docker exit age in days'],
              ],
            },
            {
              name: 'Xcode',
              description:
                'Mark older build data as Safe. Review idle simulators, unused runtimes and older archives. Simulator and runtime deletion is permanent.',
              fields: [
                ['xcodeDerivedDays', 'DerivedData', 'DerivedData age in days'],
                ['xcodeSimulatorDays', 'Simulator inactivity', 'Simulator inactivity in days'],
                ['xcodeArchiveDays', 'Archives', 'Archive age in days'],
              ],
            },
          ] as const
        ).map(({ name, description, fields }) => (
          <section className={panel} key={name}>
            <h3 className="text-base font-semibold">{name}</h3>
            <p className="mt-1 text-muted">{description}</p>
            <div className="mt-3 grid gap-3 sm:grid-cols-2">
              {fields.map(([key, title, aria]) => (
                <label key={key} className="flex items-center gap-2">
                  <span className="mr-auto">{title}</span>
                  <input
                    aria-label={aria}
                    type="number"
                    min={1}
                    max={3650}
                    required
                    className={field + ' w-20 text-right tabular-nums'}
                    value={draft[key] || ''}
                    onChange={(event) => update({ [key]: Number(event.target.value) })}
                  />
                  <span className="text-muted">days</span>
                </label>
              ))}
            </div>
          </section>
        ))}
        {hasDemo && (
          <section className={`${panel} flex items-center justify-between gap-4`}>
            <div>
              <h3 className="text-base font-semibold">Demo module</h3>
              <p className="mt-1 text-muted">
                Mark items as Safe after this many days without changes. Items marked Keep stay
                protected.
              </p>
            </div>
            <label className="flex items-center gap-2 text-muted">
              <input
                aria-label="Demo threshold in days"
                type="number"
                min={1}
                max={3650}
                required
                className={`${field} w-24 text-right tabular-nums`}
                value={draft.demoStaleDays || ''}
                onChange={(event) => update({ demoStaleDays: Number(event.target.value) })}
              />
              days
            </label>
          </section>
        )}
      </fieldset>
    </form>
  );
}
