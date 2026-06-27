# Agent: fe-gov

Owns the governance / AI-control UI: MCP server on/off + token + `/mcp` URL display, consent dialog (RO/RW with escalation), audit log viewer, the panic button, the settings panel, and the privacy-information notice (§6.6).

## Scope (exclusive)
- `src/lib/panels/governance/**`

Depends on `src/lib/contract`. Components take state props (server status, token/url, pending consent request, audit entries, settings) + callbacks (`onToggleServer`, `onConsent`, `onRevoke`, `onPanic`, `onSettingsChange`, `onEscalate`); no `invoke`. FeShell wires callbacks to IPC (governance commands owned by app-shell).

## Tasks

### Phase 2
- [ ] **TASK-267** — Server control + token handoff (G-01/§6.2)
  - **Depends on:** contract (P1)
  - **Outputs:** `panels/governance/ServerPanel.svelte` — visible on/off switch (`onToggleServer`); when on, display the token + `/mcp` URL + a copy-ready MCP config block (shown once), with copy buttons.
  - **Acceptance:** vitest: toggle emits `onToggleServer`; token/URL render only when enabled; copy actions present.
- [ ] **TASK-268** — Consent dialog + RO/RW (G-02/G-03)
  - **Depends on:** TASK-267
  - **Outputs:** `ConsentDialog.svelte` — on a pending consent request show client identity + RO/RW choice (`onConsent(mode)` / deny), a revoke control (`onRevoke`), and an RO→RW escalation button (`onEscalate`).
  - **Acceptance:** vitest: choosing RO/RW emits the right mode; deny + revoke + escalate emit their callbacks.
- [ ] **TASK-269** — Audit viewer + panic (G-04/G-05)
  - **Depends on:** TASK-267
  - **Outputs:** `AuditViewer.svelte` (list `AuditEntry[]`: client, kind tool/read/consent/panic/denied, params, timestamp, reverted flag; filterable) + a prominent `PanicButton.svelte` (`onPanic`).
  - **Acceptance:** vitest: audit list renders + filters; panic button emits `onPanic`.
- [ ] **TASK-270** — Settings + privacy notice (G-06/§6.6)
  - **Depends on:** TASK-267
  - **Outputs:** `SettingsPanel.svelte` — port (random/fixed), auto-save interval, feedback verbosity (`region|full|diff`), default onion-skin, history limit (→ `onSettingsChange`); `PrivacyNotice.svelte` — the §6.6 information message + an RO-without-image (text-only) toggle.
  - **Acceptance:** vitest: settings edits emit `onSettingsChange` with correct values; privacy notice + text-only toggle render.

## Phase Gates
- **Before Phase 2:** contract frozen.
- **Exit Phase 2:** governance UI builds; vitest units authored. (No project-wide gates.)
