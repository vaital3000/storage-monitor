import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import {
  ArrowUpRight,
  ArrowRight,
  ChartNoAxesCombined,
  ChevronRight,
  CircleCheck,
  Container,
  FlaskConical,
  Folder,
  FolderOpen,
  GitBranch,
  Hammer,
  HardDrive,
  Layers,
  RefreshCw,
  ScanLine,
  Sparkles,
  TriangleAlert,
  type LucideIcon,
} from 'lucide-react';
import Button from '../components/Button';
import VolumeSummary from '../components/VolumeSummary';
import { useCleanupBatch } from '../hooks/useCleanupBatch';
import { useModuleList } from '../hooks/useModules';
import { useScan, type ScanController } from '../hooks/useScan';
import {
  basename,
  countLabel,
  formatBytes,
  formatDelta,
  formatDuration,
  formatTimestamp,
  shortenPath,
} from '../lib/format';
import {
  defaultRoot,
  diskUsage,
  safeCleanupRequests,
  topGrowers,
  treeNodeId,
  type ModuleView,
  type NodeId,
} from '../lib/ipc';

interface Props {
  onExplore: (id?: NodeId) => void;
  onCleanup: (module?: string) => void;
}
const panel =
  'min-w-0 rounded-2xl border border-neutral-200 bg-white shadow-sm shadow-black/[0.025] dark:border-neutral-700/80 dark:bg-neutral-800/60';
const link =
  'inline-flex shrink-0 items-center gap-1 rounded text-sm font-medium text-blue-700 hover:underline disabled:opacity-50 dark:text-blue-400';
const row =
  'group flex w-full min-w-0 items-center gap-3 rounded-lg px-2 text-left hover:bg-neutral-100 focus-visible:outline-2 focus-visible:outline-blue-500 dark:hover:bg-neutral-700/60';
const errorText = 'break-words text-sm text-red-700 dark:text-red-300';
const moduleStyles: Record<string, [LucideIcon, string, string]> = {
  'git-worktrees': [
    GitBranch,
    'bg-orange-50 text-orange-700 dark:bg-orange-950 dark:text-orange-300',
    'bg-orange-400',
  ],
  docker: [
    Container,
    'bg-blue-50 text-blue-700 dark:bg-blue-950 dark:text-blue-300',
    'bg-blue-500',
  ],
  xcode: [
    Hammer,
    'bg-violet-50 text-violet-700 dark:bg-violet-950 dark:text-violet-300',
    'bg-violet-500',
  ],
  demo: [
    FlaskConical,
    'bg-teal-50 text-teal-700 dark:bg-teal-950 dark:text-teal-300',
    'bg-teal-500',
  ],
};

function ScanSummary({ scan, onExplore }: { scan: ScanController; onExplore: Props['onExplore'] }) {
  const { status, hasResult } = scan;
  const running = status.state === 'running';
  const cancelled = status.state === 'cancelled';
  const Icon =
    cancelled || status.state === 'failed' ? TriangleAlert : hasResult ? CircleCheck : ScanLine;
  return (
    <div className="flex h-full flex-col justify-center">
      <div className="flex items-center justify-between gap-2">
        <h3 className="flex items-center gap-2 text-lg font-semibold">
          <Icon
            className={`size-4 ${cancelled || status.state === 'failed' ? 'text-amber-600' : hasResult ? 'text-teal-600' : 'text-muted'}`}
          />
          <span role="status">
            {!scan.ready
              ? 'Loading…'
              : running
                ? 'Scanning…'
                : cancelled
                  ? 'Scan cancelled'
                  : status.state === 'failed'
                    ? 'Scan failed'
                    : hasResult
                      ? 'Last scan'
                      : 'Folder scan'}
          </span>
        </h3>
        {hasResult && (
          <button type="button" className={link} onClick={() => onExplore()}>
            Open Explorer <ArrowRight className="size-3.5" />
          </button>
        )}
      </div>
      {running || hasResult ? (
        <>
          {running ? (
            <div
              role="progressbar"
              aria-label="Scanning"
              className="relative my-2 h-1.5 overflow-hidden rounded-full bg-neutral-100 dark:bg-neutral-700"
            >
              <div className="animate-indeterminate absolute inset-y-0 w-1/3 bg-blue-500" />
            </div>
          ) : (
            status.startedAt && (
              <time className="mt-1 text-sm text-muted" dateTime={status.startedAt}>
                {formatTimestamp(status.startedAt)}
              </time>
            )
          )}
          <dl className="my-4 grid grid-cols-3 gap-2">
            {(
              [
                ['Scanned', formatBytes(status.bytes)],
                ['Files', status.files.toLocaleString('en-US')],
                ['Folders', status.dirs.toLocaleString('en-US')],
              ] as const
            ).map(([label, value]) => (
              <div key={label} className="min-w-0">
                <dt className="text-sm text-muted">{label}</dt>
                <dd className="mt-0.5 text-base font-semibold tabular-nums lg:text-lg xl:text-xl">
                  {value}
                </dd>
              </div>
            ))}
          </dl>
          {running ? (
            <p title={status.currentPath} className="truncate font-mono text-xs text-muted">
              {shortenPath(status.currentPath, 52)}
            </p>
          ) : (
            <p className="text-sm text-muted">
              {cancelled ? 'Partial results · ' : ''}
              {formatDuration(status.durationMs)}
              {status.errors > 0 && (
                <span className="text-amber-700 dark:text-amber-400">
                  {' '}
                  · {countLabel(status.errors, 'read error')}
                </span>
              )}
            </p>
          )}
        </>
      ) : status.state === 'failed' ? (
        <p className={errorText + ' mt-3'} role="alert">
          {status.error}
        </p>
      ) : (
        <p className="mt-3 max-w-sm text-base leading-relaxed text-muted">
          Scan this folder to see what grew since your last scan. Cleanup modules also check their
          own locations.
        </p>
      )}
    </div>
  );
}

function Growers({
  scan,
  onExplore,
  disabled,
}: {
  scan: ScanController;
  onExplore: Props['onExplore'];
  disabled: boolean;
}) {
  const { status, generation } = scan;
  const compare = status.state === 'done' && status.hasPrevious;
  const growers = useQuery({
    queryKey: ['topGrowers', generation],
    queryFn: () => topGrowers(5),
    staleTime: Infinity,
    enabled: compare,
  });
  const [notice, setNotice] = useState<string | null>(null);
  async function open(path: string) {
    setNotice(null);
    try {
      const id = await treeNodeId(path);
      if (id === null)
        setNotice('This folder is no longer in the tree. Rescan to update the comparison.');
      else onExplore(id);
    } catch (e) {
      setNotice(String(e));
    }
  }
  const entries = growers.data ?? [];
  const empty =
    status.state === 'running'
      ? 'Comparing folders when the scan finishes.'
      : status.state === 'cancelled'
        ? 'Partial scans are not saved. Complete a scan to compare folders.'
        : status.state !== 'done'
          ? 'Run a scan to see which folders grew most.'
          : !compare
            ? 'Scan again with the same folder and exclusions to compare sizes.'
            : growers.isPending
              ? 'Reading changes…'
              : 'No folders grew since the previous scan.';
  return (
    <section className={panel + ' flex flex-col p-5'} aria-label="Top growers">
      <h3 className="text-xl font-semibold">Top growers</h3>
      {compare && status.previousTakenAt && (
        <p className="mt-1 text-sm text-muted">Since {formatTimestamp(status.previousTakenAt)}</p>
      )}
      {compare && growers.isError ? (
        <div role="alert" className="mt-4">
          <p className={errorText}>{String(growers.error)}</p>
          <Button className="mt-2" onClick={() => void growers.refetch()}>
            Retry comparison
          </Button>
        </div>
      ) : compare && entries.length > 0 ? (
        <ol className="mt-3 -mx-2 divide-y divide-neutral-100 dark:divide-neutral-700">
          {entries.map((entry) => {
            const title = basename(entry.path);
            const parent = entry.path.slice(0, entry.path.lastIndexOf('/')) || '/';
            return (
              <li key={entry.path}>
                <button
                  type="button"
                  aria-label={`Open ${entry.path} in Explorer`}
                  disabled={disabled}
                  onClick={() => void open(entry.path)}
                  className={row + ' py-2.5'}
                  title={entry.path}
                >
                  <Folder className="size-5 shrink-0 fill-blue-100 text-blue-500 dark:fill-blue-950" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium">{title}</span>
                    <span className="block truncate text-xs text-muted">
                      {shortenPath(parent, 41)}
                    </span>
                  </span>
                  <span className="shrink-0 text-right text-sm tabular-nums">
                    <span className="flex items-center justify-end gap-0.5 font-semibold text-amber-700 dark:text-amber-400">
                      <ArrowUpRight className="size-3.5" />
                      {formatDelta(entry.delta)}
                    </span>
                    <span className="mt-0.5 block text-xs text-muted">
                      {formatBytes(entry.before)} → {formatBytes(entry.after)}
                    </span>
                  </span>
                  <ChevronRight className="size-3.5 shrink-0 text-neutral-400 group-hover:text-blue-600" />
                </button>
              </li>
            );
          })}
        </ol>
      ) : (
        <div className="flex min-h-40 flex-1 flex-col items-center justify-center gap-3 text-center text-muted">
          <ChartNoAxesCombined strokeWidth={1.5} className="size-9 text-blue-500" />
          <p className="max-w-60">{empty}</p>
        </div>
      )}
      {compare && notice && (
        <p className={errorText} role="alert">
          {notice}
        </p>
      )}
    </section>
  );
}

function moduleDetail(view: ModuleView) {
  switch (view.status) {
    case 'discovering':
      return 'Checking…';
    case 'idle':
      return 'Not checked';
    case 'failed':
      return view.reason ?? 'Check failed';
    case 'unavailable':
      return view.reason ?? 'Unavailable';
    case 'ready':
      return view.reclaimableCount
        ? countLabel(view.reclaimableCount, 'safe item')
        : 'No individual Safe actions';
  }
}

export default function OverviewPage({ onExplore, onCleanup }: Props) {
  const scan = useScan();
  const { status, generation } = scan;
  const root = useQuery({ queryKey: ['defaultRoot'], queryFn: defaultRoot, staleTime: Infinity });
  const path = status.root ?? root.data;
  const disk = useQuery({
    queryKey: ['diskUsage', generation, path],
    queryFn: () => diskUsage(path),
    enabled: scan.ready && !!path,
    staleTime: Infinity,
  });
  const { modules, refresh } = useModuleList();
  const views = modules.data ?? [];
  const names = new Map(views.map((view) => [view.id, view.name]));
  const { busy, askAbout, previewError, dismiss, dialog } = useCleanupBatch(
    names,
    () => void scan.refresh(),
  );
  const [refreshError, setRefreshError] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const discovering = checking || views.some((m) => m.status === 'discovering');
  const running = status.state === 'running';
  const idle = views.every((m) => m.status === 'idle');
  const ready = views.some((m) => m.status === 'ready');
  const count = views.reduce((n, m) => n + m.reclaimableCount, 0);
  const bytes = views.reduce((n, m) => n + m.reclaimableBytes, 0);
  const cache = views.find((m) => m.id === 'docker' && m.status === 'ready')?.safeWithoutAction
    .cache;
  const disabled =
    busy || running || discovering || modules.isFetching || modules.isError || !!refreshError;
  async function check() {
    if (discovering || busy) return;
    if (previewError) dismiss();
    setChecking(true);
    setRefreshError(null);
    try {
      await refresh();
    } catch (e) {
      setRefreshError(String(e));
    } finally {
      setChecking(false);
    }
  }
  function start() {
    void scan.start();
    if (views.length || modules.isPending) void check();
  }
  return (
    <section
      aria-label="Storage overview"
      className="mx-auto flex max-w-[1280px] flex-col gap-4 p-5 lg:px-7"
    >
      <header className="flex items-center justify-between gap-4">
        <div className="min-w-0">
          <h2 className="text-[24px] leading-tight font-semibold tracking-tight">Overview</h2>
          <div className="mt-1 flex items-center gap-1.5 text-sm text-muted">
            <FolderOpen className="size-3.5 shrink-0" />
            <span title={path} className="truncate">
              {path ?? (root.error ? String(root.error) : '…')}
            </span>
          </div>
        </div>
        {running ? (
          <Button onClick={() => void scan.cancel()} disabled={scan.cancelling}>
            {scan.cancelling ? 'Cancelling…' : 'Cancel'}
          </Button>
        ) : (
          <Button
            variant="primary"
            className="min-h-8 shrink-0"
            disabled={!scan.ready || busy}
            onClick={start}
          >
            {scan.hasResult ? <RefreshCw className="size-4" /> : <ScanLine className="size-4" />}
            {scan.hasResult ? 'Rescan' : status.state === 'failed' ? 'Retry scan' : 'Scan'}
          </Button>
        )}
      </header>
      <div className={panel + ' grid grid-cols-2 items-stretch px-5 py-4 lg:px-6'}>
        <div className="flex min-w-0 flex-col justify-center pr-5 lg:pr-9">
          {disk.data ? (
            <VolumeSummary usage={disk.data} />
          ) : disk.isError ? (
            <div role="alert">
              <p className={errorText}>{String(disk.error)}</p>
              <Button className="mt-2" onClick={() => void disk.refetch()}>
                Retry disk usage
              </Button>
            </div>
          ) : (
            <p className="flex gap-2 text-muted">
              <HardDrive className="size-4" />
              {root.isError ? 'Volume unavailable' : 'Reading volume…'}
            </p>
          )}
        </div>
        <div className="min-w-0 border-l border-neutral-200 pl-5 lg:pl-9 dark:border-neutral-700">
          <ScanSummary scan={scan} onExplore={onExplore} />
        </div>
      </div>
      <div className="grid gap-5 min-[1024px]:grid-cols-2">
        <section className={panel + ' flex flex-col p-5'} aria-label="Reclaimable now">
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-xl font-semibold">Reclaimable now</h3>
            {views.length > 0 && (
              <button
                type="button"
                className={link}
                onClick={() => void check()}
                disabled={busy || discovering}
              >
                <RefreshCw className={`size-3.5 ${discovering ? 'animate-spin' : ''}`} />
                {discovering ? 'Checking…' : idle ? 'Check modules' : 'Refresh modules'}
              </button>
            )}
          </div>
          {modules.isError ? (
            <div role="alert" className="my-3">
              <p className={errorText}>{String(modules.error)}</p>
              <Button className="mt-2" onClick={() => void modules.refetch()}>
                Retry modules
              </Button>
            </div>
          ) : views.length === 0 ? (
            <p className="my-3 text-muted">
              {modules.isPending ? 'Loading…' : 'No cleanup modules available.'}
            </p>
          ) : (
            <>
              {!ready || refreshError ? (
                <p className="mt-2 text-sm text-muted">
                  {discovering
                    ? 'Checking cleanup modules…'
                    : idle
                      ? 'Check modules to estimate space from Safe items.'
                      : 'No estimates available.'}
                </p>
              ) : (
                <div className="mt-2">
                  <div className="flex flex-wrap items-baseline gap-x-2">
                    <strong
                      data-testid="reclaimable"
                      className="text-[28px] leading-tight font-semibold tracking-tight tabular-nums"
                    >
                      {formatBytes(bytes)}
                    </strong>
                    <span className="text-sm text-muted">
                      estimated · {countLabel(count, cache ? 'individual item' : 'safe item')}
                      {discovering ? ' so far' : ''}
                    </span>
                  </div>
                  {bytes > 0 && (
                    <div
                      aria-hidden="true"
                      className="mt-3 flex h-2 overflow-hidden rounded-full bg-neutral-100 dark:bg-neutral-700"
                    >
                      {views
                        .filter((m) => m.reclaimableBytes > 0)
                        .map((m) => (
                          <span
                            key={m.id}
                            className={moduleStyles[m.id]?.[2] ?? 'bg-slate-400'}
                            style={{ width: `${(100 * m.reclaimableBytes) / bytes}%` }}
                          />
                        ))}
                    </div>
                  )}
                </div>
              )}
              <ul className="mt-2 -mx-2 mb-2 divide-y divide-neutral-100 dark:divide-neutral-700">
                {views.map((m) => {
                  const [Icon, iconStyle] = moduleStyles[m.id] ?? [
                    Sparkles,
                    'bg-neutral-100 text-neutral-700',
                  ];
                  const issue = m.status === 'failed' || m.status === 'unavailable';
                  return (
                    <li key={m.id}>
                      <button
                        type="button"
                        className={row + (cache ? ' py-2' : ' py-2.5')}
                        aria-label={`Open ${m.name} cleanup`}
                        onClick={() => onCleanup(m.id)}
                        disabled={busy}
                      >
                        <span
                          className={
                            'grid size-8 shrink-0 place-items-center rounded-lg ' + iconStyle
                          }
                        >
                          <Icon className="size-[17px]" />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block font-medium">{m.name}</span>
                          <span
                            className={`block text-xs ${issue ? 'break-words text-amber-700 dark:text-amber-400' : 'text-muted'}`}
                          >
                            {moduleDetail(m)}
                          </span>
                        </span>
                        <span className="shrink-0 text-sm font-medium tabular-nums">
                          {m.status === 'ready' ? formatBytes(m.reclaimableBytes) : '—'}
                        </span>
                        <ChevronRight className="size-3.5 shrink-0 text-neutral-400 group-hover:text-blue-600" />
                      </button>
                    </li>
                  );
                })}
              </ul>
              {cache && !refreshError && (
                <button
                  type="button"
                  aria-label="Open Docker build cache"
                  onClick={() => onCleanup('docker')}
                  disabled={busy}
                  className="mb-2 flex items-center gap-3 rounded-lg bg-blue-50 px-2 py-2 text-left hover:bg-blue-100 focus-visible:outline-2 focus-visible:outline-blue-500 dark:bg-blue-950/60 dark:hover:bg-blue-900/60"
                >
                  <Layers className="size-4 shrink-0 text-blue-600 dark:text-blue-400" />
                  <span className="min-w-0 flex-1">
                    <span className="block font-medium">Docker build cache</span>
                    <span className="block text-xs text-muted">
                      {countLabel(cache.count, 'safe entry', 'safe entries')} · Separate cleanup
                    </span>
                  </span>
                  <span className="text-sm font-medium tabular-nums">
                    ~{formatBytes(cache.bytes)}
                  </span>
                  <ArrowRight className="size-3.5 text-blue-600 dark:text-blue-400" />
                </button>
              )}
              <div className="mt-auto flex flex-wrap items-center justify-between gap-2">
                <button type="button" className={link} disabled={busy} onClick={() => onCleanup()}>
                  View cleanup <ArrowRight className="size-3.5" />
                </button>
                <Button
                  variant="primary"
                  className="min-h-8"
                  disabled={disabled || count === 0}
                  onClick={() => void askAbout(safeCleanupRequests)}
                >
                  <Sparkles className="size-3.5" />
                  Clean safe items…
                </Button>
              </div>
            </>
          )}
          {(refreshError || previewError) && (
            <p role="alert" className={errorText + ' mt-3'}>
              {refreshError || previewError}
            </p>
          )}
        </section>
        <Growers key={generation} scan={scan} onExplore={onExplore} disabled={busy} />
      </div>
      {dialog}
    </section>
  );
}
