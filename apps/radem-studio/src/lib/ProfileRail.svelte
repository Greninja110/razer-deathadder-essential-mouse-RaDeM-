<script lang="ts">
  import { t } from "./i18n";
  import { app, fail, toast } from "./state.svelte";
  import { del, download, pickFile, post, put } from "./api";

  let menu = $state<string | null>(null);

  const slug = (name: string) =>
    name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 40) || "profile";
  function freeId(base: string) {
    let id = base, n = 2;
    while (app.profiles.some((p) => p.id === id)) id = `${base}-${n++}`;
    return id;
  }

  async function create() {
    const name = prompt(t("rail.namePrompt"), "New profile");
    if (!name) return;
    try {
      const p = await post("/v1/profiles", { id: freeId(slug(name)), name });
      app.selected = p.id;
    } catch (e) { fail(e); }
  }
  async function use(id: string) {
    try { await post(`/v1/profiles/${id}/activate`); } catch (e) { fail(e); }
  }
  async function rename(p: any) {
    menu = null;
    const name = prompt(t("rail.namePrompt"), p.name);
    if (!name || name === p.name) return;
    try { await put(`/v1/profiles/${p.id}`, { ...p, name }); } catch (e) { fail(e); }
  }
  async function duplicate(p: any) {
    menu = null;
    try {
      const c = await post(`/v1/profiles/${p.id}/duplicate`, { id: freeId(p.id + "-copy"), name: p.name + " copy" });
      app.selected = c.id;
    } catch (e) { fail(e); }
  }
  function exportOne(p: any) {
    menu = null;
    download(`${p.id}.json`, JSON.stringify(p, null, 2));
  }
  async function importOne() {
    const text = await pickFile();
    if (!text) return;
    try {
      const p = JSON.parse(text);
      if (app.profiles.some((x) => x.id === p.id)) p.id = freeId(p.id);
      const r = await post("/v1/profiles/import", p);
      app.selected = r.id;
      toast(t("toast.saved"));
    } catch (e) { fail(e); }
  }
  async function remove(p: any) {
    menu = null;
    if (!confirm(t("rail.deleteConfirm", { name: p.name }))) return;
    try { await del(`/v1/profiles/${p.id}`); } catch (e) { fail(e); }
  }
</script>

<svelte:window onclick={() => (menu = null)} />

<nav class="rail">
  <h2 class="title">{t("rail.profiles")}</h2>
  <ul>
    {#each app.profiles as p (p.id)}
      {@const active = app.status?.activeProfile === p.id}
      {@const auto = active && app.status?.manualProfile !== p.id}
      <li class:sel={app.selected === p.id}>
        <button class="item" onclick={() => (app.selected = p.id)} aria-current={app.selected === p.id}>
          <span class="dot" class:on={active} aria-hidden="true"></span>
          <span class="name">{p.name}</span>
          {#if auto}<span class="auto" title={t("rail.auto", { exe: app.status?.foreground ?? "" })}>auto</span>{/if}
        </button>
        <button class="more ghost" aria-label="Profile actions" onclick={(e) => { e.stopPropagation(); menu = menu === p.id ? null : p.id; }}>⋯</button>
        {#if menu === p.id}
          <div class="menu" role="menu">
            {#if !active}<button role="menuitem" onclick={() => use(p.id)}>{t("rail.use")}</button>{/if}
            <button role="menuitem" onclick={() => rename(p)}>{t("rail.rename")}</button>
            <button role="menuitem" onclick={() => duplicate(p)}>{t("rail.duplicate")}</button>
            <button role="menuitem" onclick={() => exportOne(p)}>{t("rail.export")}</button>
            <button role="menuitem" class="danger" disabled={app.profiles.length < 2} onclick={() => remove(p)}>{t("rail.delete")}</button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  <div class="foot">
    <button class="ghost" onclick={create}>+ {t("rail.new")}</button>
    <button class="ghost" onclick={importOne}>{t("rail.import")}</button>
  </div>
</nav>

<style>
  .rail { display: flex; flex-direction: column; height: 100%; padding: 18px 10px 12px; background: var(--surface1); border-right: 1px solid var(--border); }
  .title { font-size: 13px; color: var(--text-muted); font-weight: 600; padding: 0 10px 10px; }
  ul { list-style: none; margin: 0; padding: 0; flex: 1; overflow: auto; }
  li { position: relative; display: flex; align-items: center; border-radius: var(--r-sm); }
  li.sel { background: var(--surface2); }
  li.sel::before { content: ""; position: absolute; left: 0; top: 8px; bottom: 8px; width: 3px; border-radius: 3px; background: var(--accent); }
  .item { flex: 1; display: flex; align-items: center; gap: 10px; border: 0; background: transparent; padding: 9px 10px; text-align: left; min-width: 0; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dot { width: 8px; height: 8px; border-radius: 50%; border: 1.5px solid var(--text-muted); flex: none; }
  .dot.on { background: var(--led-glow); border-color: var(--led-glow); box-shadow: 0 0 8px var(--led-glow); }
  .auto { font-size: 11px; color: var(--accent); margin-left: auto; }
  .more { padding: 2px 8px; opacity: 0; }
  li:hover .more, li.sel .more, .more:focus-visible { opacity: 1; }
  .menu { position: absolute; right: 4px; top: 36px; z-index: 10; display: flex; flex-direction: column; min-width: 150px;
    background: var(--surface2); border: 1px solid var(--border); border-radius: var(--r-sm); padding: 4px; box-shadow: 0 12px 30px rgb(0 0 0 / .35); }
  .menu button { border: 0; background: transparent; text-align: left; padding: 7px 10px; }
  .menu button:hover:not(:disabled) { background: var(--surface1); }
  .foot { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; padding-top: 8px; border-top: 1px solid var(--border); }
  .foot button { color: var(--text-muted); }
</style>
