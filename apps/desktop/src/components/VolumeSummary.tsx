import { HardDrive } from 'lucide-react';
import { formatBytes, formatPercent } from '../lib/format';
import type { DiskUsage } from '../lib/ipc';

export default function VolumeSummary({ usage }: { usage: DiskUsage }) {
  const used = usage.total > 0 ? Math.max(0, Math.min(1, usage.used / usage.total)) : 0;
  const percent = Math.round(used * 100);
  return (
    <div className="flex items-center gap-6 xl:gap-9">
      <div
        role="meter"
        aria-label="Disk usage"
        aria-valuenow={percent}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuetext={`${formatPercent(usage.used, usage.total)} used`}
        className="relative grid size-[126px] shrink-0 place-items-center lg:size-[150px]"
      >
        <svg
          aria-hidden="true"
          viewBox="0 0 120 120"
          className="absolute inset-0 size-full -rotate-90 fill-none"
          strokeWidth="12"
        >
          <circle
            cx="60"
            cy="60"
            r="52"
            stroke="currentColor"
            className="text-teal-400 dark:text-teal-500"
          />
          <circle
            cx="60"
            cy="60"
            r="52"
            stroke="currentColor"
            className="text-blue-600 dark:text-blue-500"
            pathLength="100"
            strokeDasharray={`${used * 100} 100`}
          />
        </svg>
        <div className="text-center">
          <strong className="block text-[27px] leading-tight font-semibold tracking-tight tabular-nums">
            {percent}%
          </strong>
          <span className="text-sm text-muted">used</span>
        </div>
      </div>
      <div className="min-w-0 flex-1">
        <h3 className="flex items-center gap-2 text-lg font-semibold">
          <HardDrive className="size-4 text-muted" />
          Disk usage
        </h3>
        <p className="mt-1 text-sm text-muted">{formatBytes(usage.total)} capacity</p>
        <dl className="my-3 space-y-2 tabular-nums">
          {(
            [
              ['Used', usage.used, 'bg-blue-600 dark:bg-blue-500'],
              ['Free', usage.free, 'bg-teal-400 dark:bg-teal-500'],
            ] as const
          ).map(([label, value, color]) => (
            <div key={label} className="flex flex-wrap items-center justify-between gap-x-3">
              <dt className="flex items-center gap-2">
                <span className={`size-2.5 rounded-sm ${color}`} />
                {label}
              </dt>
              <dd className="text-lg font-semibold">{formatBytes(value)}</dd>
            </div>
          ))}
        </dl>
        <p className="text-sm text-muted">{formatBytes(usage.available)} available to you</p>
      </div>
    </div>
  );
}
