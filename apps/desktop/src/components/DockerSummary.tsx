import { HardDrive, Server } from 'lucide-react';
import type { Item } from '../lib/ipc';
import { describeFact } from '../lib/facts';
import Button from './Button';

interface Props {
  items: readonly Item[];
  actions: readonly Item[];
  disabled: boolean;
  onPreview: (item: Item) => void;
}

export default function DockerSummary({ items, actions, disabled, onPreview }: Props) {
  const first = items.find((item) => item.module === 'docker');
  const value = (key: string) => {
    const fact = first?.facts.find((f) => f.key === key);
    return fact ? describeFact(fact.value) : null;
  };
  if (!first) return <p className="text-sm text-muted">Docker reported no objects.</p>;
  return (
    <section
      aria-label="Docker engine"
      className="space-y-2 rounded-lg border border-neutral-200 bg-white p-3 dark:border-neutral-800 dark:bg-neutral-900"
    >
      <div className="flex flex-wrap items-center gap-x-6 gap-y-1 text-sm">
        <span className="flex items-center gap-2 font-semibold">
          <Server className="size-4 text-blue-600" />
          {value('runtime')} · {value('context')}
        </span>
        <span className="flex items-center gap-2">
          <HardDrive className="size-4 text-muted" />
          Host VM disk <strong className="tabular-nums">{value('vmDisk') ?? 'Unavailable'}</strong>
        </span>
        <span className="text-muted">Engine sizes are estimates. Shared layers are excluded.</span>
      </div>
      {actions.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          {actions.map((item) => (
            <Button
              key={item.id}
              title={item.actions[0]?.label}
              disabled={disabled}
              onClick={() => onPreview(item)}
            >
              {item.title}
            </Button>
          ))}
          <span className="text-xs text-muted">Each action requires separate confirmation.</span>
        </div>
      )}
    </section>
  );
}
