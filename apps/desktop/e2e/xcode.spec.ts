import { expect, test, type Page } from './fixtures';

test.use({ viewport: { width: 1380, height: 1098 } });
const select = (page: Page, name: string) =>
  page.getByRole('checkbox', { name: 'Select ' + name, exact: true });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const open = async (page: Page) => {
  await page.goto('/');
  await button(page, 'Cleanup').click();
  await button(page, 'Xcode').click({ timeout: 5000 });
  await expect(page.getByRole('heading', { name: 'DerivedData', exact: true })).toBeVisible();
};
const clean = (page: Page) =>
  page.getByTestId('cleanup-bar').getByRole('button', { name: 'Clean…' }).click();

test('DerivedData distinguishes Runner worktrees and explains what to save', async ({ page }) => {
  await open(page);
  const release = page.getByRole('row').filter({ hasText: 'Runner · release-ios' });
  const tests = page.getByRole('row').filter({ hasText: 'Runner · update-tests' });
  await expect(release).toContainText('Acme/ios');
  await expect(release).toContainText('Check dSYMs');
  await expect(tests).toContainText('StorageMonitor/ios');
  await expect(tests).toContainText('Check tests');
  const details = page.getByTestId('item-detail');
  await tests.click();
  await expect(details).toContainText('Not found');
  await expect(details).toContainText('Save any test results');
  await release.click();
  const workspace = '/Users/demo/Projects/Acme/.worktrees/release-ios/ios/Runner.xcworkspace';
  await expect(details.getByText(workspace, { exact: true })).toBeVisible();
  await expect(details).toContainText('crash reports');
  await expect(details).toContainText('Found');
  await expect(details).toContainText('Only the DerivedData folder');
  await page.screenshot({ path: test.info().outputPath('xcode.png') });
  await select(page, 'Runner · release-ios').check();
  await clean(page);
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Runner · release-ios');
  await expect(dialog).toContainText('including dSYMs');
  await expect(dialog).toContainText('DerivedData/Acme-');
  await expect(dialog).not.toContainText(workspace);
  await expect(dialog.getByRole('radio', { name: 'Trash' })).toBeChecked();
});

test('Xcode groups build data, protects active devices and trashes a project cache', async ({
  page,
}) => {
  await open(page);
  for (const name of [
    'Simulator devices',
    'Simulator runtimes',
    'Archives',
    'Device support',
    'Shared caches',
  ]) {
    await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
  }
  await page.getByRole('button', { name: /Keep \d/ }).click();
  await expect(select(page, 'iPhone 17 Pro')).toBeDisabled();
  await expect(select(page, 'iOS 26.2')).toBeDisabled();
  const project = select(page, 'Playground');
  await project.check();
  await page.getByRole('row').filter({ hasText: 'Playground' }).click();
  await expect(page.getByTestId('item-detail')).toContainText('Rebuildable');
  await expect(button(page, 'Delete unavailable simulators')).toBeDisabled();
  await page.screenshot({ path: test.info().outputPath('xcode-cleanup.png') });
  await clean(page);
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('radio', { name: 'Trash' })).toBeChecked();
  await expect(dialog).toContainText('Xcode/DerivedData/Playground-');
  await dialog.getByTestId('confirm-delete').click();
  await expect(dialog.getByTestId('result-summary')).toContainText('Trash');
  await button(page, 'Close').click();
  await expect(project).toHaveCount(0);
});

test('simctl requires confirmation and separates unavailable devices from individual actions', async ({
  page,
}) => {
  await open(page);
  const bulk = button(page, 'Delete unavailable simulators');
  await bulk.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('xcrun simctl delete unavailable');
  await expect(dialog.getByRole('radio', { name: 'Trash' })).toHaveCount(0);
  await expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
  await button(page, 'Cancel').click();
  const image = select(page, 'iOS 17.5');
  await image.check();
  await clean(page);
  await expect(dialog).toContainText('xcrun simctl runtime delete');
  await expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
  await button(page, 'Cancel').click();
  await image.uncheck();
  const device = select(page, 'iPhone 14');
  await device.check();
  const project = select(page, 'Playground');
  await project.check();
  await clean(page);
  await expect(dialog.getByRole('radio', { name: 'Trash' })).toBeChecked();
  await expect(dialog.getByTestId('irreversible')).toHaveCount(1);
  await expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
  await button(page, 'Cancel').click();
  await project.uncheck();
  await clean(page);
  await expect(dialog).toContainText('xcrun simctl delete 11111111-');
  await expect(dialog).not.toContainText('Docker');
  await dialog.getByRole('checkbox', { name: /cannot be undone/ }).check();
  await dialog.getByTestId('confirm-delete').click();
  await expect(dialog.getByTestId('result-summary')).toContainText('Deleted 1 item');
  await button(page, 'Close').click();
  await expect(device).toHaveCount(0);
  await expect(bulk).toHaveCount(0);
  await button(page, 'Activity').click();
  await expect(page.getByText('iPhone 14').first()).toBeVisible();
});
test('Xcode age preferences trigger a fresh discovery', async ({ page }) => {
  await open(page);
  await expect(select(page, 'iOS 17.5')).toBeEnabled();
  await button(page, 'Settings').click();
  await page.getByLabel('Simulator inactivity in days').fill('365');
  await page.getByLabel('Archive age in days').fill('365');
  await button(page, 'Save changes').click();
  await expect(page.getByText('Saved', { exact: true })).toBeVisible();
  await button(page, 'Cleanup').click();
  await button(page, 'Xcode').click();
  await expect(select(page, 'Playground')).toBeEnabled();
  await expect(select(page, 'iOS 17.5')).toHaveCount(0);
  await expect(select(page, 'Acme 2.4')).toHaveCount(0);
});
