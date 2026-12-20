import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, it, expect } from 'vitest';
import App from '../App';
import { installIpcMock, setMockScanDelay, setMockScanFailure } from '../mocks/ipc';
import { setMockModuleFailure, setMockModuleUnavailable } from '../mocks/modules';
import { fixtureStatusDone } from '../mocks/fixtures';
import { formatTimestamp } from '../lib/format';
import { recordCommands, replyOnce } from '../test/invoke';
import { renderWithClient } from '../test/render';

beforeEach(() => installIpcMock());
const button = (name: string) => screen.getByRole('button', { name });
const start = async () => {
  renderWithClient(<App />);
  await waitFor(() => expect(button('Scan')).toBeEnabled());
  fireEvent.click(button('Scan'));
};
describe('Overview', () => {
  it('reads volume usage without starting a scan or running developer tools on launch', async () => {
    const commands = recordCommands();
    renderWithClient(<App />);
    const meter = await screen.findByRole('meter', { name: 'Disk usage' });
    expect(meter).toHaveAttribute('aria-valuenow', '69');
    expect(screen.getByText('682.3 GB')).toBeVisible();
    expect(screen.getByText('312.4 GB')).toBeVisible();
    expect(screen.getByText(/298.2 GB available/)).toBeVisible();
    expect(commands).not.toContain('scan_start');
    expect(commands).not.toContain('modules_refresh');
    expect(commands).not.toContain('top_growers');
    expect(button('Check modules')).toBeEnabled();
  });
  it('shows the actual scan timestamp and a matching comparison', async () => {
    await start();
    expect(await screen.findByText('+6.2 GB')).toBeVisible();
    expect(screen.getByText(formatTimestamp('2026-09-18T09:30:00Z'))).toBeVisible();
    expect(screen.getByText(/2026-09-11/)).toBeVisible();
    expect(button('Rescan')).toBeEnabled();
  });
  it('does not request deltas for a first scan', async () => {
    replyOnce('scan_status', () => ({
      ...fixtureStatusDone(),
      hasPrevious: false,
      previousTakenAt: null,
    }));
    const commands = recordCommands();
    renderWithClient(<App />);
    expect(await screen.findByText(/Scan again.*compare/)).toBeVisible();
    expect(commands).not.toContain('top_growers');
  });
  it('shows a partial scan without claiming it was saved', async () => {
    setMockScanDelay(30);
    await start();
    fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(await screen.findByText(/Scan cancelled/)).toBeVisible();
    expect(button('Open Explorer')).toBeEnabled();
    expect(screen.queryByText('+6.2 GB')).toBeNull();
  });
  it('retries disk usage without scanning', async () => {
    const commands = recordCommands();
    replyOnce('disk_usage', () => {
      throw new Error('Volume offline');
    });
    renderWithClient(<App />);
    expect(await screen.findByText(/Volume offline/)).toBeVisible();
    fireEvent.click(button('Retry disk usage'));
    expect(await screen.findByRole('meter')).toBeVisible();
    expect(commands).not.toContain('scan_start');
  });
  it('reports an empty comparison separately from a missing snapshot', async () => {
    replyOnce('top_growers', () => []);
    await start();
    expect(await screen.findByText(/No folders grew/)).toBeVisible();
  });
  it('stays on Overview when a growing folder has since been deleted', async () => {
    replyOnce('tree_node_id', () => null);
    await start();
    fireEvent.click(await screen.findByText('+6.2 GB'));
    expect(await screen.findByText(/no longer in the tree/)).toBeVisible();
    expect(button('Overview')).toHaveAttribute('aria-current', 'page');
  });
  it('lets the user retry a failed scan', async () => {
    setMockScanFailure('Walk failed');
    await start();
    expect(await screen.findByText(/Walk failed/)).toBeVisible();
    setMockScanFailure(null);
    fireEvent.click(button('Retry scan'));
    expect(await screen.findByText('+6.2 GB')).toBeVisible();
  });
  it('shows Safe Docker build cache separately and hides it on discovery failure', async () => {
    installIpcMock(true);
    const commands = recordCommands();
    renderWithClient(<App />);
    fireEvent.click(await screen.findByRole('button', { name: 'Check modules' }));
    const cache = await screen.findByRole('button', { name: 'Open Docker build cache' });
    expect(cache).toHaveTextContent('1.4 GB');
    expect(cache).toHaveTextContent('1 safe entry');
    expect(button('Open Docker cleanup')).toHaveTextContent('430.0 MB');
    expect(commands).not.toContain('cleanup_items');
    await waitFor(() => expect(button('Refresh modules')).toBeEnabled());
    setMockModuleFailure('docker', 'Engine offline');
    fireEvent.click(button('Refresh modules'));
    expect(await screen.findByText('Engine offline')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Open Docker build cache' })).toBeNull();
  });
  it('uses the standard two-mode preview, including its acknowledgement', async () => {
    const commands = recordCommands();
    renderWithClient(<App />);
    fireEvent.click(await screen.findByRole('button', { name: 'Check modules' }));
    const clean = await screen.findByRole('button', { name: /Clean safe items/ });
    await waitFor(() => expect(clean).toBeEnabled());
    fireEvent.click(clean);
    const dialog = within(await screen.findByRole('dialog'));
    expect(dialog.getByText('build-cache')).toBeVisible();
    expect(dialog.getByText('old.object')).toBeVisible();
    expect(dialog.queryByText('keepsake')).toBeNull();
    expect(dialog.queryByText('fresh.object')).toBeNull();
    expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
    expect(commands).not.toContain('cleanup_run');
    fireEvent.click(dialog.getByRole('button', { name: 'Cancel' }));
    expect(commands).not.toContain('cleanup_run');
  });
  it('drops stale totals after a failed refresh, then recovers', async () => {
    renderWithClient(<App />);
    fireEvent.click(await screen.findByRole('button', { name: 'Check modules' }));
    await waitFor(() => expect(button('Clean safe items…')).toBeEnabled());
    setMockModuleFailure('demo', 'Discovery failed');
    fireEvent.click(button('Refresh modules'));
    expect(await screen.findByText(/Discovery failed/)).toBeVisible();
    expect(button('Clean safe items…')).toBeDisabled();
    setMockModuleFailure('demo', null);
    fireEvent.click(button('Refresh modules'));
    await waitFor(() => expect(button('Clean safe items…')).toBeEnabled());
  });
  it('shows unavailable modules without offering stale actions', async () => {
    setMockModuleUnavailable('demo', 'Tool missing');
    renderWithClient(<App />);
    fireEvent.click(await screen.findByRole('button', { name: 'Check modules' }));
    expect(await screen.findByText(/Tool missing/)).toBeVisible();
    expect(screen.queryByTestId('reclaimable')).toBeNull();
    expect(screen.getByText('No estimates available.')).toBeVisible();
    expect(button('Clean safe items…')).toBeDisabled();
  });
});
