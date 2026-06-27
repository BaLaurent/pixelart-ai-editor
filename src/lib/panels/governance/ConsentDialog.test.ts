import { render, fireEvent } from '@testing-library/svelte';
import { describe, it, expect, vi } from 'vitest';
import ConsentDialog from './ConsentDialog.svelte';
import type { Mode } from '$lib/contract';

const PENDING = { client_id: 'cli_abc', client_name: 'SuperAI Assistant' };

const BASE_PROPS = {
  request: null as typeof PENDING | null,
  current_mode: null as Mode | null,
  onConsent: vi.fn(),
  onDeny: vi.fn(),
  onRevoke: vi.fn(),
  onEscalate: vi.fn(),
};

describe('ConsentDialog – no request', () => {
  it('renders nothing when request is null and no active mode', () => {
    const { queryByRole } = render(ConsentDialog, { props: { ...BASE_PROPS } });
    expect(queryByRole('dialog')).toBeNull();
  });
});

describe('ConsentDialog – pending request', () => {
  function renderWithRequest(overrides: Partial<typeof BASE_PROPS> = {}) {
    return render(ConsentDialog, {
      props: { ...BASE_PROPS, request: PENDING, ...overrides },
    });
  }

  it('shows the dialog when a request is present', () => {
    const { getByRole } = renderWithRequest();
    expect(getByRole('dialog')).toBeTruthy();
  });

  it('displays the client name', () => {
    const { getByText } = renderWithRequest();
    expect(getByText('SuperAI Assistant')).toBeTruthy();
  });

  it('displays the client id', () => {
    const { getByText } = renderWithRequest();
    expect(getByText(/cli_abc/)).toBeTruthy();
  });

  it('emits onConsent("ro") when RO button clicked', async () => {
    const onConsent = vi.fn();
    const { getByRole } = renderWithRequest({ onConsent });
    await fireEvent.click(getByRole('button', { name: /read-only/i }));
    expect(onConsent).toHaveBeenCalledWith('ro');
  });

  it('emits onConsent("rw") when RW button clicked', async () => {
    const onConsent = vi.fn();
    const { getByRole } = renderWithRequest({ onConsent });
    await fireEvent.click(getByRole('button', { name: /read-write/i }));
    expect(onConsent).toHaveBeenCalledWith('rw');
  });

  it('emits onDeny when Deny button clicked', async () => {
    const onDeny = vi.fn();
    const { getByRole } = renderWithRequest({ onDeny });
    await fireEvent.click(getByRole('button', { name: /deny/i }));
    expect(onDeny).toHaveBeenCalledOnce();
  });

  it('does not emit onConsent for deny', async () => {
    const onConsent = vi.fn();
    const onDeny = vi.fn();
    const { getByRole } = renderWithRequest({ onConsent, onDeny });
    await fireEvent.click(getByRole('button', { name: /deny/i }));
    expect(onConsent).not.toHaveBeenCalled();
  });
});

describe('ConsentDialog – active RO session', () => {
  function renderActive(mode: Mode, overrides: Partial<typeof BASE_PROPS> = {}) {
    return render(ConsentDialog, {
      props: { ...BASE_PROPS, current_mode: mode, ...overrides },
    });
  }

  it('shows revoke button when there is an active session', () => {
    const { getByRole } = renderActive('ro');
    expect(getByRole('button', { name: /revoke/i })).toBeTruthy();
  });

  it('emits onRevoke when revoke button clicked', async () => {
    const onRevoke = vi.fn();
    const { getByRole } = renderActive('ro', { onRevoke });
    await fireEvent.click(getByRole('button', { name: /revoke/i }));
    expect(onRevoke).toHaveBeenCalledOnce();
  });

  it('shows escalate button in RO mode', () => {
    const { getByRole } = renderActive('ro');
    expect(getByRole('button', { name: /escalate/i })).toBeTruthy();
  });

  it('emits onEscalate when escalate button clicked', async () => {
    const onEscalate = vi.fn();
    const { getByRole } = renderActive('ro', { onEscalate });
    await fireEvent.click(getByRole('button', { name: /escalate/i }));
    expect(onEscalate).toHaveBeenCalledOnce();
  });
});

describe('ConsentDialog – active RW session', () => {
  it('does NOT show escalate button in RW mode (already at max)', () => {
    const { queryByRole } = render(ConsentDialog, {
      props: { ...BASE_PROPS, current_mode: 'rw' },
    });
    expect(queryByRole('button', { name: /escalate/i })).toBeNull();
  });

  it('still shows revoke button in RW mode', () => {
    const { getByRole } = render(ConsentDialog, {
      props: { ...BASE_PROPS, current_mode: 'rw' },
    });
    expect(getByRole('button', { name: /revoke/i })).toBeTruthy();
  });
});
