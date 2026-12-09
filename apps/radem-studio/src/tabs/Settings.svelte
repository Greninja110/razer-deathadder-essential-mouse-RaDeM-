<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { app, fail, loadThemes, toast } from "../lib/state.svelte";
  import { currentBase, currentToken, dataFolder, del, discover, download, get, openPath, patch, pickFile, post, put } from "../lib/api";
  import { TOKENS, applyTheme, contrast, type Theme } from "../lib/theme";

  const themeId = $derived(app.settings?.activeTheme ?? "graphite-ice");
  const active = $derived(app.themes.find((x) => x.id === themeId) ?? app.themes[0]);
  let draft = $state<Theme | null>(null);
  $effect(() => { draft = active && !active.builtIn ? structuredClone($state.snapshot(active)) as Theme : null; });

  let port = $state(0);
  let showToken = $state(false);
  let folder = $state("");
  let version = $state("");
  $effect(() => { if (app.settings && !port) port = app.settings.api.port; });
  onMount(async () => {
    folder = await dataFolder().catch(() => "");
    version = (await get("/v1/health").catch(() => ({ version: "" }))).version;
  });

  const PAIRS: [string, string, number][] = [["text", "bg", 4.5], ["text", "surface1", 4.5], ["text", "surface2", 4.5], ["textMuted", "bg", 3], ["accentContrast", "accent", 4.5]];
  const warnings = $derived(draft ? PAIRS.map(([a, b, min]) => ({ a, b, min, r: contrast(draft!.colors[a], draft!.colors[b]) })).filter((w) => w.r < w.min) : []);

  async function setTheme(id: string) {
    try { await put("/v1/themes/active", { id }); } catch (e) { fail(e); }
  }
  function freeId(base: string) {
    let id = base, n = 2;
    while (app.themes.some((x) => x.id === id)) id = `${base}-${n++}`;
    return id;
  }
  async function duplicate() {
    if (!active) return;
    const copy = { ...structuredClone($state.snapshot(active)), id: freeId(active.id + "-custom"), name: active.name + " (mine)", builtIn: false, version: 1 };
    try {
      await post("/v1/themes", copy);
      await setTheme(copy.id);
    } catch (e) { fail(e); }
  }
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  function edit(token: string, value: string) {
    if (!draft) return;
    draft.colors[token] = value;
    applyTheme($state.snapshot(draft) as Theme); // live preview
    clearTimeout(saveTimer);
    saveTimer = setTimeout(saveDraft, 400);
  }
  async function saveDraft() {
    if (!draft) return;
    try { await put(`/v1/themes/${draft.id}`, { ...$state.snapshot(draft), version: 1 }); } catch (e) { fail(e); }
  }
  async function removeTheme() {
    if (!draft || !confirm(t("rail.deleteConfirm", { name: draft.name }))) return;
    try { await del(`/v1/themes/${draft.id}`); await loadThemes(); } catch (e) { fail(e); }
  }
  async function importTheme() {
    const text = await pickFile();
    if (!text) return;
    try {
      const th = JSON.parse(text);
      th.id = freeId(th.id ?? "imported");
      th.version = 1;
      await post("/v1/themes", th);
      await setTheme(th.id);
    } catch (e) { fail(e); }
  }

  async function setting(p: any) {
    try { await patch("/v1/settings", p); } catch (e) { fail(e); }
  }
  async function autostart(on: boolean) {
    try { await post("/v1/settings/autostart", { enabled: on }); } catch (e) { fail(e); }
  }
  async function applyApi(lan: boolean) {
    try {
      await put("/v1/settings/api", { port: +port, lan: { enabled: lan } });
      toast(t("toast.saved"));
      setTimeout(discover, 800);
    } catch (e) { fail(e); }
  }
  async function rotate() {
    if (!confirm(t("set.rotateConfirm"))) return;
    try { await post("/v1/token/rotate"); await discover(); toast(t("toast.saved")); } catch (e) { fail(e); }
  }
  async function copyToken() {
    await navigator.clipboard.writeText(currentToken());
    toast(t("set.copied"));
  }
</script>

{#if app.settings}
  <div class="stack wrap">
    <section class="panel">
      <h2>{t("set.appearance")}</h2>
      <div class="themes">
        {#each app.themes as th (th.id)}
          <button class="swatch" class:on={th.id === themeId} onclick={() => setTheme(th.id)} style:background={th.colors.bg} style:color={th.colors.text}>
            <span class="chips">
              {#each ["surface2", "accent", "hypershift", "ledGlow"] as c}<i style:background={th.colors[c]}></i>{/each}
            </span>
            <span class="tname">{th.name}</span>
          </button>
        {/each}
      </div>
      <div class="row">
        <button onclick={duplicate}>{t("set.duplicateToEdit")}</button>
        <button onclick={importTheme}>{t("set.importTheme")}</button>
        {#if active}<button onclick={() => download(`${active.id}.json`, JSON.stringify(active, null, 2))}>{t("set.exportTheme")}</button>{/if}
      </div>
      {#if draft}
        <div class="editor">
          {#each TOKENS as tok}
            <label class="tok">
              <input type="color" value={draft.colors[tok]} oninput={(e) => edit(tok, e.currentTarget.value)} />
              <span>{tok}</span>
            </label>
          {/each}
          <label class="tok"><input type="range" min="0" max="20" value={draft.radius}
            oninput={(e) => { draft!.radius = +e.currentTarget.value; applyTheme($state.snapshot(draft) as Theme); clearTimeout(saveTimer); saveTimer = setTimeout(saveDraft, 400); }} />
            <span>{t("set.radius")}</span></label>
        </div>
        {#each warnings as w}<p class="warn">{t("set.contrastWarn", { pair: `${w.a} / ${w.b}`, ratio: w.r.toFixed(1), min: w.min })}</p>{/each}
        <button class="danger ghost" onclick={removeTheme}>{t("set.deleteTheme")}</button>
      {:else}
        <p class="muted small">{t("set.builtInNote")}</p>
      {/if}
    </section>

    <section class="panel">
      <h2>{t("set.general")}</h2>
      <div class="field">
        <span class="label">{t("set.startWithWindows")}</span>
        <label><input type="checkbox" checked={app.settings.startWithWindows} onchange={(e) => autostart(e.currentTarget.checked)} />
          <span class="muted small">{t("set.startWithWindowsHint")}</span></label>
      </div>
      <div class="field">
        <span class="label">{t("set.fallback")}</span>
        <select value={app.settings.fallbackProfile ?? ""} onchange={(e) => setting({ fallbackProfile: e.currentTarget.value || null })}>
          <option value="">{t("set.fallbackNone")}</option>
          {#each app.profiles as p}<option value={p.id}>{p.name}</option>{/each}
        </select>
      </div>
      <div class="field">
        <span class="label">{t("set.stats")}</span>
        <input type="checkbox" checked={app.settings.stats.enabled} onchange={(e) => setting({ stats: { enabled: e.currentTarget.checked } })} />
      </div>
      <div class="field">
        <span class="label">{t("set.statsPerApp")}</span>
        <input type="checkbox" checked={app.settings.stats.perApp} onchange={(e) => setting({ stats: { perApp: e.currentTarget.checked } })} />
      </div>
      <div class="field">
        <span class="label">{t("set.updates")}</span>
        <input type="checkbox" checked={app.settings.updates.checkDaily} onchange={(e) => setting({ updates: { checkDaily: e.currentTarget.checked } })} />
      </div>
    </section>

    <section class="panel">
      <h2>{t("set.api")}</h2>
      <p class="muted small">{t("set.apiHint")} <span class="num">{currentBase()}</span></p>
      <div class="field">
        <span class="label">{t("set.port")}</span>
        <div class="row">
          <input type="number" class="short" min="1024" max="65535" bind:value={port} />
          <button disabled={+port === app.settings.api.port} onclick={() => applyApi(app.settings.api.lan.enabled)}>{t("set.applyPort")}</button>
        </div>
      </div>
      <div class="field">
        <span class="label">{t("set.lan")}</span>
        <label><input type="checkbox" checked={app.settings.api.lan.enabled} onchange={(e) => applyApi(e.currentTarget.checked)} />
          <span class="muted small">{t("set.lanHint")}</span></label>
      </div>
      <div class="field">
        <span class="label">{t("set.token")}</span>
        <div class="row">
          <code class="token">{showToken ? currentToken() : "•".repeat(24)}</code>
          <button class="ghost" onclick={() => (showToken = !showToken)}>{showToken ? t("set.hide") : t("set.show")}</button>
          <button class="ghost" onclick={copyToken}>{t("set.copy")}</button>
          <button class="ghost" onclick={rotate}>{t("set.rotate")}</button>
        </div>
      </div>
      <div class="field">
        <span class="label">{t("set.docs")}</span>
        <button class="ghost link" onclick={() => openPath(currentBase() + "/docs")}>{currentBase()}/docs</button>
      </div>
    </section>

    <section class="panel">
      <h2>{t("set.about")}</h2>
      <div class="field"><span class="label">{t("set.data")}</span>
        <div class="row"><span class="small">{folder}</span>{#if folder}<button class="ghost" onclick={() => openPath(folder)}>{t("set.openFolder")}</button>{/if}</div></div>
      <p class="muted small">{t("set.version", { v: version })} · {t("set.license")}</p>
    </section>
  </div>
{/if}

<style>
  .wrap { max-width: 860px; }
  .small { font-size: 13px; }
  .short { width: 110px; }
  .themes { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; margin: 14px 0; }
  .swatch { display: flex; flex-direction: column; align-items: flex-start; gap: 18px; padding: 12px; border-radius: var(--r-sm); border: 1px solid var(--border); text-align: left; }
  .swatch.on { outline: 2px solid var(--accent); outline-offset: 2px; }
  .chips { display: flex; gap: 4px; }
  .chips i { width: 16px; height: 16px; border-radius: 50%; border: 1px solid rgb(127 127 127 / .3); }
  .tname { font-size: 13px; font-weight: 600; }
  .editor { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 6px 16px; margin: 16px 0 8px; }
  .tok { font-size: 13px; }
  .tok input[type=color] { width: 28px; height: 28px; padding: 0; border: 1px solid var(--border); border-radius: 6px; background: none; }
  .tok input[type=range] { width: 80px; }
  .warn { color: var(--warning); font-size: 13px; }
  .token { font-size: 12px; background: var(--bg); border: 1px solid var(--border); border-radius: var(--r-sm); padding: 6px 10px; max-width: 360px; overflow: hidden; text-overflow: ellipsis; }
  .link { color: var(--accent); padding-left: 0; }
</style>
