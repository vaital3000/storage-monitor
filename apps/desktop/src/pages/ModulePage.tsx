import {
  FolderGit2,
  Box,
  Container,
  Database,
  Layers3,
  Archive,
  Hammer,
  Smartphone,
  HardDrive,
  Cable,
  FolderSync,
} from 'lucide-react';
import type { ComponentProps } from 'react';
import { countLabel, formatBytes } from '../lib/format';
import { groupItems } from '../lib/modulePage';
import type { Presentation } from '../lib/ipc';
import ItemTable from '../components/ItemTable';

type Props = ComponentProps<typeof ItemTable> & { layout: Presentation };

const buildColumns = [
  { key: 'state', label: 'Before cleanup' },
  { key: 'lastUsed', label: 'Modified' },
];

const sectionInfo: Record<string, { label: string; icon: typeof Box }> = {
  derivedData: { label: 'DerivedData', icon: Hammer },
  device: { label: 'Simulator devices', icon: Smartphone },
  runtime: { label: 'Simulator runtimes', icon: HardDrive },
  archive: { label: 'Archives', icon: Archive },
  deviceSupport: { label: 'Device support', icon: Cable },
  xcodeCache: { label: 'Shared caches', icon: FolderSync },
  image: { label: 'Images', icon: Box },
  container: { label: 'Containers', icon: Container },
  volume: { label: 'Volumes', icon: Database },
  cache: { label: 'Build cache', icon: Layers3 },
};

/** A module's own view shares the selection, preview and execution flow with Cleanup. */
export default function ModulePage({ layout, items, total, ...table }: Props) {
  const groups = groupItems(items, layout);
  const columns = layout.columns.map((key) => ({
    key,
    label:
      items.flatMap((item) => item.facts).find((f) => f.key === key)?.label ??
      (key === 'lastUsed' ? 'Last use' : key),
  }));
  if (!items.length)
    return <p className="p-6 text-center text-sm text-muted">Nothing here with these filters</p>;
  return (
    <div className="space-y-5">
      {groups.map(({ title, kind, items: rows }, index) => {
        const section = sectionInfo[kind];
        const Icon = layout.groupBy ? FolderGit2 : (section?.icon ?? Box);
        const heading = layout.groupBy ? title : (section?.label ?? kind);
        const ids = new Set(rows.map((item) => item.id));
        const size = rows.reduce((sum, item) => sum + item.size.bytes, 0);
        return (
          <section key={JSON.stringify([kind, title])} className="space-y-2">
            {layout.groupBy && kind && groups[index - 1]?.kind !== kind && (
              <h3 className="text-xs font-semibold tracking-wider text-muted uppercase">{kind}</h3>
            )}
            <header className="flex items-center gap-2">
              <Icon className="size-4 shrink-0 text-muted" />
              <h4 title={heading} className="min-w-0 truncate text-sm font-medium">
                {heading}
              </h4>
              {kind === 'derivedData' && (
                <span className="truncate text-xs text-muted">
                  Click a project name to see what to save.
                </span>
              )}
              <span className="ml-auto shrink-0 text-xs text-muted tabular-nums">
                {countLabel(rows.length, 'item')} ·{' '}
                {rows.some((row) => row.size.estimated) ? '~' : ''}
                {formatBytes(size)}
              </span>
            </header>
            <div className="overflow-auto">
              <ItemTable
                {...table}
                items={rows}
                total={rows.length}
                columns={kind === 'derivedData' ? buildColumns : columns}
                selection={new Set([...table.selection].filter((id) => ids.has(id)))}
                onSelectionChange={(next) =>
                  table.onSelectionChange(
                    new Set([...[...table.selection].filter((id) => !ids.has(id)), ...next]),
                  )
                }
              />
            </div>
          </section>
        );
      })}
      {total > items.length && (
        <p className="text-xs text-muted">
          {items.length} shown of {total}
        </p>
      )}
    </div>
  );
}
