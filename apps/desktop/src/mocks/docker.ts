import type { Fact, Item, Presentation, VerdictLevel } from '../lib/ipc';

export const dockerLayout: Presentation = {
  groupBy: null,
  sections: ['image', 'container', 'volume', 'cache', 'maintenance'],
  columns: ['state', 'lastUsed'],
};
const endpoint = 'unix:///Users/demo/.orbstack/run/docker.sock';
const host = ['docker', '--host', endpoint];
const id = (kind: string, target: string) => 'docker:orbstack:engine-1:' + kind + ':' + target;
const text = (key: string, label: string, value: string): Fact => ({
  key,
  label,
  value: { type: 'text', value },
});
const image = 'sha256:' + 'a'.repeat(64);
const dangling = 'sha256:' + 'b'.repeat(64);
const cache = 'e500f1234567';
const worker = 'c'.repeat(64);

export function dockerItems(
  images: number,
  containers: number,
  removed: ReadonlySet<string>,
): Item[] {
  const rows: Item[] = [];
  function add(
    kind: string,
    target: string,
    title: string,
    size: number,
    state: string,
    level: VerdictLevel,
    reason: string,
    age: number | null,
    extra: Fact[] = [],
    estimate = size,
  ) {
    const key = id(kind, target);
    if (removed.has(key)) return;
    const lastUsed = age === null ? null : new Date(Date.UTC(2026, 8, 18 - age, 12)).toISOString();
    const maintenance = kind === 'maintenance';
    rows.push({
      id: key,
      module: 'docker',
      kind,
      title,
      subtitle: 'OrbStack · orbstack',
      path: null,
      size: { bytes: size, estimated: true },
      lastUsed,
      verdict: { level, reasons: [{ code: level, text: reason }] },
      facts: [
        text('state', 'Status', state),
        text('runtime', 'Runtime', 'OrbStack'),
        text('context', 'Context', 'orbstack'),
        text('engine', 'Engine ID', 'engine-1'),
        text('endpoint', 'Local socket', endpoint),
        text('target', 'Docker object', target),
        { key: 'vmDisk', label: 'Host VM disk', value: { type: 'bytes', value: 24e9 } },
        ...extra,
        ...(lastUsed
          ? [
              {
                key: 'lastUsed',
                label: 'Last use',
                value: { type: 'date' as const, value: lastUsed },
              },
            ]
          : []),
      ],
      actions:
        level === 'keep' || kind === 'cache'
          ? []
          : [
              {
                id: maintenance ? target : 'remove',
                label: maintenance
                  ? reason
                  : kind === 'volume'
                    ? 'Delete volume and its data permanently'
                    : 'Remove ' + kind + ' permanently',
                estimatedFree: estimate,
                options: [],
              },
            ],
    });
  }
  add(
    'image',
    image,
    'worker:dev',
    1.8e9,
    'Unused',
    images <= 65 ? 'review' : 'keep',
    images <= 65
      ? 'No containers and last estimated use at least ' + images + ' days ago'
      : 'Recent image or unknown last use',
    65,
    [
      { key: 'containers', label: 'Containers', value: { type: 'count', value: 0 } },
      text('lastSource', 'Estimate', 'Estimated from tag, creation and container dates'),
      { key: 'UniqueSize', label: 'Unique', value: { type: 'bytes', value: 1.8e9 } },
      { key: 'SharedSize', label: 'Shared', value: { type: 'bytes', value: 290e6 } },
    ],
  );
  add(
    'image',
    dangling,
    'Untagged bbbbbbbbbbbb',
    430e6,
    'Dangling',
    'safe',
    'Dangling image with no containers',
    4,
  );
  add(
    'image',
    'sha256:' + 'd'.repeat(64),
    'postgres:17',
    310e6,
    'In use',
    'keep',
    'A container references this image',
    1,
  );
  add(
    'container',
    worker,
    'worker-old',
    125e6,
    'exited',
    containers <= 14 ? 'review' : 'keep',
    containers <= 14
      ? 'Exited at least ' + containers + ' days ago. Removing it discards its writable layer.'
      : 'Recently exited or exit time unavailable',
    14,
  );
  add(
    'container',
    'e'.repeat(64),
    'api-dev',
    53e6,
    'running',
    'keep',
    'Only exited containers can be removed',
    null,
  );
  add(
    'volume',
    'postgres_data',
    'postgres_data',
    3.1e9,
    'In use',
    'keep',
    'A container uses this volume',
    null,
  );
  add(
    'volume',
    'tests_data',
    'tests_data',
    850e6,
    'Unlinked',
    'review',
    'No container links. This volume can contain a database or other persistent data.',
    null,
  );
  add(
    'cache',
    cache,
    'Build layer · ' + cache,
    1.4e9,
    'Unused',
    'safe',
    'Rebuildable cache. Use Prune build cache to remove unused entries together.',
    17,
  );
  if (!removed.has(id('cache', cache)))
    add(
      'maintenance',
      'builderPrune',
      'Prune build cache',
      0,
      'Permanent',
      'review',
      'Remove all unused build cache permanently',
      null,
      [],
      1.4e9,
    );
  if (!removed.has(id('image', dangling)))
    add(
      'maintenance',
      'imagePrune',
      'Prune dangling images',
      0,
      'Permanent',
      'review',
      'Remove all dangling images permanently',
      null,
      [],
      430e6,
    );
  if (containers <= 14 || removed.has(id('container', worker)))
    add(
      'maintenance',
      'systemPrune',
      'Prune Docker system',
      0,
      'Permanent',
      'review',
      'Permanently remove stopped containers, unused networks, dangling images and unused build cache. Volumes stay.',
      null,
      [],
      rows
        .filter((row) => row.kind === 'maintenance' || row.kind === 'container')
        .reduce((n, row) => n + (row.actions[0]?.estimatedFree ?? 0), 0),
    );
  return rows;
}

export function forgetDocker(removed: Set<string>, key: string) {
  removed.add(key);
  if (key.endsWith(':systemPrune') || key.endsWith(':builderPrune'))
    removed.add(id('cache', cache));
  if (key.endsWith(':systemPrune') || key.endsWith(':imagePrune'))
    removed.add(id('image', dangling));
  if (key.endsWith(':systemPrune')) removed.add(id('container', worker));
}

export function dockerCommand(item: Item, action: string): string[] {
  switch (action) {
    case 'builderPrune':
      return [...host, 'builder', 'prune', '--all', '--force'];
    case 'imagePrune':
      return [...host, 'image', 'prune', '--force'];
    case 'systemPrune':
      return [...host, 'system', 'prune', '--force'];
  }
  const target = item.facts.find((f) => f.key === 'target')?.value;
  return target?.type === 'text' ? [...host, item.kind, 'rm', target.value] : [];
}
