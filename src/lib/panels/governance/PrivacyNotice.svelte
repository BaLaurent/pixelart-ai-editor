<script lang="ts">
  // TASK-270 — Privacy notice (§6.6): information message about data shared
  //            with AI clients + a "text-only" (RO-without-image) toggle.

  interface Props {
    /** Whether text-only mode is currently active (RO without pixel data). */
    text_only: boolean;
    /** Called when the user toggles text-only mode. */
    onTextOnlyChange: (enabled: boolean) => void;
  }

  let { text_only, onTextOnlyChange }: Props = $props();
</script>

<section class="privacy-notice" aria-label="Privacy Notice">
  <h3 class="pn-title">Privacy Notice</h3>

  <div class="pn-body">
    <p class="pn-para">
      When an AI client connects to Drawkov, it may access your open document according to the
      consent mode you granted (read-only or read-write). The following information may be shared:
    </p>

    <ul class="pn-list">
      <li>Document dimensions, layer names, frame counts, and palette entries.</li>
      <li>
        Pixel data for the canvas (RGBA values) — <strong>unless text-only mode is active</strong>.
      </li>
      <li>
        Feedback from write operations: the region affected, or the diff of changed pixels,
        depending on the Feedback Verbosity setting.
      </li>
      <li>Your macro list names (not their contents) when the macro tool is invoked.</li>
    </ul>

    <p class="pn-para pn-highlight">
      All AI interactions are recorded in the audit log. You can revoke access or trigger an
      emergency stop (panic) at any time.
    </p>

    <div class="pn-toggle-row">
      <input
        id="pn-text-only"
        type="checkbox"
        class="pn-checkbox"
        checked={text_only}
        onchange={(e) => {
          onTextOnlyChange((e.currentTarget as HTMLInputElement).checked);
        }}
      />
      <label class="pn-toggle-label" for="pn-text-only">
        <strong>Text-only mode</strong> — AI clients in Read-Only mode cannot read pixel data
        (canvas image is withheld; only metadata and layer structure are shared).
      </label>
    </div>
  </div>
</section>

<style>
  .privacy-notice {
    padding: 0.75rem 1rem;
    background: #1a1a2e;
    border: 1px solid #2d2d4e;
    border-left: 3px solid #4a4aaa;
    border-radius: 6px;
    color: #c8c8e8;
    font-family: inherit;
    font-size: 0.875rem;
  }

  .pn-title {
    margin: 0 0 0.6rem;
    font-size: 0.95rem;
    font-weight: 600;
    color: #c0c0e0;
  }

  .pn-body {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  .pn-para {
    margin: 0;
    line-height: 1.55;
    color: #b0b0d0;
  }

  .pn-list {
    margin: 0;
    padding-left: 1.4em;
    color: #a0a0c0;
    line-height: 1.6;
  }

  .pn-list li + li {
    margin-top: 0.25rem;
  }

  .pn-highlight {
    background: rgba(255, 200, 80, 0.07);
    border-left: 2px solid rgba(255, 200, 80, 0.35);
    padding: 0.4em 0.6em;
    border-radius: 3px;
    color: #d0c080;
    font-size: 0.84rem;
  }

  .pn-toggle-row {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
    padding: 0.6rem;
    background: #0e0e22;
    border: 1px solid #3a3a6a;
    border-radius: 4px;
  }

  .pn-checkbox {
    margin-top: 0.2em;
    width: 1rem;
    height: 1rem;
    flex-shrink: 0;
    cursor: pointer;
    accent-color: #4a7aff;
  }

  .pn-toggle-label {
    font-size: 0.84rem;
    color: #b0b8d8;
    cursor: pointer;
    line-height: 1.5;
  }

  .pn-toggle-label strong {
    color: #d0d8f8;
  }
</style>
