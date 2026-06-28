import { render, fireEvent } from '@testing-library/svelte';
import { describe, it, expect, vi } from 'vitest';
import SettingsPanel from './SettingsPanel.svelte';
import PrivacyNotice from './PrivacyNotice.svelte';
import type { GovernanceSettings } from './types.js';

// ─── fixture ─────────────────────────────────────────────────────────────────

const DEFAULT: GovernanceSettings = {
  port_mode: 'random',
  autosave_interval_secs: 30,
  feedback_verbosity: 'region',
  default_onion: { enabled: false, count: 2, opacity: 0.5 },
  history_limit: 100,
  privacy_acked: false,
  keybindings: {},
};

// ─── SettingsPanel ────────────────────────────────────────────────────────────

describe('SettingsPanel – port mode', () => {
  it('renders Port Mode select', () => {
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange: vi.fn() },
    });
    expect(getByLabelText(/port mode/i)).toBeTruthy();
  });

  it('emits onSettingsChange with port_mode: "fixed" when changed', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/port mode/i), { target: { value: 'fixed' } });
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ port_mode: { fixed: 33135 } }),
    );
  });

  it('emits onSettingsChange with port_mode: "random" when changed back', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: { ...DEFAULT, port_mode: { fixed: 7443 } }, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/port mode/i), { target: { value: 'random' } });
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ port_mode: 'random' }),
    );
  });

  it('Fixed Port input is disabled when port_mode is random', () => {
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange: vi.fn() },
    });
    expect((getByLabelText(/fixed port/i) as HTMLInputElement).disabled).toBe(true);
  });

  it('Fixed Port input is enabled when port_mode is fixed', () => {
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: { ...DEFAULT, port_mode: { fixed: 7443 } }, onSettingsChange: vi.fn() },
    });
    expect((getByLabelText(/fixed port/i) as HTMLInputElement).disabled).toBe(false);
  });

  it('emits updated fixed port when the fixed-port input changes', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: { ...DEFAULT, port_mode: { fixed: 7443 } }, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/fixed port/i), { target: { value: '8080' } });
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ port_mode: { fixed: 8080 } }),
    );
  });
});

describe('SettingsPanel – autosave interval', () => {
  it('renders autosave interval input', () => {
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange: vi.fn() },
    });
    expect(getByLabelText(/autosave interval/i)).toBeTruthy();
  });

  it('emits onSettingsChange with updated autosave_interval_secs', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/autosave interval/i), { target: { value: '60000' } });
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ autosave_interval_secs: 60_000 }),
    );
  });

  it('preserves other fields when autosave changes', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/autosave interval/i), { target: { value: '5000' } });
    const emitted = onSettingsChange.mock.calls[0][0] as GovernanceSettings;
    expect(emitted.port_mode).toBe('random');
    expect(emitted.history_limit).toBe(100);
  });
});

describe('SettingsPanel – feedback verbosity', () => {
  it('renders feedback verbosity select', () => {
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange: vi.fn() },
    });
    expect(getByLabelText(/feedback verbosity/i)).toBeTruthy();
  });

  it('emits onSettingsChange with feedback_verbosity: "full"', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/feedback verbosity/i), { target: { value: 'full' } });
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ feedback_verbosity: 'full' }),
    );
  });

  it('emits onSettingsChange with feedback_verbosity: "diff"', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/feedback verbosity/i), { target: { value: 'diff' } });
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ feedback_verbosity: 'diff' }),
    );
  });
});

describe('SettingsPanel – default onion-skin', () => {
  it('renders default onion-skin checkbox', () => {
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange: vi.fn() },
    });
    expect(getByLabelText(/default onion skin/i)).toBeTruthy();
  });

  it('emits default_onion.enabled: true when checked', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange },
    });
    await fireEvent.click(getByLabelText(/default onion skin/i));
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ default_onion: expect.objectContaining({ enabled: true }) }),
    );
  });

  it('emits default_onion.enabled: false when unchecked', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: { ...DEFAULT, default_onion: { enabled: true, count: 2, opacity: 0.5 } }, onSettingsChange },
    });
    await fireEvent.click(getByLabelText(/default onion skin/i));
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ default_onion: expect.objectContaining({ enabled: false }) }),
    );
  });
});

describe('SettingsPanel – history limit', () => {
  it('renders history limit input', () => {
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange: vi.fn() },
    });
    expect(getByLabelText(/history limit/i)).toBeTruthy();
  });

  it('emits onSettingsChange with updated history_limit', async () => {
    const onSettingsChange = vi.fn();
    const { getByLabelText } = render(SettingsPanel, {
      props: { settings: DEFAULT, onSettingsChange },
    });
    await fireEvent.change(getByLabelText(/history limit/i), { target: { value: '250' } });
    expect(onSettingsChange).toHaveBeenCalledWith(
      expect.objectContaining({ history_limit: 250 }),
    );
  });
});

// ─── PrivacyNotice ────────────────────────────────────────────────────────────

describe('PrivacyNotice', () => {
  it('renders a Privacy Notice section', () => {
    const { getByRole } = render(PrivacyNotice, {
      props: { text_only: false, onTextOnlyChange: vi.fn() },
    });
    // <section aria-label="Privacy Notice">
    expect(getByRole('region', { name: /privacy notice/i })).toBeTruthy();
  });

  it('contains privacy information text about data shared', () => {
    const { container } = render(PrivacyNotice, {
      props: { text_only: false, onTextOnlyChange: vi.fn() },
    });
    expect((container as HTMLElement).textContent?.toLowerCase()).toContain('ai client');
    expect((container as HTMLElement).textContent?.toLowerCase()).toContain('pixel data');
  });

  it('renders the text-only toggle checkbox', () => {
    const { getByRole } = render(PrivacyNotice, {
      props: { text_only: false, onTextOnlyChange: vi.fn() },
    });
    expect(getByRole('checkbox')).toBeTruthy();
  });

  it('checkbox is unchecked by default (text_only = false)', () => {
    const { getByRole } = render(PrivacyNotice, {
      props: { text_only: false, onTextOnlyChange: vi.fn() },
    });
    expect((getByRole('checkbox') as HTMLInputElement).checked).toBe(false);
  });

  it('checkbox is checked when text_only = true', () => {
    const { getByRole } = render(PrivacyNotice, {
      props: { text_only: true, onTextOnlyChange: vi.fn() },
    });
    expect((getByRole('checkbox') as HTMLInputElement).checked).toBe(true);
  });

  it('emits onTextOnlyChange(true) when checkbox is clicked from unchecked', async () => {
    const onTextOnlyChange = vi.fn();
    const { getByRole } = render(PrivacyNotice, {
      props: { text_only: false, onTextOnlyChange },
    });
    await fireEvent.click(getByRole('checkbox'));
    expect(onTextOnlyChange).toHaveBeenCalledWith(true);
  });

  it('emits onTextOnlyChange(false) when checkbox is clicked from checked', async () => {
    const onTextOnlyChange = vi.fn();
    const { getByRole } = render(PrivacyNotice, {
      props: { text_only: true, onTextOnlyChange },
    });
    await fireEvent.click(getByRole('checkbox'));
    expect(onTextOnlyChange).toHaveBeenCalledWith(false);
  });

  it('mentions "text-only" or equivalent in the label', () => {
    const { getByRole } = render(PrivacyNotice, {
      props: { text_only: false, onTextOnlyChange: vi.fn() },
    });
    const region = getByRole('region', { name: /privacy notice/i });
    expect(region.textContent?.toLowerCase()).toMatch(/text.only/);
  });
});
