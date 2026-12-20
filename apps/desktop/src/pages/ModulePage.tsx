import { FolderGit2 } from 'lucide-react';
import type { ComponentProps } from 'react';
import { countLabel, formatBytes } from '../lib/format';
import { groupItems } from '../lib/modulePage';
import type { Presentation } from '../lib/ipc';
import ItemTable from '../components/ItemTable';

type Props = ComponentProps<typeof ItemTable> & { layout: Presentation };

/** A module's own view shares the selection, preview and execution flow with Cleanup. */
export default function ModulePage({ layout, items, total, ...table }: Props) {
  const groups = groupItems(items, layout);
  const columns = layout.columns.map((key) => ({
    key,
    label: items.flatMap((item) => item.facts).find((f) => f.key === key)?.label ?? key,
  }));
  if (!items.length)
    return <p className="p-6 text-center text-sm text-muted">Nothing here with these filters</p>;
  return (
    <div className="space-y-5">
      {groups.map(({ title, kind, items: rows }, index) => {
        const ids = new Set(rows.map((item) => item.id));
        const size = rows.reduce((sum, item) => sum + item.size.bytes, 0);
        return (
          <section key={JSON.stringify([kind, title])} className="space-y-2">
            {kind && groups[index - 1]?.kind !== kind && (
              <h3 className="text-xs font-semibold tracking-wider text-muted uppercase">{kind}</h3>
            )}
            <header className="flex items-center gap-2">
              <FolderGit2 className="size-4 shrink-0 text-muted" />
              <h4 title={title} className="min-w-0 truncate text-sm font-medium">
                {title}
              </h4>
              <span className="ml-auto shrink-0 text-xs text-muted tabular-nums">
                {countLabel(rows.length, 'item')} · {formatBytes(size)}
              </span>
            </header>
            <div className="overflow-auto">
              <ItemTable
                {...table}
                items={rows}
                total={rows.length}
                columns={columns}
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
