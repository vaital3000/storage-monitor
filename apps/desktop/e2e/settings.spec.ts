import { expect, test } from './fixtures';

test.use({ viewport: { width: 1180, height: 1230 } });

test('saved folders and filters apply to scans, and permanent cleanup still needs consent', async ({
  page,
}) => {
  await page.goto('/');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await button('Settings').click();
  await button('Add folder').click();
  await expect(page.getByRole('radio', { name: '/Users/demo/Downloads' })).toBeChecked();
  await page.getByLabel('Exclusion patterns').fill('*.xip\nnode_modules');
  await page.getByLabel('Demo threshold in days').fill('90');
  await page.getByRole('radio', { name: 'Permanent', exact: true }).check();
  await button('Save changes').click();
  await expect(page.getByText('Saved', { exact: true })).toBeVisible();
  await expect(button('Save changes')).toBeDisabled();
  await expect(page.getByLabel('Demo threshold in days')).toBeInViewport({ ratio: 1 });
  await expect(page.getByText(/Choose a folder for Overview and Explorer/)).toBeVisible();
  await page.screenshot({ animations: 'disabled', path: test.info().outputPath('settings.png') });
  await button('Explorer').click();
  await expect(page.getByText('/Users/demo/Downloads', { exact: true })).toBeVisible();
  await button('Scan').click();
  await expect(page.getByText('q3-report.pdf').first()).toBeVisible();
  await expect(page.getByText('Xcode_16.4.xip')).toHaveCount(0);
  await page
    .getByTestId('node-rows')
    .getByRole('row')
    .filter({ hasText: 'q3-report.pdf' })
    .getByRole('checkbox')
    .check();
  await expect(page.getByTestId('selection-bar').getByRole('button').first()).toHaveText(
    'Delete permanently',
  );
  await button('Move to Trash').click();
  await expect(page.getByRole('dialog').getByRole('radio', { name: 'Trash' })).toBeChecked();
  await expect(page.getByRole('dialog')).toContainText('excluded from the scan');
  await button('Cancel').click();
  await button('Cleanup').click();
  const build = page.getByTestId('item-rows').getByRole('row').filter({ hasText: 'build-cache' });
  await expect(build).toContainText('Review');
  await build.getByRole('checkbox').check();
  await page.getByTestId('cleanup-bar').getByRole('button', { name: 'Clean…' }).click();
  await expect(
    page.getByRole('dialog').getByRole('button', { name: 'Clean for good' }),
  ).toBeDisabled();
});
