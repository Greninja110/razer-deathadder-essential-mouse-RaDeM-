<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { app, fail } from "../lib/state.svelte";
  import { del, get, post, put } from "../lib/api";

  let running = $state<string[]>([]);
  let newExe = $state("");
  let newProfile = $state("");
  let ac = $state<any>(null);
  let newGame = $state("");

  const links = $derived<any[]>(app.settings?.appLinks ?? []);

  async function loadAc() { ac = await get("/v1/anticheat"); }
  onMount(() => {
    get("/v1/apps/running").then((r) => (running = r)).catch(() => {});
    loadAc().catch(fail);
    newProfile = app.profiles[0]?.id ?? "";
  });

  async function add() {
    let exe = newExe.trim();
    if (!exe) return;
    if (!exe.toLowerCase().endsWith(".exe")) exe += ".exe";
    try {
      await post("/v1/app-links", { exe, profile: newProfile, disableRemap: false });
      newExe = "";
    } catch (e) { fail(e); }
  }
  async function update(link: any, change: any) {
    try { await put(`/v1/app-links/${encodeURIComponent(link.exe)}`, { ...link, ...change }); } catch (e) { fail(e); }
  }
  async function remove(link: any) {
    try { await del(`/v1/app-links/${encodeURIComponent(link.exe)}`); } catch (e) { fail(e); }
  }
  async function saveAc(added: string[], removed: string[]) {
    try { await put("/v1/anticheat", { added, removed }); await loadAc(); } catch (e) { fail(e); }
  }
  function addGame() {
    let exe = newGame.trim();
    if (!exe) return;
    if (!exe.toLowerCase().endsWith(".exe")) exe += ".exe";
    saveAc([...ac.added, exe], ac.removed);
    newGame = "";
  }
</script>

<div class="stack wrap">
  <div class="panel">
    <h2>{t("apps.links")}</h2>
    <p class="muted small">{t("apps.linksHint")}</p>
    {#if links.length}
      <table>
        <thead><tr><th>{t("apps.exe")}</th><th>{t("apps.profile")}</th><th>{t("apps.disableRemap")}</th><th></th></tr></thead>
        <tbody>
          {#each links as l (l.exe)}
            <tr class:now={app.status?.foreground?.toLowerCase() === l.exe.toLowerCase()}>
              <td>{l.exe}</td>
              <td>
                <select value={l.profile} onchange={(e) => update(l, { profile: e.currentTarget.value })}>
                  {#each app.profiles as p}<option value={p.id}>{p.name}</option>{/each}
                </select>
              </td>
              <td><input type="checkbox" checked={l.disableRemap} onchange={(e) => update(l, { disableRemap: e.currentTarget.checked })} /></td>
              <td><button class="ghost" onclick={() => remove(l)} aria-label={t("common.remove")}>✕</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="muted empty">{t("apps.none")}</p>
    {/if}
    <div class="row add">
      <input list="running" placeholder={t("apps.pickRunning")} bind:value={newExe} />
      <datalist id="running">{#each running as r}<option value={r}></option>{/each}</datalist>
      <select bind:value={newProfile}>{#each app.profiles as p}<option value={p.id}>{p.name}</option>{/each}</select>
      <button class="primary" disabled={!newExe.trim()} onclick={add}>{t("apps.add")}</button>
    </div>
  </div>

  {#if ac}
    <div class="panel">
      <h2>{t("apps.anticheat")}</h2>
      <p class="muted small">{t("apps.anticheatHint")}</p>
      <ul class="games">
        {#each ac.builtin as g}
          {@const off = ac.removed.some((r: string) => r.toLowerCase() === g.exe.toLowerCase())}
          <li class:off>
            <span>{g.name}</span><span class="muted exe">{g.exe} · {g.system}</span>
            {#if off}
              <button class="ghost" onclick={() => saveAc(ac.added, ac.removed.filter((r: string) => r.toLowerCase() !== g.exe.toLowerCase()))}>{t("apps.restore")}</button>
            {:else}
              <button class="ghost" onclick={() => saveAc(ac.added, [...ac.removed, g.exe])}>{t("common.remove")}</button>
            {/if}
          </li>
        {/each}
        {#each ac.added as g}
          <li><span>{g}</span><span class="muted exe">{t("apps.custom")}</span>
            <button class="ghost" onclick={() => saveAc(ac.added.filter((x: string) => x !== g), ac.removed)}>{t("common.remove")}</button></li>
        {/each}
      </ul>
      <div class="row add">
        <input list="running" placeholder="game.exe" bind:value={newGame} />
        <button disabled={!newGame.trim()} onclick={addGame}>{t("apps.addGame")}</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .wrap { max-width: 860px; }
  .small { font-size: 13px; max-width: 70ch; }
  table { width: 100%; border-collapse: collapse; margin-top: 12px; }
  th { text-align: left; font-weight: 500; color: var(--text-muted); font-size: 13px; padding: 6px 8px; border-bottom: 1px solid var(--border); }
  td { padding: 6px 8px; border-bottom: 1px solid color-mix(in srgb, var(--border) 50%, transparent); }
  tr.now td:first-child { color: var(--accent); }
  .empty { padding: 14px 0; }
  .add { margin-top: 14px; }
  .add input { flex: 1; min-width: 200px; }
  .games { list-style: none; padding: 0; margin: 12px 0 0; columns: 2; column-gap: 24px; }
  .games li { display: flex; align-items: center; gap: 8px; padding: 4px 0; break-inside: avoid; }
  .games li span:first-child { flex: none; }
  .games .exe { font-size: 12px; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .games li.off span { text-decoration: line-through; opacity: .6; }
  .games button { padding: 2px 8px; font-size: 12px; color: var(--text-muted); }
</style>
