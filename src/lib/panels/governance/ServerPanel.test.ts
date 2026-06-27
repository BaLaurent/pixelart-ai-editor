import { render, fireEvent } from '@testing-library/svelte';
import { describe, it, expect, vi } from 'vitest';
import ServerPanel from './ServerPanel.svelte';

const BASE = {
  server_enabled: false,
  token: '',
  url: '',
  onToggleServer: vi.fn(),
} as const;

describe('ServerPanel', () => {
  it('renders the toggle switch', () => {
    const { getByRole } = render(ServerPanel, { props: { ...BASE } });
    expect(getByRole('switch')).toBeTruthy();
  });

  it('toggle emits onToggleServer when clicked', async () => {
    const onToggleServer = vi.fn();
    const { getByRole } = render(ServerPanel, {
      props: { ...BASE, onToggleServer },
    });
    await fireEvent.click(getByRole('switch'));
    expect(onToggleServer).toHaveBeenCalledOnce();
  });

  it('toggle shows OFF text when disabled', () => {
    const { getByRole } = render(ServerPanel, { props: { ...BASE } });
    const sw = getByRole('switch');
    expect(sw.textContent?.trim()).toBe('OFF');
    expect(sw.getAttribute('aria-checked')).toBe('false');
  });

  it('toggle shows ON text and aria-checked=true when enabled', () => {
    const { getByRole } = render(ServerPanel, {
      props: { ...BASE, server_enabled: true, token: 'tok', url: 'http://localhost/mcp' },
    });
    const sw = getByRole('switch');
    expect(sw.textContent?.trim()).toBe('ON');
    expect(sw.getAttribute('aria-checked')).toBe('true');
  });

  it('does NOT render token when server is disabled', () => {
    const { queryByText } = render(ServerPanel, {
      props: { ...BASE, token: 'secret-token-123', url: 'http://localhost:7443/mcp' },
    });
    expect(queryByText('secret-token-123')).toBeNull();
  });

  it('does NOT render URL when server is disabled', () => {
    const { queryByText } = render(ServerPanel, {
      props: { ...BASE, token: 'tok', url: 'http://localhost:7443/mcp' },
    });
    expect(queryByText('http://localhost:7443/mcp')).toBeNull();
  });

  it('renders token value when server is enabled', () => {
    const { getByText } = render(ServerPanel, {
      props: { ...BASE, server_enabled: true, token: 'secret-token-123', url: 'http://localhost:7443/mcp' },
    });
    expect(getByText('secret-token-123')).toBeTruthy();
  });

  it('renders URL value when server is enabled', () => {
    const { getByText } = render(ServerPanel, {
      props: { ...BASE, server_enabled: true, token: 'tok', url: 'http://localhost:7443/mcp' },
    });
    expect(getByText('http://localhost:7443/mcp')).toBeTruthy();
  });

  it('renders copy buttons for token and URL when enabled', () => {
    const { getAllByRole } = render(ServerPanel, {
      props: { ...BASE, server_enabled: true, token: 'tok', url: 'http://localhost/mcp' },
    });
    // Expect at least 3 copy buttons: token, URL, config
    const copyBtns = getAllByRole('button', { name: /copy/i });
    expect(copyBtns.length).toBeGreaterThanOrEqual(3);
  });

  it('renders an MCP config block when enabled', () => {
    const { getByLabelText } = render(ServerPanel, {
      props: { ...BASE, server_enabled: true, token: 'tok', url: 'http://localhost/mcp' },
    });
    expect(getByLabelText('MCP config block')).toBeTruthy();
  });

  it('config block contains the token and URL', () => {
    const { getByLabelText } = render(ServerPanel, {
      props: { ...BASE, server_enabled: true, token: 'mytoken', url: 'http://localhost:9999/mcp' },
    });
    const block = getByLabelText('MCP config block');
    expect(block.textContent).toContain('mytoken');
    expect(block.textContent).toContain('http://localhost:9999/mcp');
  });

  it('does not render server-info section when disabled', () => {
    const { queryByLabelText } = render(ServerPanel, { props: { ...BASE } });
    expect(queryByLabelText('Server details')).toBeNull();
  });
});
