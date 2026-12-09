<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "./lib/i18n";
  import { app, connect, dismissWelcome, fail } from "./lib/state.svelte";
  import { openPath, post, startEngine } from "./lib/api";
  import ProfileRail from "./lib/ProfileRail.svelte";
  import Buttons from "./tabs/Buttons.svelte";
  import Sensitivity from "./tabs/Sensitivity.svelte";
  import Lighting from "./tabs/Lighting.svelte";
  import Macros from "./tabs/Macros.svelte";
  import Apps from "./tabs/Apps.svelte";
  import Stats from "./tabs/Stats.svelte";
  import Settings from "./tabs/Settings.svelte";

  const TABS = ["buttons", "sensitivity", "lighting", "macros", "apps", "stats", "settings"] as const;
  const initial = new URLSearchParams(location.search).get("tab") as (typeof TABS)[number] | null;
  let tab = $state<(typeof TABS)[number]>(initial && TABS.includes(initial) ? initial : "buttons");
  let starting = $state(false);
  let updateDismissed = $state(sessionStorage.getItem("updateDismissed") ?? "");

  onMount(connect);

  async function start() {
    starting = true;
    try {
      await startEngine();
      setTimeout(() => { connect(); starting = false; }, 1500);
    } catch (e) { fail(e); starting = false; }
  }

  function tabKey(e: KeyboardEvent) {
    const i = TABS.indexOf(tab);
    if (e.key === "ArrowRight") tab = TABS[(i + 1) % TABS.length];
    if (e.key === "ArrowLeft") tab = TABS[(i + TABS.length - 1) % TABS.length];
  }
</script>

{#if app.phase === "connecting"}
  <div class="center muted">{t("app.connecting")}</div>
{:else if app.phase === "down"}
  <div class="center">
    <div class="down">
      <h1>{t("engine.down.title")}</h1>
      <p class="muted">{t("engine.down.body")}</p>
      <div class="row">
        <button class="primary" disabled={starting} onclick={start}>{starting ? t("engine.down.starting") : t("engine.down.start")}</button>
        <button onclick={connect}>{t("engine.down.retry")}</button>
      </div>
    </div>
  </div>
{:else}
  <div class="shell">
    <ProfileRail />
    <main>
      <header>
        <div class="tabs" role="tablist" tabindex="-1" onkeydown={tabKey}>
          {#each TABS as id}
            <button role="tab" aria-selected={tab === id} tabindex={tab === id ? 0 : -1} class:on={tab === id} onclick={() => (tab = id)}>{t(`tab.${id}`)}</button>
          {/each}
        </div>
        {#if app.status}
          <div class="readout" title={app.status.device ?? ""}>
            <span class="led" class:off={!app.status.connected}></span>
            <span class="dev">{app.status.connected ? app.status.device : "—"}</span>
            <span class="num big">{app.status.dpi[0]}</span><span class="unit">dpi</span>
            <span class="num big">{app.status.pollingRate}</span><span class="unit">Hz</span>
          </div>
        {/if}
      </header>

      {#if app.status && !app.status.connected}
        <div class="banner warn">{t("banner.disconnected")}</div>
      {/if}
      {#if app.status?.inputGuard}
        <div class="banner hyper">{t("banner.guard", { exe: app.status.foreground ?? "" })}</div>
      {/if}
      {#if app.input.paused}
        <div class="banner warn row">{t("banner.paused")} <button onclick={() => post("/v1/remap/resume").catch(fail)}>{t("banner.resume")}</button></div>
      {/if}
      {#if app.update?.available && app.update.latest !== updateDismissed}
        <div class="banner info row">
          {t("banner.update", { version: app.update.latest ?? "" })}
          {#if app.update.url}<button class="ghost" onclick={() => openPath(app.update!.url!)}>{t("banner.updateOpen")}</button>{/if}
          <button class="ghost" onclick={() => { updateDismissed = app.update?.latest ?? ""; sessionStorage.setItem("updateDismissed", updateDismissed); }}>{t("banner.dismiss")}</button>
        </div>
      {/if}
      {#if app.problems.length}
        <div class="banner danger">{t("banner.invalid", { list: app.problems.join("; ") })}</div>
      {/if}

      <section class="content scroll">
        {#if tab === "buttons"}<Buttons />
        {:else if tab === "sensitivity"}<Sensitivity />
        {:else if tab === "lighting"}<Lighting />
        {:else if tab === "macros"}<Macros />
        {:else if tab === "apps"}<Apps />
        {:else if tab === "stats"}<Stats />
        {:else}<Settings />{/if}
      </section>
    </main>
  </div>
{/if}

{#if app.phase === "ready" && app.welcome}
  <div class="scrim">
    <div class="welcome panel" role="dialog" aria-modal="true" aria-labelledby="welcome-title">
      <h1 id="welcome-title">{t("welcome.title", { name: app.name })}</h1>
      <p class="muted">{t("welcome.body", { name: app.name })}</p>
      <ul>
        <li>{t("welcome.p1")}</li>
        <li>{t("welcome.p2")}</li>
        <li>{t("welcome.p3")}</li>
      </ul>
      <p class="small">{app.settings?.startWithWindows ? t("welcome.autostartOn") : t("welcome.autostartOff")}</p>
      <div><button class="primary" onclick={dismissWelcome}>{t("welcome.go")}</button></div>
    </div>
  </div>
{/if}

{#if app.toast}
  <div class="toast" class:error={app.toast.error} role="status">
    <span>{app.toast.text}</span>
    {#if app.toast.undo}<button class="ghost" onclick={() => { const u = app.toast?.undo; app.toast = null; u?.().catch(fail); }}>{t("toast.undo")}</button>{/if}
  </div>
{/if}

<style>
  .center { height: 100%; display: grid; place-items: center; }
  .down { max-width: 440px; display: flex; flex-direction: column; gap: 14px; }
  .shell { display: grid; grid-template-columns: 216px 1fr; height: 100vh; overflow: hidden; }
  main { display: flex; flex-direction: column; min-width: 0; min-height: 0; height: 100vh; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 10px 24px 0; border-bottom: 1px solid var(--border); }
  .tabs { display: flex; gap: 2px; }
  .tabs button { border: 0; background: transparent; border-radius: 0; padding: 12px 12px 14px; color: var(--text-muted); position: relative; }
  .tabs button:hover { color: var(--text); }
  .tabs button.on { color: var(--text); font-weight: 600; }
  .tabs button.on::after { content: ""; position: absolute; left: 12px; right: 12px; bottom: -1px; height: 2px; background: var(--accent); border-radius: 2px; }
  .readout { display: flex; align-items: baseline; gap: 6px; padding-bottom: 8px; white-space: nowrap; }
  .readout .dev { color: var(--text-muted); font-size: 12px; margin-right: 10px; }
  .readout .big { font-size: 20px; line-height: 1; }
  .readout .unit { color: var(--text-muted); font-size: 12px; margin-right: 8px; }
  .led { width: 8px; height: 8px; border-radius: 50%; background: var(--success); align-self: center; box-shadow: 0 0 8px var(--success); }
  .led.off { background: var(--text-muted); box-shadow: none; }
  .banner { margin: 12px 24px 0; padding: 10px 14px; border-radius: var(--r-sm); border: 1px solid; font-size: 13px; }
  .banner.warn { color: var(--warning); border-color: color-mix(in srgb, var(--warning) 40%, transparent); background: color-mix(in srgb, var(--warning) 8%, transparent); }
  .banner.hyper { color: var(--hypershift); border-color: color-mix(in srgb, var(--hypershift) 40%, transparent); background: color-mix(in srgb, var(--hypershift) 8%, transparent); }
  .banner.danger { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 40%, transparent); background: color-mix(in srgb, var(--danger) 8%, transparent); }
  .banner.info { color: var(--accent); border-color: color-mix(in srgb, var(--accent) 40%, transparent); background: color-mix(in srgb, var(--accent) 8%, transparent); }
  .banner.info button { padding: 2px 8px; }
  .scrim { position: fixed; inset: 0; background: rgb(0 0 0 / .55); display: grid; place-items: center; z-index: 40; }
  .welcome { max-width: 520px; display: flex; flex-direction: column; gap: 14px; padding: 28px; }
  .welcome ul { margin: 0; padding-left: 20px; display: flex; flex-direction: column; gap: 8px; }
  .welcome .small { font-size: 13px; color: var(--text-muted); }
  .content { flex: 1; min-height: 0; overflow: auto; padding: 24px; }
  .toast { position: fixed; bottom: 20px; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 12px;
    background: var(--surface2); border: 1px solid var(--border); border-radius: var(--r-sm); padding: 8px 8px 8px 16px;
    box-shadow: 0 16px 40px rgb(0 0 0 / .4); z-index: 50; }
  .toast.error { border-color: var(--danger); color: var(--danger); padding-right: 16px; }
  .toast button { color: var(--accent); font-weight: 600; }
</style>
