<script lang="ts">
  import { onMount } from "svelte";
  import { setEventFilters } from "../lib/api";
  import { t } from "../lib/i18n";
  import { app, fail, saveProfile, selectedProfile } from "../lib/state.svelte";
  import { BUTTONS, blank, describe, type ButtonId } from "../lib/actions";
  import MouseDiagram from "../lib/MouseDiagram.svelte";
  import ActionEditor from "../lib/ActionEditor.svelte";

  let layer = $state<"standard" | "hypershift">("standard");
  let button = $state<ButtonId>("back");
  let draft = $state<any>(blank("default"));

  const profile = $derived(selectedProfile());
  const deviceButtons = $derived<string[]>(app.device?.definition?.buttons ?? BUTTONS);
  const bindings = $derived(profile?.bindings?.[layer] ?? {});
  const locked = $derived(layer === "standard" && button === "left");
  const glow = $derived.by(() => {
    const z = profile?.lighting?.zones?.logo ?? { effect: "static", brightness: 100 };
    return { effect: z.effect, brightness: z.brightness };
  });

  // Reload the draft when the selection or the saved binding changes.
  $effect(() => {
    const saved = profile?.bindings?.[layer]?.[button];
    draft = saved ? structuredClone($state.snapshot(saved)) : blank("default");
  });

  // Live press highlighting: ask the engine for presses only while this tab is open.
  onMount(() => {
    setEventFilters(["*", "button.pressed"]);
    return () => {
      setEventFilters([]);
      app.pressed = {};
    };
  });
  const pressed = $derived(Object.keys(app.pressed));

  // Pressing a side or wheel button on the mouse selects it (left/right are used to
  // operate this window, so they only light up). Never discards unsaved edits.
  const PICKABLE = ["middle", "back", "forward"];
  let lastPressed: string[] = [];
  $effect(() => {
    const now = pressed;
    const fresh = now.filter((b) => !lastPressed.includes(b));
    lastPressed = now;
    const b = fresh.find((x) => PICKABLE.includes(x)) as ButtonId | undefined;
    if (b && !dirty) button = b;
  });

  const dirty = $derived(JSON.stringify(draft) !== JSON.stringify(bindings[button] ?? blank("default")));

  async function save() {
    if (!profile) return;
    const next = structuredClone($state.snapshot(profile));
    next.bindings ??= {};
    next.bindings[layer] ??= {};
    if (draft.type === "default") delete next.bindings[layer][button];
    else next.bindings[layer][button] = $state.snapshot(draft);
    try { await saveProfile(next); } catch (e) { fail(e); }
  }
  async function reset() {
    draft = blank("default");
    await save();
  }
</script>

{#if profile}
  <div class="bench">
    <div class="subject">
      <MouseDiagram selected={button} {layer} {glow} {pressed} bound={Object.keys(bindings)} onselect={(b: ButtonId) => (button = b)} />
    </div>

    <div class="controls stack">
      <div class="row between">
        <div class="seg" role="radiogroup" aria-label="Layer">
          <button class:on={layer === "standard"} onclick={() => (layer = "standard")}>{t("buttons.standard")}</button>
          <button class:on={layer === "hypershift"} class="hs" onclick={() => (layer = "hypershift")}>{t("buttons.hypershift")}</button>
        </div>
      </div>
      {#if layer === "hypershift"}<p class="muted small">{t("buttons.hypershiftHint")}</p>{/if}
      <p class="muted small">{t("buttons.pressHint")}</p>

      <div class="panel" class:hyper={layer === "hypershift"}>
        <h2>{t(`button.${button}`)}</h2>
        {#if locked}
          <p class="muted">{t("buttons.leftLocked")}</p>
        {:else}
          <ActionEditor bind:action={draft} stages={profile.performance?.stages?.length ?? 1} allowHypershift={layer === "standard"} />
          <div class="row actions">
            <button class="primary" disabled={!dirty} onclick={save}>{t("buttons.apply")}</button>
            <button class="ghost" disabled={!bindings[button]} onclick={reset}>{t("buttons.reset")}</button>
          </div>
        {/if}
      </div>

      <ul class="list" aria-label={t("buttons.hint")}>
        {#each BUTTONS.filter((b) => deviceButtons.includes(b)) as b}
          {@const a = bindings[b]}
          <li>
            <button class:sel={b === button} class:down={pressed.includes(b)} onclick={() => (button = b)}>
              <span>{t(`button.${b}`)}</span>
              <span class:muted={!a} class:set={!!a}>{describe(a, app.macros, app.profiles)}</span>
            </button>
          </li>
        {/each}
      </ul>
    </div>
  </div>
{/if}

<style>
  .bench { display: grid; grid-template-columns: minmax(260px, 0.9fr) minmax(360px, 1.1fr); gap: 32px; align-items: start; max-width: 1100px; }
  .subject { position: sticky; top: 0; padding: 12px 24px; max-height: calc(100vh - 140px); display: flex; justify-content: center; }
  .subject :global(svg) { max-width: 340px; }
  .between { justify-content: space-between; }
  .small { font-size: 13px; max-width: 60ch; }
  .panel h2 { margin-bottom: 6px; }
  .panel.hyper { border-color: color-mix(in srgb, var(--hypershift) 45%, var(--border)); }
  .seg .hs.on { background: var(--hypershift); border-color: var(--hypershift); color: var(--bg); }
  .actions { padding-top: 12px; }
  .list { list-style: none; margin: 0; padding: 0; }
  .list button { width: 100%; display: flex; justify-content: space-between; gap: 12px; border: 0; border-radius: var(--r-sm); background: transparent; padding: 8px 12px; text-align: left; }
  .list button:hover { background: var(--surface1); }
  .list button.sel { background: var(--surface2); }
  .list .set { color: var(--accent); }
  .list button.down, .list button.sel.down { background: color-mix(in srgb, var(--accent) 30%, transparent); box-shadow: inset 4px 0 0 var(--accent); }
  @media (max-width: 1000px) { .bench { grid-template-columns: 1fr; } .subject { position: static; max-height: 380px; } }
</style>
