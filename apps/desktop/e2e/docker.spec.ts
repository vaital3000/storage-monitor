import { expect, test, type Page } from './fixtures';

test.use({ viewport: { width: 1340, height: 1120 } });
const open = async (page: Page) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Cleanup', exact: true }).click();
  await page.getByRole('button', { name: 'Docker', exact: true }).click({ timeout: 5000 });
  await expect(page.getByRole('heading', { name: 'Images', exact: true })).toBeVisible();
};

test('Docker separates engine usage, protects in-use data and records a permanent removal', async ({
  page,
}) => {
  await open(page);
  await expect(page.getByText('OrbStack · orbstack', { exact: true }).first()).toBeVisible();
  await expect(page.getByText(/Host VM disk/)).toContainText('24.0 GB');
  for (const name of ['Containers', 'Volumes', 'Build cache']) {
    await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
  }
  await page.getByRole('button', { name: /Keep \d/ }).click();
  const select = (title: string) =>
    page.getByRole('checkbox', { name: 'Select ' + title, exact: true });
  await expect(select('api-dev')).toBeDisabled();
  await expect(select('postgres_data')).toBeDisabled();
  await expect(select('Build layer · e500f1234567')).toBeDisabled();
  await expect(page.getByRole('checkbox', { name: /Select Prune/ })).toHaveCount(0);
  const old = select('worker:dev');
  await old.check();
  await page.getByRole('row').filter({ hasText: 'worker:dev' }).click();
  await expect(page.getByTestId('item-detail')).toContainText('Estimated');
  await expect(page.getByRole('button', { name: 'Prune Docker system' })).toBeDisabled();
  await page.screenshot({ path: test.info().outputPath('docker.png') });
  await page.getByTestId('cleanup-bar').getByRole('button', { name: 'Clean…' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('image rm sha256:');
  await expect(dialog.getByRole('radio', { name: 'Trash' })).toHaveCount(0);
  const confirm = dialog.getByTestId('confirm-delete');
  await expect(confirm).toBeDisabled();
  await dialog.getByRole('checkbox', { name: /cannot be undone/ }).check();
  await confirm.click();
  await expect(dialog.getByTestId('result-summary')).toContainText('Deleted 1 item');
  await dialog.getByRole('button', { name: 'Close' }).click();
  await expect(old).toHaveCount(0);
  await page.getByRole('button', { name: 'Activity', exact: true }).click();
  await expect(page.getByText('worker:dev').first()).toBeVisible();
});

test('each Docker prune has its own confirmation with scope and exact command', async ({
  page,
}) => {
  await open(page);
  for (const [name, command] of [
    ['Prune build cache', 'builder prune --all --force'],
    ['Prune dangling images', 'image prune --force'],
    ['Prune Docker system', 'system prune --force'],
  ]) {
    await page.getByRole('button', { name, exact: true }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText(command);
    await expect(dialog).not.toContainText('--volumes');
    await expect(dialog.getByTestId('confirm-delete')).toBeDisabled();
    if (name === 'Prune Docker system') await expect(dialog).toContainText('unused networks');
    await dialog.getByRole('button', { name: 'Cancel' }).click();
  }
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.getByLabel('Docker image age in days').fill('365');
  await page.getByLabel('Docker exit age in days').fill('45');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByText('Saved', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Cleanup', exact: true }).click();
  await page.getByRole('button', { name: 'Docker', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Images', exact: true })).toBeVisible();
  await expect(page.getByText('worker:dev', { exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Prune Docker system' })).toHaveCount(0);
});
