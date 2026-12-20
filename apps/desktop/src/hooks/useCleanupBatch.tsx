import { useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import ConfirmDeleteDialog, { type BatchStatus } from '../components/ConfirmDeleteDialog';
import { questionsFromCleanup, reportFromCleanup, type BatchQuestions } from '../lib/batchQuestion';
import {
  cleanupPreview,
  cleanupRun,
  onCleanupProgress,
  type CleanupRequest,
  type DeletionMode,
} from '../lib/ipc';
import { useSettings } from './useSettings';

type Cleaning =
  | { phase: 'previewing' }
  | { phase: 'previewFailed'; message: string }
  | {
      phase: 'confirming';
      /** Captured when the dialog opened: exactly what the user is being asked about. */
      requests: CleanupRequest[];
      questions: BatchQuestions;
      status: BatchStatus;
    };

// Overview and Cleanup use one preview, confirmation and execution flow.
export function useCleanupBatch(names: ReadonlyMap<string, string>, onComplete: () => void) {
  const client = useQueryClient();
  const settings = useSettings();
  const [cleaning, setCleaning] = useState<Cleaning | null>(null);
  const running = useRef(false);
  const previewing = useRef(false);
  const busy = cleaning !== null && cleaning.phase !== 'previewFailed';
  const askAbout = async (source: CleanupRequest[] | (() => Promise<CleanupRequest[]>)) => {
    if (busy || previewing.current || (Array.isArray(source) && source.length === 0)) return;
    previewing.current = true;
    setCleaning({ phase: 'previewing' });
    try {
      const requests = Array.isArray(source) ? source : await source();
      if (requests.length === 0)
        throw new Error('The selection has changed. Refresh modules and try again.');
      const previews = await cleanupPreview(requests);
      setCleaning({
        phase: 'confirming',
        requests,
        questions: questionsFromCleanup(previews, names),
        status: { phase: 'asking' },
      });
    } catch (error) {
      setCleaning({ phase: 'previewFailed', message: String(error) });
    } finally {
      previewing.current = false;
    }
  };

  const afterBatch = () => {
    onComplete();
    // A tree splice renumbers ids and discovery can change every estimate.
    void client.invalidateQueries({ queryKey: ['treeNode'] });
    void client.invalidateQueries({ queryKey: ['diskUsage'] });
    void client.invalidateQueries({ queryKey: ['modules'] });
    void client.invalidateQueries({ queryKey: ['cleanupItems'] });
  };

  const runCleanup = (mode: DeletionMode) => {
    if (cleaning?.phase !== 'confirming' || cleaning.status.phase !== 'asking') return;
    if (running.current) return;
    running.current = true;
    const asked = cleaning;
    setCleaning({ ...asked, status: { phase: 'running' } });
    let stop: (() => void) | undefined;
    // The listener first, then the batch: an event sent before anyone listens is lost, and
    // the first one says which entry the batch is on.
    void onCleanupProgress((progress) =>
      setCleaning((current) =>
        current?.phase === 'confirming' && current.status.phase === 'running'
          ? { ...current, status: { phase: 'running', progress } }
          : current,
      ),
    )
      .then((unlisten) => {
        stop = unlisten;
        // Only the ready rows in this mode were confirmed. A missing object could
        // reappear while the dialog is open, including one removed irreversibly.
        const requests = asked.requests.map((request, index) => {
          const { status } = asked.questions[mode].rows[index];
          return status.state === 'blocked' ? { ...request, skipReason: status.reason } : request;
        });
        return cleanupRun(requests, mode);
      })
      .then(
        (result) => {
          setCleaning({ ...asked, status: { phase: 'done', report: reportFromCleanup(result) } });
          afterBatch();
        },
        // A rejection means the batch did not run: nothing to invalidate, and the ticks stay.
        (error: unknown) =>
          setCleaning({ ...asked, status: { phase: 'failed', message: String(error) } }),
      )
      .finally(() => {
        stop?.();
        running.current = false;
      });
  };

  const pending = cleaning?.phase === 'confirming' ? cleaning : null;
  const dialog = pending !== null && (
    <ConfirmDeleteDialog
      hasExclusions={Boolean(settings.data?.settings.exclusions.length)}
      initialMode={settings.data?.settings.deletionMode}
      questions={pending.questions}
      status={pending.status}
      onConfirm={runCleanup}
      onClose={() => setCleaning(null)}
    />
  );
  return {
    askAbout,
    busy,
    dialog,
    dismiss: () => setCleaning(null),
    previewError: cleaning?.phase === 'previewFailed' ? cleaning.message : null,
  };
}
