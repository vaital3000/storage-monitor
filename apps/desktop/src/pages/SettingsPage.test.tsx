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

  it('omits Demo preferences in release builds', async () => {
    setMockModules(false);
    await open();
    expect(screen.queryByLabelText('Demo threshold in days')).toBeNull();
  });
});
