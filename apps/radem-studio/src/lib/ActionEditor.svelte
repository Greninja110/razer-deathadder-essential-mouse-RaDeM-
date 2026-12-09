<script lang="ts">
  import { t } from "./i18n";
  import { ACTION_TYPES, MEDIA, MOUSE_FNS, MOUSE_LABEL, SHORTCUTS, blank, keyName } from "./actions";
  import { app } from "./state.svelte";

  let { action = $bindable(), stages = 1, allowHypershift = true } = $props();

  let capturing = $state(false);
  let captured: string[] = [];

  function setType(type: string) {
    action = blank(type);
  }

  function capture(e: KeyboardEvent) {
    if (!capturing) return;
    e.preventDefault();
    if (e.code === "Escape" && captured.length === 0) { capturing = false; return; }
    const name = keyName(e.code);
    if (name && !captured.includes(name)) captured = [...captured, name];
  }
  function release(e: KeyboardEvent) {
    if (!capturing) return;
    e.preventDefault();
    // Done when every key is up.
    if (!e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey && captured.length) {
      action = { ...action, keys: captured };
      captured = [];
      capturing = false;
    }
  }
</script>

<div class="stack">
  <div class="field">
    <span class="label">{t("action.type")}</span>
    <select value={action.type} onchange={(e) => setType(e.currentTarget.value)}>
      {#each ACTION_TYPES.filter((x) => allowHypershift || x !== "hypershift") as ty}
        <option value={ty}>{t(`action.${ty}`)}</option>
      {/each}
    </select>
  </div>

  {#if action.type === "keys"}
    <div class="field">
      <span class="label">{t("action.keys")}</span>
      <button class="capture" class:on={capturing} onclick={() => { capturing = true; captured = []; }}
        onkeydown={capture} onkeyup={release} onblur={() => (capturing = false)}>
        {#if capturing}
          {t("action.keys.capturing")}
        {:else if action.keys.length}
          <span class="row">{#each action.keys as k}<span class="kbd">{k}</span>{/each}</span>
        {:else}
          {t("action.keys.capture")}
        {/if}
      </button>
    </div>
    <div class="field">
      <span class="label">{t("action.keys.mode")}</span>
      <div class="seg">
        <button class:on={action.mode !== "hold"} onclick={() => (action = { ...action, mode: "tap" })}>{t("action.keys.tap")}</button>
        <button class:on={action.mode === "hold"} onclick={() => (action = { ...action, mode: "hold" })}>{t("action.keys.hold")}</button>
      </div>
    </div>
  {:else if action.type === "mouse"}
    <div class="field">
      <span class="label">{t("action.mouse")}</span>
      <select bind:value={action.button}>
        {#each MOUSE_FNS as f}<option value={f}>{MOUSE_LABEL[f]}</option>{/each}
      </select>
    </div>
  {:else if action.type === "media"}
    <div class="field">
      <span class="label">{t("action.media")}</span>
      <select bind:value={action.key}>
        {#each Object.entries(MEDIA) as [k, v]}<option value={k}>{v}</option>{/each}
      </select>
    </div>
  {:else if action.type === "shortcut"}
    <div class="field">
      <span class="label">{t("action.shortcut")}</span>
      <select bind:value={action.id}>
        {#each Object.entries(SHORTCUTS) as [k, v]}<option value={k}>{v}</option>{/each}
      </select>
    </div>
  {:else if action.type === "text"}
    <div class="field">
      <span class="label">{t("action.text")}</span>
      <textarea rows="3" placeholder={t("action.text.placeholder")} bind:value={action.text}></textarea>
    </div>
  {:else if action.type === "launch"}
    <div class="field">
      <span class="label">{t("action.launch.target")}</span>
      <input placeholder="C:\Program Files\App\app.exe  ·  https://…" bind:value={action.target} />
    </div>
    <div class="field">
      <span class="label">{t("action.launch.args")}</span>
      <input value={(action.args ?? []).join(" ")}
        onchange={(e) => (action = { ...action, args: e.currentTarget.value.split(" ").filter(Boolean) })} />
    </div>
  {:else if action.type === "macro"}
    <div class="field">
      <span class="label">{t("action.macro")}</span>
      {#if app.macros.length}
        <select bind:value={action.id}>
          <option value="" disabled>—</option>
          {#each app.macros as m}<option value={m.id}>{m.name}</option>{/each}
        </select>
      {:else}
        <span class="muted">{t("action.macro.none")}</span>
      {/if}
    </div>
  {:else if action.type === "sensitivity"}
    <div class="field">
      <span class="label">{t("action.sensitivity")}</span>
      <select value={action.op} onchange={(e) => {
        const op = e.currentTarget.value;
        action = op === "clutch" ? { type: "sensitivity", op, dpi: 400 } : op === "setStage" ? { type: "sensitivity", op, index: 0 } : { type: "sensitivity", op };
      }}>
        {#each ["stageUp", "stageDown", "cycle", "setStage", "clutch"] as op}
          <option value={op}>{t(`action.sens.${op}`)}</option>
        {/each}
      </select>
    </div>
    {#if action.op === "setStage"}
      <div class="field">
        <span class="label">{t("action.sens.setStage")}</span>
        <select bind:value={action.index}>
          {#each Array(stages) as _, i}<option value={i}>{t("sens.stage", { n: i + 1 })}</option>{/each}
        </select>
      </div>
    {:else if action.op === "clutch"}
      <div class="field">
        <span class="label">DPI</span>
        <input type="number" min="100" max="6400" step="50" bind:value={action.dpi} />
      </div>
    {/if}
  {:else if action.type === "profile"}
    <div class="field">
      <span class="label">{t("action.profile")}</span>
      <select value={action.op} onchange={(e) => {
        const op = e.currentTarget.value;
        action = op === "switch" ? { type: "profile", op, id: app.profiles[0]?.id ?? "" } : { type: "profile", op };
      }}>
        {#each ["next", "previous", "switch"] as op}<option value={op}>{t(`action.profile.${op}`)}</option>{/each}
      </select>
    </div>
    {#if action.op === "switch"}
      <div class="field">
        <span class="label">{t("apps.profile")}</span>
        <select bind:value={action.id}>
          {#each app.profiles as p}<option value={p.id}>{p.name}</option>{/each}
        </select>
      </div>
    {/if}
  {/if}
</div>

<style>
  .capture { text-align: left; min-height: 38px; background: var(--bg); }
  .capture.on { border-color: var(--accent); color: var(--accent); }
</style>
