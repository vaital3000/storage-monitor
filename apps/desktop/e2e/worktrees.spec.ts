import { expect, test } from './fixtures';

test.use({ viewport: { width: 1280, height: 850 } });

test('worktrees group by repository, protect local edits and preview branch deletion', async ({
  page,
}) => {
  await page.goto('/');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await button('Settings').click();
  const lookup = page.getByRole('checkbox', { name: 'Look up pull requests on GitHub' });
  await expect(lookup).not.toBeChecked();
  await lookup.check();
  await button('Save changes').click();
  await expect(page.getByText('Saved', { exact: true })).toBeVisible();
  await button('Cleanup').click();
  await button('Git Worktrees').click();
  await expect(page.getByRole('heading', { name: 'Git Worktrees' })).toBeVisible();
  await expect(page.getByRole('heading', { name: '/Users/demo/src/atlas' })).toBeVisible();
  await expect(page.getByRole('heading', { name: '/Users/demo/src/studio' })).toBeVisible();
  await page.getByRole('button', { name: /Keep \d/ }).click();
  await expect(page.getByRole('checkbox', { name: 'Select feature/editor' })).toBeDisabled();
  const row = page.getByRole('row').filter({ hasText: 'feature/search' });
  await expect(row).toContainText('#42 MERGED');
  await row.click();
  const detail = page.getByTestId('item-detail');
  await detail.getByRole('button', { name: '#42 MERGED' }).click();
  await expect
    .poll(() => page.evaluate(() => window.__STORAGE_MONITOR_MOCK__?.revealed))
    .toEqual(['https://github.com/demo/atlas/pull/42']);
  await row.getByRole('checkbox').check();
  await detail.getByLabel('Also delete the local branch permanently').check();
  await page.screenshot({ path: test.info().outputPath('worktrees.png') });
  await detail.getByRole('button', { name: 'Clean…' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('worktree prune');
  await expect(dialog).toContainText('branch -D -- feature/search');
  await expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
  await dialog.getByRole('radio', { name: 'Permanent' }).check();
  await expect(dialog).toContainText('worktree remove --force');
  await expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
  await button('Cancel').click();
  await button('All modules').click();
  await expect(page.getByRole('heading', { name: 'Cleanup' })).toBeVisible();
});
