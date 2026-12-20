import { fireEvent, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it } from 'vitest';
import App from '../App';
import { settingsGet } from '../lib/ipc';
import { installIpcMock } from '../mocks/ipc';
import { setMockModules } from '../mocks/modules';
import { renderWithClient } from '../test/render';

const button = (name: string) => screen.getByRole('button', { name });
async function open() {
  renderWithClient(<App />);
  fireEvent.click(button('Settings'));
  await screen.findByText('Scan folders');
}

describe('Settings', () => {
  beforeEach(() => installIpcMock());

  it('only publishes changes on save and restores home when the default is removed', async () => {
    await open();
    expect(button('Save changes')).toBeDisabled();
    fireEvent.click(button('Add folder'));
    const path = '/Users/demo/Downloads';
    expect(await screen.findByRole('radio', { name: path })).toBeChecked();
    expect((await settingsGet()).settings.folders).toEqual([]);
    fireEvent.click(button('Save changes'));
    await screen.findByText('Saved');
    expect((await settingsGet()).settings.defaultRoot).toBe(path);
    fireEvent.click(button('Remove ' + path));
    expect(screen.getByRole('radio', { name: '/Users/demo' })).toBeChecked();
    fireEvent.click(button('Save changes'));
    await screen.findByText('Saved');
    expect((await settingsGet()).settings.defaultRoot).toBeNull();
  });

  it('keeps invalid edits visible without changing persisted settings', async () => {
    await open();
    const input = screen.getByLabelText('Exclusion patterns');
    fireEvent.change(input, { target: { value: '../private' } });
    fireEvent.click(button('Save changes'));
    expect(await screen.findByRole('alert')).toHaveTextContent(/relative/i);
    expect(input).toHaveValue('../private');
    expect((await settingsGet()).settings.exclusions).toEqual([]);
    fireEvent.click(button('Reset to defaults'));
    expect(input).toHaveValue('');
  });

  it('saves Docker ages independently and resets them to 30 and 7 days', async () => {
    await open();
    const images = screen.getByLabelText('Docker image age in days');
    const containers = screen.getByLabelText('Docker exit age in days');
    expect(images).toHaveValue(30);
    expect(containers).toHaveValue(7);
    fireEvent.change(images, { target: { value: '45' } });
    fireEvent.click(button('Save changes'));
    await screen.findByText('Saved');
    expect((await settingsGet()).settings.dockerImageDays).toBe(45);
    fireEvent.click(button('Reset to defaults'));
    expect(images).toHaveValue(30);
    expect(containers).toHaveValue(7);
  });

  it('saves Xcode thresholds and restores their defaults', async () => {
    await open();
    const days = await screen.findByLabelText('DerivedData age in days');
    expect(days).toHaveValue(14);
    expect(screen.getByLabelText('Simulator inactivity in days')).toHaveValue(60);
    expect(screen.getByLabelText('Archive age in days')).toHaveValue(90);
    fireEvent.change(days, { target: { value: '35' } });
    fireEvent.click(button('Save changes'));
    await screen.findByText('Saved');
    expect((await settingsGet()).settings.xcodeDerivedDays).toBe(35);
    fireEvent.click(button('Reset to defaults'));
    expect(days).toHaveValue(14);
  });

  it('omits Demo preferences in release builds', async () => {
    setMockModules(false);
    await open();
    expect(screen.queryByLabelText('Demo threshold in days')).toBeNull();
  });
});
