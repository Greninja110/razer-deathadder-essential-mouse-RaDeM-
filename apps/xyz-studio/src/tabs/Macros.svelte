<script lang="ts">
  import { t } from "../lib/i18n";
  import { app, fail, toast } from "../lib/state.svelte";
  import { del, post, put } from "../lib/api";
  import { keyName } from "../lib/actions";

  let selectedId = $state<string | null>(null);
  let draft = $state<any>(null);

  $effect(() => {
    if (selectedId && !app.macros.some((m) => m.id === selectedId) && draft?.id !== selectedId) selectedId = null;
    if (!selectedId && app.macros.length) selectedId = app.macros[0].id;
  });
  $effect(() => {
    const m = app.macros.find((x) => x.id === selectedId);
    if (m) draft = structuredClone($state.snapshot(m));
  });

  const running = $derived(app.input.runningMacros.includes(draft?.id));
  const dirty = $derived(draft && JSON.stringify(draft) !== JSON.stringify(app.macros.find((m) => m.id === draft.id)));
  const recording = $derived(app.input.recording);

  function freeId(base: string) {
    let id = base, n = 2;
    while (app.macros.some((m) => m.id === id)) id = `${base}-${n++}`;
    return id;
  }
  async function create() {
    const m = { id: freeId("macro"), name: "New macro", steps: [], playback: { mode: "once" }, delays: { mode: "recorded" } };
    try { await post("/v1/macros", m); selectedId = m.id; } catch (e) { fail(e); }
  }
  async function save() {
    try { await put(`/v1/macros/${draft.id}`, $state.snapshot(draft)); toast(t("toast.saved")); } catch (e) { fail(e); }
  }
  async function remove() {
    if (!confirm(t("rail.deleteConfirm", { name: draft.name }))) return;
    try { await del(`/v1/macros/${draft.id}`); selectedId = null; draft = null; } catch (e) { fail(e); }
  }
  async function run() {
    try {
      if (dirty) await save();
      await post(`/v1/macros/${draft.id}/${running ? "stop" : "run"}`);
    } catch (e) { fail(e); }
  }
  async function record() {
    try {
      if (!recording) {
        app.recordSteps = [];
        await post("/v1/macros/record/start");
        app.input.recording = true;
      } else {
        const r = await post("/v1/macros/record/stop");
        app.input.recording = false;
        draft.steps = r.steps;
      }
    } catch (e) { fail(e); }
  }

  // Step helpers: a step is {kind: value}.
  const KINDS = ["keyTap", "keyDown", "keyUp", "click", "mouseDown", "mouseUp", "scroll", "delay", "text", "moveBy"];
  const kindOf = (s: any) => Object.keys(s)[0];
  function blankStep(kind: string): any {
    switch (kind) {
      case "keyTap": case "keyDown": case "keyUp": return { [kind]: "A" };
      case "click": case "mouseDown": case "mouseUp": return { [kind]: "left" };
      case "scroll": return { scroll: 1 };
      case "delay": return { delay: 100 };
      case "text": return { text: "" };
      case "moveBy": return { moveBy: { dx: 0, dy: 0 } };
    }
  }
  function move(i: number, d: number) {
    const s = [...draft.steps];
    const [x] = s.splice(i, 1);
    s.splice(i + d, 0, x);
    draft.steps = s;
  }
  function keyCapture(e: KeyboardEvent, i: number) {
    const name = keyName(e.code);
    if (!name || e.code === "Tab") return;
    e.preventDefault();
    const k = kindOf(draft.steps[i]);
    draft.steps[i] = { [k]: name };
  }
  let addKind = $state("keyTap");
</script>

<div class="layout">
  <aside class="list">
    <button class="primary" onclick={create}>+ {t("macros.new")}</button>
    {#if !app.macros.length}<p class="muted small">{t("macros.empty")}</p>{/if}
    <ul>
      {#each app.macros as m (m.id)}
        <li><button class:sel={m.id === selectedId} onclick={() => (selectedId = m.id)}>
          <span>{m.name}</span>
          {#if app.input.runningMacros.includes(m.id)}<span class="live" aria-label="running"></span>{/if}
          <span class="muted num">{m.steps.length}</span>
        </button></li>
      {/each}
    </ul>
  </aside>

  {#if draft}
    <div class="stack editor">
      <div class="row between">
        <input class="title" bind:value={draft.name} aria-label={t("macros.name")} />
        <div class="row">
          <button class:rec={recording} onclick={record}>{recording ? t("macros.stopRecording") : "● " + t("macros.record")}</button>
          <button onclick={run} disabled={!draft.steps.length}>{running ? t("macros.stop") : "▶ " + t("macros.run")}</button>
          <button class="primary" disabled={!dirty} onclick={save}>{t("macros.save")}</button>
        </div>
      </div>

      <div class="panel">
        <div class="field">
          <span class="label">{t("macros.playback")}</span>
          <div class="row">
            <div class="seg">
              {#each ["once", "repeat", "whileHeld", "toggle"] as mode}
                <button class:on={draft.playback.mode === mode}
                  onclick={() => (draft.playback = mode === "repeat" ? { mode, count: 3 } : { mode })}>{t(`macros.${mode}`)}</button>
              {/each}
            </div>
            {#if draft.playback.mode === "repeat"}
              <input type="number" class="short" min="1" max="10000" bind:value={draft.playback.count} /> {t("macros.times")}
            {/if}
          </div>
        </div>
        <div class="field">
          <span class="label">{t("macros.delays")}</span>
          <div class="row">
            <div class="seg">
              {#each ["recorded", "fixed", "none"] as mode}
                <button class:on={draft.delays.mode === mode}
                  onclick={() => (draft.delays = mode === "fixed" ? { mode, ms: 50 } : { mode })}>{t(`macros.delays.${mode}`)}</button>
              {/each}
            </div>
            {#if draft.delays.mode === "fixed"}<input type="number" class="short" min="0" max="60000" bind:value={draft.delays.ms} /> ms{/if}
          </div>
        </div>
      </div>

      <div class="panel">
        <h2>{t("macros.steps")}</h2>
        {#if recording}
          <p class="rec-note">{t("macros.recording")}</p>
          <ol class="steps">{#each app.recordSteps as s}<li><span class="kind">{t(`macros.step.${kindOf(s)}`)}</span> <span class="num">{JSON.stringify(Object.values(s)[0])}</span></li>{/each}</ol>
        {:else}
          {#if !draft.steps.length}<p class="muted">{t("macros.noSteps")}</p>{/if}
          <ol class="steps">
            {#each draft.steps as s, i}
              {@const k = kindOf(s)}
              <li class:delay={k === "delay"}>
                <span class="kind">{t(`macros.step.${k}`)}</span>
                {#if k === "keyTap" || k === "keyDown" || k === "keyUp"}
                  <input class="key" value={s[k]} onkeydown={(e) => keyCapture(e, i)} aria-label="Key (press to set)" readonly />
                {:else if k === "click" || k === "mouseDown" || k === "mouseUp"}
                  <select bind:value={s[k]}>{#each ["left", "right", "middle", "back", "forward"] as b}<option>{b}</option>{/each}</select>
                {:else if k === "scroll"}
                  <input type="number" class="short" bind:value={s.scroll} />
                {:else if k === "delay"}
                  <input type="number" class="short" min="0" max="60000" bind:value={s.delay} /> ms
                {:else if k === "text"}
                  <input bind:value={s.text} />
                {:else if k === "moveBy"}
                  <input type="number" class="short" bind:value={s.moveBy.dx} /> <input type="number" class="short" bind:value={s.moveBy.dy} />
                {:else}
                  <span class="num muted">{JSON.stringify(s[k])}</span>
                {/if}
                <span class="tools">
                  <button class="ghost" disabled={i === 0} onclick={() => move(i, -1)} aria-label="Move up">↑</button>
                  <button class="ghost" disabled={i === draft.steps.length - 1} onclick={() => move(i, 1)} aria-label="Move down">↓</button>
                  <button class="ghost" onclick={() => (draft.steps = draft.steps.filter((_: any, j: number) => j !== i))} aria-label={t("common.remove")}>✕</button>
                </span>
              </li>
            {/each}
          </ol>
          <div class="row">
            <select bind:value={addKind}>{#each KINDS as k}<option value={k}>{t(`macros.step.${k}`)}</option>{/each}</select>
            <button onclick={() => (draft.steps = [...draft.steps, blankStep(addKind)])}>+ {t("macros.addStep")}</button>
          </div>
        {/if}
      </div>
      <div><button class="danger ghost" onclick={remove}>{t("macros.delete")}</button></div>
    </div>
  {/if}
</div>

<style>
  .layout { display: grid; grid-template-columns: 220px 1fr; gap: 28px; max-width: 1100px; align-items: start; }
  .list { display: flex; flex-direction: column; gap: 10px; }
  .list ul { list-style: none; margin: 0; padding: 0; }
  .list li button { width: 100%; display: flex; gap: 8px; align-items: center; border: 0; background: transparent; text-align: left; padding: 8px 10px; }
  .list li button span:first-child { flex: 1; }
  .list li button.sel { background: var(--surface2); }
  .live { width: 8px; height: 8px; border-radius: 50%; background: var(--success); }
  .small { font-size: 13px; }
  .between { justify-content: space-between; }
  .title { font-size: 20px; font-weight: 600; background: transparent; border-color: transparent; padding-left: 0; }
  .title:hover, .title:focus { border-color: var(--border); padding-left: 10px; }
  .short { width: 80px; }
  .rec { color: var(--danger); border-color: var(--danger); }
  .rec-note { color: var(--danger); font-size: 13px; padding: 4px 0 8px; }
  .steps { margin: 12px 0; padding-left: 28px; display: flex; flex-direction: column; gap: 4px; }
  .steps li { display: flex; align-items: center; gap: 10px; padding: 3px 0; }
  .steps li.delay { color: var(--text-muted); }
  .steps .kind { width: 104px; font-size: 13px; color: var(--text-muted); }
  .steps .key { width: 110px; cursor: pointer; }
  .tools { margin-left: auto; display: flex; }
  .tools button { padding: 2px 8px; }
</style>
