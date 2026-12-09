<script lang="ts">
  import { t } from "../lib/i18n";
  import { app, fail, saveProfile, selectedProfile } from "../lib/state.svelte";
  import { put } from "../lib/api";

  const profile = $derived(selectedProfile());
  const range = $derived(app.device?.definition?.dpi ?? { min: 100, max: 6400, step: 1 });
  const rates = $derived<number[]>(app.device?.definition?.pollingRates ?? [125, 500, 1000]);
  const isActive = $derived(app.status?.activeProfile === profile?.id);

  let stages = $state<{ x: number; y?: number }[]>([]);
  let active = $state(0);
  $effect(() => {
    stages = structuredClone($state.snapshot(profile?.performance?.stages ?? [])) as any;
    active = profile?.performance?.activeStage ?? 0;
  });

  const shown = $derived(stages[active] ?? stages[0] ?? { x: 0 });

  let last = 0;
  function preview(i: number) {
    if (!isActive || i !== active) return;
    const now = performance.now();
    if (now - last < 50) return;
    last = now;
    const s = stages[i];
    put("/v1/dpi?persist=false", { x: s.x, y: s.y ?? s.x }).catch(() => {});
  }

  async function commit() {
    if (!profile) return;
    const next = structuredClone($state.snapshot(profile));
    next.performance.stages = $state.snapshot(stages);
    next.performance.activeStage = Math.min(active, stages.length - 1);
    try { await saveProfile(next); } catch (e) { fail(e); }
  }

  function add() {
    if (stages.length >= 5) return;
    const lastX = stages[stages.length - 1]?.x ?? 800;
    stages = [...stages, { x: Math.min(range.max, lastX * 2) }];
    commit();
  }
  function remove(i: number) {
    if (stages.length <= 1) return;
    stages = stages.filter((_, j) => j !== i);
    if (active >= stages.length) active = stages.length - 1;
    commit();
  }
  function toggleY(i: number) {
    const s = stages[i];
    stages[i] = s.y === undefined ? { x: s.x, y: s.x } : { x: s.x };
    commit();
  }
  async function setRate(hz: number) {
    if (!profile) return;
    const next = structuredClone($state.snapshot(profile));
    next.performance.pollingRate = hz;
    try { await saveProfile(next); } catch (e) { fail(e); }
  }
  const snap = (v: number) => Math.max(range.min, Math.min(range.max, Math.round(v / range.step) * range.step));
</script>

{#if profile}
  <div class="bench">
    <div class="readout">
      <div class="dpi num">{shown.x}{#if shown.y !== undefined && shown.y !== shown.x}<span class="y"> × {shown.y}</span>{/if}</div>
      <p class="muted">{t("sens.stage", { n: active + 1 })} · dpi</p>
      <div class="ladder" aria-hidden="true">
        {#each stages as s, i}
          <div class="rung" class:on={i === active} style:height="{8 + (s.x / range.max) * 120}px"></div>
        {/each}
      </div>
    </div>

    <div class="stack">
      <div class="panel">
        <h2>{t("sens.stages")}</h2>
        <p class="muted small">{t("sens.stagesHint")}</p>
        <ol class="stages">
          {#each stages as s, i}
            <li class:on={i === active}>
              <label class="pick" title={t("sens.stage", { n: i + 1 })}>
                <input type="radio" name="stage" checked={i === active} onchange={() => { active = i; commit(); }} />
                <span class="num n">{i + 1}</span>
              </label>
              <div class="sliders">
                <div class="row nowrap">
                  {#if s.y !== undefined}<span class="axis">X</span>{/if}
                  <input type="range" min={range.min} max={range.max} step={range.step} bind:value={s.x}
                    oninput={() => preview(i)} onchange={commit} aria-label="DPI" />
                  <input class="numbox num" type="number" min={range.min} max={range.max} step={range.step}
                    value={s.x} onchange={(e) => { s.x = snap(+e.currentTarget.value); commit(); }} />
                </div>
                {#if s.y !== undefined}
                  <div class="row nowrap">
                    <span class="axis">Y</span>
                    <input type="range" min={range.min} max={range.max} step={range.step} bind:value={s.y}
                      oninput={() => preview(i)} onchange={commit} aria-label="DPI Y" />
                    <input class="numbox num" type="number" min={range.min} max={range.max} step={range.step}
                      value={s.y} onchange={(e) => { s.y = snap(+e.currentTarget.value); commit(); }} />
                  </div>
                {/if}
              </div>
              <div class="row nowrap tools">
                <button class="ghost small" onclick={() => toggleY(i)} title={t("sens.separateXY")}>X/Y</button>
                <button class="ghost small" disabled={stages.length <= 1} onclick={() => remove(i)} aria-label={t("common.remove")}>✕</button>
              </div>
            </li>
          {/each}
        </ol>
        <button disabled={stages.length >= 5} onclick={add}>+ {t("sens.addStage")}</button>
      </div>

      <div class="panel">
        <h2>{t("sens.polling")}</h2>
        <p class="muted small">{t("sens.pollingHint")}</p>
        <div class="seg" style="margin-top: 12px">
          {#each rates as hz}
            <button class:on={profile.performance.pollingRate === hz} onclick={() => setRate(hz)}><span class="num">{hz}</span> Hz</button>
          {/each}
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .bench { display: grid; grid-template-columns: minmax(240px, 0.7fr) minmax(380px, 1.3fr); gap: 40px; align-items: start; max-width: 1100px; }
  .readout { position: sticky; top: 0; padding-top: 24px; }
  .dpi { font-size: clamp(72px, 9vw, 120px); line-height: .9; letter-spacing: -0.02em; font-weight: 600; }
  .dpi .y { font-size: .45em; color: var(--text-muted); }
  .ladder { display: flex; align-items: flex-end; gap: 8px; height: 140px; margin-top: 28px; }
  .rung { width: 26px; border-radius: 4px 4px 0 0; background: var(--surface2); border: 1px solid var(--border); transition: height .2s, background .2s; }
  .rung.on { background: var(--accent); border-color: var(--accent); box-shadow: 0 0 18px color-mix(in srgb, var(--accent) 45%, transparent); }
  .small { font-size: 13px; }
  .stages { list-style: none; margin: 14px 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .stages li { display: grid; grid-template-columns: 44px 1fr auto; gap: 10px; align-items: center; padding: 8px; border-radius: var(--r-sm); border: 1px solid transparent; }
  .stages li.on { border-color: color-mix(in srgb, var(--accent) 50%, var(--border)); background: color-mix(in srgb, var(--accent) 6%, transparent); }
  .pick { cursor: pointer; }
  .pick input { position: absolute; opacity: 0; }
  .pick .n { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; border: 1px solid var(--border); font-size: 16px; }
  li.on .pick .n { background: var(--accent); color: var(--accent-contrast); border-color: var(--accent); }
  .pick:has(input:focus-visible) .n { outline: 2px solid var(--accent); outline-offset: 2px; }
  .sliders { display: flex; flex-direction: column; gap: 4px; }
  .nowrap { flex-wrap: nowrap; }
  .axis { width: 12px; color: var(--text-muted); font-size: 12px; }
  .numbox { width: 84px; text-align: right; font-size: 15px; }
  .tools button { padding: 4px 8px; color: var(--text-muted); }
  @media (max-width: 1000px) { .bench { grid-template-columns: 1fr; } .readout { position: static; } }
</style>
