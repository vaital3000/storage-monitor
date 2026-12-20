import { describeFact } from './facts';
import type { Item, Presentation } from './ipc';

export interface ItemGroup {
  title: string;
  kind: string;
  items: Item[];
}

export function groupItems(items: readonly Item[], layout: Presentation): ItemGroup[] {
  const groups = new Map<string, ItemGroup>();
  for (const item of items) {
    const value = item.facts.find((f) => f.key === layout.groupBy)?.value;
    const title = value ? describeFact(value) : 'Other';
    const kind = layout.sections.includes(item.kind) ? item.kind : '';
    const id = JSON.stringify([kind, title]);
    const group = groups.get(id) ?? { title, kind, items: [] };
    group.items.push(item);
    groups.set(id, group);
  }
  const rank = (kind: string) => (kind ? layout.sections.indexOf(kind) : layout.sections.length);
  return [...groups.values()].sort(
    (a, b) => rank(a.kind) - rank(b.kind) || a.title.localeCompare(b.title),
  );
}
