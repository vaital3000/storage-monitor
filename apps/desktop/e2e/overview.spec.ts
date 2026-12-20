import { test, expect, type Page } from './fixtures';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
test.use({ viewport: { width: 1200, height: 800 } });
async function scan(page: Page) {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Overview' })).toBeVisible();
  await expect(button(page, 'Check modules')).toBeVisible();
  await button(page, 'Scan').click();
  await expect(page.getByRole('progressbar', { name: 'Scanning' })).toBeVisible();
  await expect(button(page, 'Rescan')).toBeVisible();
  await expect(page.getByText('+6.2 GB', { exact: true })).toBeVisible();
  await expect(button(page, 'Clean safe items…')).toBeEnabled();
}

test('Overview compares scans and opens the current Explorer folder and module', async ({
  page,
}) => {
  await scan(page);
  await expect(page.getByTestId('reclaimable')).toHaveText('11.2 GB');
  await expect(button(page, 'Open Docker cleanup')).toContainText('430.0 MB');
  await expect(page.getByRole('meter', { name: 'Disk usage' })).toHaveAttribute(
    'aria-valuenow',
    '69',
  );
  await expect(button(page, 'Open Docker build cache')).toBeInViewport({ ratio: 1 });
  expect(await page.locator('main').evaluate((el) => el.scrollHeight <= el.clientHeight)).toBe(
    true,
  );
  await page.mouse.move(0, 0);
  await page.screenshot({ animations: 'disabled', path: test.info().outputPath('overview.png') });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await expect(button(page, 'Activity')).toHaveCSS('transition-property', 'none');
  await page.screenshot({
    animations: 'disabled',
    path: test.info().outputPath('overview-dark.png'),
  });
  await page.getByRole('button', { name: /Open .*\/DerivedData in Explorer/ }).click();
  await expect(
    page.getByRole('navigation', { name: 'Breadcrumb' }).locator('[aria-current=page]'),
  ).toHaveText('DerivedData');
  await button(page, 'Overview').click();
  await button(page, 'Open Xcode cleanup').click();
  await expect(page.getByRole('heading', { name: 'Xcode', exact: true })).toBeVisible();
});

test('bulk cleanup only offers individually actionable Safe rows and updates the overview and activity', async ({
  page,
}) => {
  await scan(page);
  const clean = button(page, 'Clean safe items…');
  const size = await page.getByText('Scanned', { exact: true }).locator('..').textContent();
  await clean.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByTestId('delete-total')).toContainText('6 items · 11.2 GB');
  await expect(dialog).toContainText('fix/sidebar');
  await expect(dialog).toContainText('Playground');
  await expect(dialog).toContainText('xcrun simctl delete');
  await expect(dialog).not.toContainText('builder prune');
  await expect(dialog).not.toContainText('feature/search');
  await expect(dialog).not.toContainText('delete unavailable');
  await expect(dialog).not.toContainText('branch -D');
  const confirm = dialog.getByTestId('confirm-delete');
  await expect(confirm).toBeDisabled();
  await dialog.getByRole('checkbox', { name: /cannot be undone/ }).check();
  await confirm.click();
  await expect(dialog.getByTestId('result-summary')).toContainText(
    'Deleted 3 items and moved 3 to the Trash',
  );
  await button(page, 'Close').click();
  await expect(page.getByTestId('reclaimable')).toHaveText('0 B');
  await expect(button(page, 'Refresh modules')).toBeEnabled();
  await expect(clean).toBeDisabled();
  await expect(button(page, 'Open Docker build cache')).toContainText('1.4 GB');
  await expect(page.getByText('Scanned', { exact: true }).locator('..')).not.toHaveText(size!);
  await button(page, 'Activity').click();
  await expect(page.getByText('Playground').first()).toBeVisible();
});

test('Safe Docker cache has its own permanent preview and disappears after prune', async ({
  page,
}) => {
  await scan(page);
  const cache = button(page, 'Open Docker build cache');
  await expect(cache).toContainText('1.4 GB');
  await cache.click();
  await expect(page.getByRole('heading', { name: 'Docker', exact: true })).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await button(page, 'Prune build cache').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('builder prune --all --force');
  await expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
  await dialog.getByRole('checkbox', { name: /cannot be undone/ }).check();
  await dialog.getByTestId('confirm-delete').click();
  await expect(dialog.getByTestId('result-summary')).toContainText('Deleted 1 item');
  await button(page, 'Close').click();
  await button(page, 'Overview').click();
  await expect(button(page, 'Open Docker cleanup')).toContainText('430.0 MB');
  await expect(cache).toHaveCount(0);
  await expect(page.getByTestId('reclaimable')).toHaveText('11.2 GB');
});

test('overview fits the minimum window and a changed scope has no stale comparison', async ({
  page,
}) => {
  await page.setViewportSize({ width: 900, height: 600 });
  await scan(page);
  expect(await page.locator('main').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.locator('main').evaluate((el) => (el.scrollTop = el.scrollHeight));
  expect(await page.locator('main').evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await button(page, 'Settings').click();
  await expect(page.getByRole('heading', { name: 'Settings', exact: true })).toBeInViewport();
  await button(page, 'Add folder').click();
  await button(page, 'Save changes').click();
  await expect(page.getByText('Saved', { exact: true })).toBeVisible();
  await button(page, 'Overview').click();
  await expect(page.getByText('/Users/demo/Downloads', { exact: true })).toBeVisible();
  await button(page, 'Scan').click();
  await expect(page.getByText(/Scan again.*compare/)).toBeVisible();
  await expect(page.getByText('+6.2 GB')).toHaveCount(0);
});
