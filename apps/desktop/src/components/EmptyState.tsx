import { HardDrive } from 'lucide-react';
import Button from './Button';

interface EmptyStateProps {
  /** The folder a scan would walk; undefined until the backend answered. */
  root: string | undefined;
  custom?: boolean;
  /** Why the folder is unknown, when the backend could not name it. */
  error?: string;
  onScan: () => void;
}

/** What the Explorer shows before the first scan. */
export default function EmptyState({ root, error, onScan, custom }: EmptyStateProps) {
  return (
    <section className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
      <HardDrive className="size-10 text-neutral-400" strokeWidth={1.5} />
      <h2 className="text-xl font-semibold">
        {custom ? 'Scan the selected folder' : 'Scan your home folder'}
      </h2>
      {error === undefined ? (
        <p className="max-w-full font-mono text-sm break-all text-muted">{root ?? '…'}</p>
      ) : (
        <p className="font-mono text-sm break-words text-red-700 dark:text-red-300">{error}</p>
      )}
      <Button variant="primary" onClick={onScan} className="mt-2">
        Scan
      </Button>
      <p className="max-w-md text-sm text-muted">
        {custom
          ? 'Change the scan folder in Settings.'
          : 'Scans the home folder. Some folders in Library need Full Disk Access; they are reported, not skipped.'}
      </p>
    </section>
  );
}
