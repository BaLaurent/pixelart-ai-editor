import { render, fireEvent } from '@testing-library/svelte';
import { describe, it, expect, vi } from 'vitest';
import AuditViewer from './AuditViewer.svelte';
import PanicButton from './PanicButton.svelte';
import type { AuditEntry } from './types.js';

// ─── shared fixture ──────────────────────────────────────────────────────────

const ENTRIES: AuditEntry[] = [
  {
    client_id: 'cli_a',
    kind: 'tool_call',
    tool_name: 'draw_pixel',
    params: { at: { x: 0, y: 0 }, color: '#ff0000ff' },
    ts: 1_700_000_000_000,
    reverted: false,
  },
  {
    client_id: 'cli_a',
    kind: 'resource_read',
    params: { resource: 'canvas' },
    ts: 1_700_000_001_000,
    reverted: false,
  },
  {
    client_id: 'cli_b',
    kind: 'denied',
    tool_name: 'clear_layer',
    params: {},
    ts: 1_700_000_002_000,
    reverted: false,
  },
  {
    client_id: 'cli_a',
    kind: 'consent',
    params: { mode: 'rw' },
    ts: 1_700_000_003_000,
    reverted: false,
  },
  {
    client_id: 'cli_a',
    kind: 'tool_call',
    tool_name: 'erase',
    params: { at: { x: 5, y: 5 } },
    ts: 1_700_000_004_000,
    reverted: true,
  },
];

// ─── AuditViewer ─────────────────────────────────────────────────────────────

describe('AuditViewer – list rendering', () => {
  it('renders a table', () => {
    const { getByRole } = render(AuditViewer, { props: { entries: ENTRIES, onPanic: vi.fn() } });
    expect(getByRole('table')).toBeTruthy();
  });

  it('renders one row per entry (plus the header row)', () => {
    const { getAllByRole } = render(AuditViewer, {
      props: { entries: ENTRIES, onPanic: vi.fn() },
    });
    // thead tr (1) + tbody trs (ENTRIES.length)
    const rows = getAllByRole('row');
    expect(rows.length).toBe(1 + ENTRIES.length);
  });

  it('renders a "no entries" message when the list is empty', () => {
    const { getByText } = render(AuditViewer, { props: { entries: [], onPanic: vi.fn() } });
    expect(getByText(/no audit entries/i)).toBeTruthy();
  });

  it('displays entry count in the toolbar', () => {
    const { getByText } = render(AuditViewer, { props: { entries: ENTRIES, onPanic: vi.fn() } });
    expect(getByText(`${ENTRIES.length} / ${ENTRIES.length} entries`)).toBeTruthy();
  });
});

describe('AuditViewer – filter', () => {
  function getFilter(container: HTMLElement) {
    return container.querySelector<HTMLSelectElement>('#av-kind-filter')!;
  }

  it('shows all entries when filter is "all"', () => {
    const { getAllByRole, container } = render(AuditViewer, {
      props: { entries: ENTRIES, onPanic: vi.fn() },
    });
    // filter starts as 'all'
    const sel = getFilter(container as HTMLElement);
    expect(sel.value).toBe('all');
    expect(getAllByRole('row').length).toBe(1 + ENTRIES.length);
  });

  it('filters to only denied entries', async () => {
    const { getAllByRole, container } = render(AuditViewer, {
      props: { entries: ENTRIES, onPanic: vi.fn() },
    });
    const sel = getFilter(container as HTMLElement);
    await fireEvent.change(sel, { target: { value: 'denied' } });

    const rows = getAllByRole('row');
    // 1 header + 1 denied entry
    expect(rows.length).toBe(2);
  });

  it('filters to only consent entries', async () => {
    const { getAllByRole, container } = render(AuditViewer, {
      props: { entries: ENTRIES, onPanic: vi.fn() },
    });
    const sel = getFilter(container as HTMLElement);
    await fireEvent.change(sel, { target: { value: 'consent' } });

    const rows = getAllByRole('row');
    expect(rows.length).toBe(2); // header + 1 consent
  });

  it('filters to tool_call entries (2 in fixture)', async () => {
    const { getAllByRole, container } = render(AuditViewer, {
      props: { entries: ENTRIES, onPanic: vi.fn() },
    });
    const sel = getFilter(container as HTMLElement);
    await fireEvent.change(sel, { target: { value: 'tool_call' } });

    const rows = getAllByRole('row');
    expect(rows.length).toBe(3); // header + 2 tool_call entries
  });

  it('shows empty-state row when filter matches nothing', async () => {
    const entries: AuditEntry[] = [
      { client_id: 'cli_a', kind: 'consent', params: {}, ts: Date.now(), reverted: false },
    ];
    const { getByText, container } = render(AuditViewer, { props: { entries, onPanic: vi.fn() } });
    const sel = getFilter(container as HTMLElement);
    await fireEvent.change(sel, { target: { value: 'panic' } });
    expect(getByText(/no audit entries/i)).toBeTruthy();
  });

  it('updates entry count label after filtering', async () => {
    const { getByText, container } = render(AuditViewer, {
      props: { entries: ENTRIES, onPanic: vi.fn() },
    });
    const sel = getFilter(container as HTMLElement);
    await fireEvent.change(sel, { target: { value: 'denied' } });
    // 1 denied out of 5 total
    expect(getByText('1 / 5 entries')).toBeTruthy();
  });
});

describe('AuditViewer – panic button', () => {
  it('renders the panic button', () => {
    const { getByRole } = render(AuditViewer, { props: { entries: [], onPanic: vi.fn() } });
    expect(getByRole('button', { name: /panic/i })).toBeTruthy();
  });

  it('emits onPanic when panic button is clicked', async () => {
    const onPanic = vi.fn();
    const { getByRole } = render(AuditViewer, { props: { entries: [], onPanic } });
    await fireEvent.click(getByRole('button', { name: /panic/i }));
    expect(onPanic).toHaveBeenCalledOnce();
  });
});

// ─── PanicButton (standalone) ─────────────────────────────────────────────────

describe('PanicButton', () => {
  it('renders a button', () => {
    const { getByRole } = render(PanicButton, { props: { onPanic: vi.fn() } });
    expect(getByRole('button')).toBeTruthy();
  });

  it('emits onPanic when clicked', async () => {
    const onPanic = vi.fn();
    const { getByRole } = render(PanicButton, { props: { onPanic } });
    await fireEvent.click(getByRole('button'));
    expect(onPanic).toHaveBeenCalledOnce();
  });

  it('emits onPanic only once per click', async () => {
    const onPanic = vi.fn();
    const { getByRole } = render(PanicButton, { props: { onPanic } });
    await fireEvent.click(getByRole('button'));
    await fireEvent.click(getByRole('button'));
    expect(onPanic).toHaveBeenCalledTimes(2);
  });

  it('has an accessible label describing emergency stop', () => {
    const { getByRole } = render(PanicButton, { props: { onPanic: vi.fn() } });
    const btn = getByRole('button');
    expect(btn.getAttribute('aria-label')).toMatch(/emergency|revoke all/i);
  });
});
