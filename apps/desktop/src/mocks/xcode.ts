import type { Fact, Item, Presentation, Settings, VerdictLevel } from '../lib/ipc';
import { FIXTURE_ROOT, fixtureEntry, fixtureNodes } from './fixtures';

export const xcodeLayout: Presentation = {
  groupBy: null,
  sections: [
    'derivedData',
    'device',
    'runtime',
    'archive',
    'deviceSupport',
    'xcodeCache',
    'maintenance',
  ],
  columns: ['state', 'lastUsed'],
};
const unavailable = '11111111-1111-4111-8111-111111111111';
const root = FIXTURE_ROOT + '/Library/Developer/Xcode/';
const now = Date.UTC(2026, 8, 18, 9, 30);
const day = 86400000;

export function xcodeItems(settings: Settings, removed: ReadonlySet<string>): Item[] {
  const items: Item[] = [];
  function add(
    kind: string,
    target: string,
    title: string,
    bytes: number,
    age: number,
    level: VerdictLevel,
    state: string,
    reason: string,
    subtitle: string | null = null,
    facts: Fact[] = [],
    folderAction = 'Delete folder',
  ) {
    const id = 'xcode:' + kind + ':' + target;
    if (removed.has(id)) return;
    const path = target.startsWith('/') ? target : null;
    const lastUsed = new Date(now - day * age).toISOString();
    const bulk = kind === 'maintenance';
    const label = path
      ? folderAction
      : bulk
        ? 'Permanently delete all unavailable simulators and their data'
        : kind === 'device'
          ? 'Permanently delete simulator and its data'
          : 'Permanently delete simulator runtime';
    items.push({
      id,
      module: 'xcode',
      kind,
      title,
      subtitle,
      path,
      size: { bytes: bulk ? 0 : bytes, estimated: false },
      lastUsed: bulk ? null : lastUsed,
      verdict: { level, reasons: [{ code: level, text: reason }] },
      facts: [
        ...facts,
        { key: 'state', label: 'Status', value: { type: 'text', value: state } },
        { key: 'lastUsed', label: 'Last activity', value: { type: 'date', value: lastUsed } },
      ],
      actions:
        level === 'keep'
          ? []
          : [
              {
                id: bulk ? 'deleteUnavailable' : 'delete',
                label,
                estimatedFree: bytes,
                options: [],
              },
            ],
    });
  }
  const data = fixtureEntry(root + 'DerivedData');
  for (const id of data?.children ?? []) {
    const node = fixtureNodes[id];
    const age = Math.floor((now - node.mtime * 1000) / day);
    const release = node.name.startsWith('Acme-');
    const tests = node.name.startsWith('StorageMonitor-');
    const safe = !release && !tests && age >= settings.xcodeDerivedDays;
    const workspace = release
      ? 'Projects/Acme/.worktrees/release-ios/ios/Runner.xcworkspace'
      : tests
        ? '.codex/worktrees/update-tests/StorageMonitor/ios/Runner.xcworkspace'
        : 'Projects/Playground/Playground.xcodeproj';
    const facts: Fact[] = [
      {
        key: 'workspace',
        label: 'Workspace',
        value: { type: 'path', value: FIXTURE_ROOT + '/' + workspace },
      },
      {
        key: 'workspaceStatus',
        label: 'Workspace status',
        value: { type: 'text', value: tests ? 'Not found' : 'Found' },
      },
    ];
    if (release)
      facts.push({ key: 'symbols', label: 'dSYMs to check', value: { type: 'count', value: 12 } });
    if (tests)
      facts.push({ key: 'testResults', label: 'Test results', value: { type: 'count', value: 3 } });
    add(
      'derivedData',
      node.path,
      release ? 'Runner · release-ios' : tests ? 'Runner · update-tests' : 'Playground',
      node.size,
      age,
      safe ? 'safe' : 'review',
      release ? 'Check dSYMs' : tests ? 'Check tests' : safe ? 'Rebuildable' : 'Recent build',
      release
        ? 'Keep these dSYMs until you have a matching copy for crash reports. Rebuilding may produce different symbols.'
        : tests
          ? 'Save any test results you need. A new build cannot recreate past test runs.'
          : safe
            ? 'Rebuildable data. Folder unchanged for at least ' +
              settings.xcodeDerivedDays +
              ' days. The next build may take longer.'
            : 'Modified in the last ' +
              settings.xcodeDerivedDays +
              ' days or age unknown. You can delete this folder once the build finishes. Xcode will rebuild the cache as needed.',
      release ? 'Acme/ios' : tests ? 'StorageMonitor/ios' : 'Projects/Playground',
      facts,
      release
        ? 'Delete build data including dSYMs'
        : tests
          ? 'Delete build data including test results'
          : 'Delete build data',
    );
  }
  add(
    'device',
    unavailable,
    'iPhone 14',
    2.45e9,
    119,
    'safe',
    'Unavailable',
    'Simulator unavailable. Deleting it permanently removes its apps and data.',
    'iOS 16.4',
  );
  add(
    'device',
    '33333333-3333-4333-8333-333333333333',
    'iPhone 17 Pro',
    3.3e9,
    0,
    'keep',
    'Booted',
    'Only shut down simulators can be deleted.',
    'iOS 26.2',
  );
  const idle = 94 >= settings.xcodeSimulatorDays;
  add(
    'device',
    '44444444-4444-4444-8444-444444444444',
    'iPad Air',
    1.31e9,
    94,
    idle ? 'review' : 'keep',
    'Shutdown',
    idle
      ? 'Inactive simulator. Deleting it permanently removes its apps and data.'
      : 'Recently used.',
    'iOS 26.2',
  );
  add(
    'runtime',
    '22222222-2222-4222-8222-222222222222',
    'iOS 26.2',
    8.4e9,
    0,
    'keep',
    'Ready',
    'Simulator devices depend on this runtime.',
    'Simulator runtime',
  );
  add(
    'runtime',
    '55555555-5555-4555-8555-555555555555',
    'iOS 17.5',
    7.56e9,
    94,
    idle ? 'review' : 'keep',
    'Ready',
    idle ? 'No devices use this runtime. Reinstall it to use it again.' : 'Recently used.',
    'Simulator runtime',
  );
  const old = 137 >= settings.xcodeArchiveDays;
  add(
    'archive',
    root + 'Archives/2026-05-04/Acme 2.4.xcarchive',
    'Acme 2.4',
    815e6,
    137,
    old ? 'review' : 'keep',
    'Release archive',
    'Check your backup of the release symbols before removing an archive.',
  );
  add(
    'deviceSupport',
    root + 'iOS DeviceSupport/17.6 (21G80)',
    'iOS 17.6 (21G80)',
    2.58e9,
    101,
    'review',
    'Device support',
    'A newer support version is installed.',
  );
  add(
    'deviceSupport',
    root + 'iOS DeviceSupport/18.6 (22G86)',
    'iOS 18.6 (22G86)',
    2.95e9,
    2,
    'keep',
    'Device support',
    'Newest installed version.',
  );
  add(
    'xcodeCache',
    root + 'DerivedData/ModuleCache.noindex',
    'ModuleCache.noindex',
    1.8e9,
    3,
    'review',
    'Shared',
    'Shared cache. Close Xcode before cleaning.',
  );
  if (!removed.has('xcode:device:' + unavailable))
    add(
      'maintenance',
      unavailable,
      'Delete unavailable simulators',
      2.45e9,
      119,
      'review',
      'Permanent',
      'Applies to all unavailable simulators, including hidden rows.',
    );
  return items;
}

export function forgetXcode(removed: Set<string>, id: string) {
  removed.add(id);
  if (id.startsWith('xcode:maintenance:')) removed.add('xcode:device:' + unavailable);
}

export function xcodeCommand(item: Item): string[] {
  const id = item.id.split(':')[2];
  return [
    'xcrun',
    'simctl',
    ...(item.kind === 'runtime' ? ['runtime'] : []),
    'delete',
    item.kind === 'maintenance' ? 'unavailable' : id,
  ];
}
