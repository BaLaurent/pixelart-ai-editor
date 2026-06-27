<script lang="ts">
  // TASK-269 — Audit log viewer + panic button.
  // Displays MCP audit entries in a filterable table; embeds PanicButton prominently.

  import PanicButton from './PanicButton.svelte';
  import type { AuditEntry, AuditKind } from './types.js';

  interface Props {
    /** All audit entries to display (newest-first recommended). */
    entries: AuditEntry[];
    /** Called when the user activates the panic button. */
    onPanic: () => void;
  }

  let { entries, onPanic }: Props = $props();

  // 'all' is a UI sentinel; not part of AuditKind itself.
  type FilterKind = AuditKind | 'all';

  const KIND_OPTIONS: { value: FilterKind; label: string }[] = [
    { value: 'all', label: 'All events' },
    { value: 'tool_call', label: 'Tool calls' },
    { value: 'resource_read', label: 'Resource reads' },
    { value: 'consent', label: 'Consent' },
    { value: 'panic', label: 'Panic' },
    { value: 'denied', label: 'Denied' },
  ];

  let filter_kind = $state<FilterKind>('all');

  const filtered = $derived(
    filter_kind === 'all' ? entries : entries.filter((e) => e.kind === filter_kind),
  );

  function fmt_ts(ts: number): string {
    return new Date(ts).toLocaleTimeString(undefined, { hour12: false });
  }

  function fmt_params(params: Record<string, unknown>): string {
    const str = JSON.stringify(params);
    return str.length > 60 ? str.slice(0, 57) + '…' : str;
  }
</script>

<section class="audit-viewer" aria-label="AI Audit Log">
  <div class="av-toolbar">
    <h3 class="av-title">AI Audit Log</h3>

    <PanicButton {onPanic} />
  </div>

  <div class="av-filter-row">
    <label class="filter-label" for="av-kind-filter">Filter by kind</label>
    <select
      id="av-kind-filter"
      class="filter-select"
      onchange={(e) => {
        filter_kind = (e.currentTarget as HTMLSelectElement).value as FilterKind;
      }}
    >
      {#each KIND_OPTIONS as opt (opt.value)}
        <option value={opt.value} selected={filter_kind === opt.value}>{opt.label}</option>
      {/each}
    </select>

    <span class="entry-count" aria-live="polite">
      {filtered.length} / {entries.length} entries
    </span>
  </div>

  <div class="table-wrap" role="region" aria-label="Audit entries">
    <table class="audit-table">
      <thead>
        <tr>
          <th scope="col">Time</th>
          <th scope="col">Client</th>
          <th scope="col">Kind</th>
          <th scope="col">Tool</th>
          <th scope="col">Params</th>
          <th scope="col">Reverted</th>
        </tr>
      </thead>
      <tbody>
        {#each filtered as entry (entry.ts + entry.client_id + entry.kind)}
          <tr class="audit-row" class:audit-row--reverted={entry.reverted}>
            <td class="cell-ts">{fmt_ts(entry.ts)}</td>
            <td class="cell-client"><code>{entry.client_id}</code></td>
            <td class="cell-kind">
              <span class="kind-badge kind-badge--{entry.kind}">{entry.kind}</span>
            </td>
            <td class="cell-tool">{entry.tool_name ?? '—'}</td>
            <td class="cell-params">{fmt_params(entry.params)}</td>
            <td class="cell-reverted">{entry.reverted ? '↩ yes' : ''}</td>
          </tr>
        {:else}
          <tr>
            <td colspan="6" class="empty-state">No audit entries match the current filter.</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .audit-viewer {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.75rem 1rem;
    background: #12121e;
    border: 1px solid #2d2d4e;
    border-radius: 6px;
    color: #e0e0f0;
    font-family: inherit;
    font-size: 0.875rem;
  }

  .av-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .av-title {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 600;
    color: #c0c0e0;
  }

  .av-filter-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .filter-label {
    font-size: 0.8rem;
    color: #9090b0;
    white-space: nowrap;
  }

  .filter-select {
    background: #1e1e36;
    border: 1px solid #3a3a6a;
    border-radius: 4px;
    color: #e0e0f0;
    padding: 0.2em 0.5em;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .entry-count {
    font-size: 0.78rem;
    color: #6060a0;
    margin-left: auto;
  }

  .table-wrap {
    overflow-x: auto;
  }

  .audit-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.8rem;
  }

  .audit-table th {
    text-align: left;
    padding: 0.3em 0.6em;
    border-bottom: 1px solid #3a3a6a;
    color: #9090c0;
    font-weight: 500;
    white-space: nowrap;
  }

  .audit-row td {
    padding: 0.3em 0.6em;
    border-bottom: 1px solid #1e1e36;
    vertical-align: top;
  }

  .audit-row--reverted td {
    opacity: 0.55;
    text-decoration: line-through;
  }

  .cell-ts {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    color: #8080a0;
  }

  .cell-client code {
    font-size: 0.75rem;
    color: #8080b0;
  }

  .kind-badge {
    display: inline-block;
    padding: 0.1em 0.4em;
    border-radius: 3px;
    font-size: 0.75rem;
    font-weight: 500;
    background: #2a2a4a;
  }

  .kind-badge--tool_call { background: #1a3a5a; color: #80c8ff; }
  .kind-badge--resource_read { background: #1a3a2a; color: #80ffb0; }
  .kind-badge--consent { background: #3a3a1a; color: #ffe080; }
  .kind-badge--panic { background: #4a1a1a; color: #ff8080; }
  .kind-badge--denied { background: #3a1a3a; color: #ff80ff; }

  .cell-params {
    font-family: monospace;
    font-size: 0.75rem;
    color: #7090a0;
    max-width: 18rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cell-reverted {
    color: #a06040;
    white-space: nowrap;
  }

  .empty-state {
    text-align: center;
    color: #505070;
    padding: 1rem;
  }
</style>
