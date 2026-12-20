import { expect, test } from './fixtures';

test('renders the app name and the mocked backend version', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Storage Monitor' })).toBeVisible();
  await expect(page.getByTestId('version')).toHaveText('v0.0.0-mock');
});

test('the title and empty title bar are drag targets, leaving app controls clickable', async ({
  page,
}) => {
  await page.goto('/');
  const title = page.getByRole('heading', { name: 'Storage Monitor' });
  const bar = page.getByRole('banner');
  await expect(title).toHaveAttribute('data-tauri-drag-region', 'true');
  await expect(bar).toHaveAttribute('data-tauri-drag-region', 'true');
  await expect(
    page.locator('main [data-tauri-drag-region], aside [data-tauri-drag-region]'),
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
});

test('takes a screenshot for the PR', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.goto('/');
  await expect(page.getByTestId('version')).toHaveText('v0.0.0-mock');
  await expect(page.getByRole('meter', { name: 'Disk usage' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Check modules' })).toBeVisible();
  await page.screenshot({ path: test.info().outputPath('home.png'), fullPage: true });
});
