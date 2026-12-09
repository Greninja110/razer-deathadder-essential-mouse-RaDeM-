<script lang="ts">
  import { t } from "../lib/i18n";
  import { app, fail, saveProfile, selectedProfile } from "../lib/state.svelte";
  import { put } from "../lib/api";
  import MouseDiagram from "../lib/MouseDiagram.svelte";

  const profile = $derived(selectedProfile());
  const zones = $derived<any[]>(app.device?.definition?.lighting?.zones ?? [{ id: "logo", label: "Logo" }]);
  const effects = $derived<string[]>(app.device?.definition?.lighting?.effects ?? ["static", "breathing", "off"]);
  const isActive = $derived(app.status?.activeProfile === profile?.id);

  let local = $state<Record<string, { effect: string; brightness: number }>>({});
  $effect(() => {
    const out: Record<string, { effect: string; brightness: number }> = {};
    for (const z of zones) out[z.id] = { effect: "static", brightness: 100, ...(profile?.lighting?.zones?.[z.id] ?? {}) };
    local = out;
  });
  const first = $derived(local[zones[0]?.id] ?? { effect: "static", brightness: 100 });

  let last = 0;
  function preview(zone: string) {
    if (!isActive) return;
    const now = performance.now();
    if (now - last < 50) return;
    last = now;
    put(`/v1/lighting/${zone}?persist=false`, local[zone]).catch(() => {});
  }

  async function commit(change?: (l: any) => void) {
    if (!profile) return;
    const next = structuredClone($state.snapshot(profile));
    next.lighting ??= {};
    next.lighting.zones = $state.snapshot(local);
    change?.(next.lighting);
    try { await saveProfile(next); } catch (e) { fail(e); }
  }
  function setEffect(zone: string, effect: string) {
    local[zone].effect = effect;
    commit();
  }
</script>

{#if profile}
  <div class="bench">
    <div class="subject">
      <MouseDiagram interactive={false} glow={first} />
    </div>
    <div class="stack">
      {#each zones.filter((z) => local[z.id]) as z}
        <div class="panel">
          <h2>{z.label ?? z.id}</h2>
          {#if zones.length === 1 && /scroll|wheel/i.test(z.label ?? "")}<p class="muted small">{t("light.shared")}</p>{/if}
          <div class="field">
            <span class="label">{t("light.effect")}</span>
            <div class="seg">
              {#each effects as fx}
                <button class:on={local[z.id]?.effect === fx} onclick={() => setEffect(z.id, fx)}>{t(`light.${fx}`)}</button>
              {/each}
            </div>
          </div>
          <div class="field">
            <span class="label">{t("light.brightness")}</span>
            <div class="row nowrap">
              <input type="range" min="0" max="100" bind:value={local[z.id].brightness} disabled={local[z.id]?.effect === "off"}
                oninput={() => preview(z.id)} onchange={() => commit()} aria-label={t("light.brightness")} />
              <span class="num pct">{local[z.id]?.brightness}%</span>
            </div>
          </div>
        </div>
      {/each}

      <div class="panel">
        <h2>{t("light.autoOff")}</h2>
        {#if isActive && app.status?.lightsAutoOff}<p class="note">{t("light.nowOff")}</p>{/if}
        <div class="field">
          <span class="label">{t("light.whenDisplayOff")}</span>
          <input type="checkbox" checked={profile.lighting?.offWhenDisplayOff ?? true}
            onchange={(e) => commit((l) => (l.offWhenDisplayOff = e.currentTarget.checked))} />
        </div>
        <div class="field">
          <span class="label">{t("light.whenIdle")}</span>
          <div class="row">
            <select value={profile.lighting?.offWhenIdleMinutes ?? 0}
              onchange={(e) => { const v = +e.currentTarget.value; commit((l) => (l.offWhenIdleMinutes = v || null)); }}>
              <option value={0}>{t("light.never")}</option>
              {#each [1, 2, 5, 10, 15, 30, 60] as m}<option value={m}>{m} {t("light.minutes")}</option>{/each}
            </select>
          </div>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .bench { display: grid; grid-template-columns: minmax(260px, 0.9fr) minmax(360px, 1.1fr); gap: 32px; align-items: start; max-width: 1100px; }
  .subject { position: sticky; top: 0; padding: 12px 24px; display: flex; justify-content: center; }
  .subject :global(svg) { max-width: 340px; }
  .small { font-size: 13px; }
  .nowrap { flex-wrap: nowrap; }
  .pct { width: 52px; text-align: right; font-size: 18px; }
  .note { color: var(--text-muted); font-size: 13px; padding: 6px 0; }
  @media (max-width: 1000px) { .bench { grid-template-columns: 1fr; } .subject { position: static; max-height: 360px; } }
</style>
