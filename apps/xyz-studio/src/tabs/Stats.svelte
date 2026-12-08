<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { app, fail, toast } from "../lib/state.svelte";
  import { del, download, get, getText } from "../lib/api";

  const tz = -new Date().getTimezoneOffset();
  let summary = $state<any>(null);
  let days = $state<{ day: string; clicks: number }[]>([]);
  let buttons = $state<{ key: string; value: number }[]>([]);
  let appsRows = $state<{ key: string; value: number }[]>([]);
  let profiles = $state<{ key: string; value: number }[]>([]);
  let range = $state(30);

  async function load() {
    try {
      const from = Date.now() - range * 86400000;
      summary = await get(`/v1/stats/summary?tz=${tz}`);
      const byDay: any[] = await get(`/v1/stats?groupBy=day&tz=${tz}&from=${from}`);
      const map = new Map<string, number>();
      for (const r of byDay) if (r.metric === "click") map.set(r.group, (map.get(r.group) ?? 0) + r.value);
      const out: { day: string; clicks: number }[] = [];
      for (let i = range - 1; i >= 0; i--) {
        const d = new Date(Date.now() - i * 86400000);
        const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
        out.push({ day: key, clicks: map.get(key) ?? 0 });
      }
      days = out;
      const sum = (rows: any[], metric: string, keyOf: (r: any) => string) => {
        const m = new Map<string, number>();
        for (const r of rows) if (r.metric === metric) m.set(keyOf(r), (m.get(keyOf(r)) ?? 0) + r.value);
        return [...m].map(([key, value]) => ({ key, value })).sort((a, b) => b.value - a.value);
      };
      buttons = sum(await get(`/v1/stats?groupBy=button&from=${from}`), "click", (r) => r.group);
      appsRows = sum(await get(`/v1/stats?groupBy=app&from=${from}`), "click", (r) => r.group || "—").slice(0, 8);
      profiles = sum(await get(`/v1/stats?groupBy=profile&from=${from}`), "profileSecs", (r) => r.group);
    } catch (e) { fail(e); }
  }
  onMount(load);

  const maxDay = $derived(Math.max(1, ...days.map((d) => d.clicks)));
  const fmt = (n: number) => Math.round(n).toLocaleString();
  const hours = (mins: number) => (mins >= 60 ? `${(mins / 60).toFixed(1)} h` : `${Math.round(mins)} min`);
  const pname = (id: string) => app.profiles.find((p) => p.id === id)?.name ?? id;

  async function exportAs(format: "csv" | "json") {
    try {
      if (format === "csv") download("stats.csv", await getText("/v1/stats/export?format=csv"), "text/csv");
      else download("stats.json", JSON.stringify(await get("/v1/stats/export?format=json"), null, 2));
    } catch (e) { fail(e); }
  }
  async function wipe() {
    if (!confirm(t("stats.deleteConfirm"))) return;
    try { await del("/v1/stats?confirm=true"); toast(t("toast.saved")); load(); } catch (e) { fail(e); }
  }
</script>

<div class="stack wrap">
  {#if app.settings && !app.settings.stats?.enabled}<div class="panel muted">{t("stats.off")}</div>{/if}
  {#if summary}
    <div class="totals">
      {#each [["today", "stats.today"], ["week", "stats.week"], ["allTime", "stats.allTime"]] as [k, label]}
        {@const s = summary[k]}
        {@const live = k === "today" && app.live}
        <section>
          <h3 class="muted">{t(label)}</h3>
          <p class="big num">{fmt(live ? Math.max(s.clicks, app.live!.clicksToday) : s.clicks)}</p>
          <p class="muted">{t("stats.clicks")}</p>
          <dl>
            <dt class="num">{(live ? Math.max(s.distanceM, app.live!.distanceTodayM) : s.distanceM).toFixed(1)}</dt><dd>{t("stats.distance")}</dd>
            <dt class="num">{hours(s.activeMinutes)}</dt><dd>{t("stats.active")}</dd>
            <dt class="num">{fmt(s.wheelSteps)}</dt><dd>{t("stats.wheel")}</dd>
            <dt class="num">{fmt(s.peakCps)}</dt><dd>{t("stats.peak")}</dd>
          </dl>
        </section>
      {/each}
    </div>
  {/if}

  <div class="panel">
    <div class="row between">
      <h2>{t("stats.perDay")}</h2>
      <div class="seg">
        {#each [7, 30, 365] as r}<button class:on={range === r} onclick={() => { range = r; load(); }}>{t(`stats.range.${r}`)}</button>{/each}
      </div>
    </div>
    {#if days.some((d) => d.clicks > 0)}
      <svg class="chart" viewBox="0 0 {days.length * 10} 120" preserveAspectRatio="none" role="img" aria-label={t("stats.perDay")}>
        {#each days as d, i}
          <rect x={i * 10 + 1.5} y={120 - (d.clicks / maxDay) * 116} width="7" height={(d.clicks / maxDay) * 116} rx="1.5">
            <title>{d.day}: {fmt(d.clicks)}</title>
          </rect>
        {/each}
      </svg>
      <div class="row between muted axis"><span>{days[0]?.day}</span><span>{days[days.length - 1]?.day}</span></div>
    {:else}
      <p class="muted empty">{t("stats.empty")}</p>
    {/if}
  </div>

  <div class="cols">
    {#each [["stats.byButton", buttons, (k: string) => t(`button.${k}`), fmt], ["stats.byApp", appsRows, (k: string) => k, fmt], ["stats.byProfile", profiles, pname, (v: number) => hours(v / 60)]] as [label, rows, name, val]}
      {@const list = rows as { key: string; value: number }[]}
      {@const top = Math.max(1, ...list.map((r) => r.value))}
      <div class="panel">
        <h2>{t(label as string)}</h2>
        {#if !list.length}<p class="muted empty">—</p>{/if}
        <ul class="bars">
          {#each list as r}
            <li><span class="k">{(name as (k: string) => string)(r.key)}</span><span class="v num">{(val as (v: number) => string)(r.value)}</span>
              <span class="bar" style:width="{(r.value / top) * 100}%"></span></li>
          {/each}
        </ul>
      </div>
    {/each}
  </div>

  <div class="row">
    <button onclick={() => exportAs("csv")}>{t("stats.export")} CSV</button>
    <button onclick={() => exportAs("json")}>{t("stats.export")} JSON</button>
    <button class="danger ghost" onclick={wipe}>{t("stats.deleteAll")}</button>
  </div>
</div>

<style>
  .wrap { max-width: 1100px; }
  .between { justify-content: space-between; }
  .totals { display: grid; grid-template-columns: repeat(3, 1fr); gap: 32px; padding: 4px 0 12px; }
  .totals h3 { font-weight: 500; }
  .big { font-size: 64px; line-height: 1; font-weight: 600; letter-spacing: -0.02em; margin-top: 6px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 2px 10px; margin: 14px 0 0; font-size: 13px; }
  dt { text-align: right; font-size: 15px; }
  dd { margin: 0; color: var(--text-muted); align-self: center; }
  .chart { width: 100%; height: 160px; margin-top: 16px; display: block; }
  .chart rect { fill: var(--accent); opacity: .85; }
  .chart rect:hover { opacity: 1; }
  .axis { font-size: 12px; margin-top: 6px; }
  .empty { padding: 20px 0; }
  .cols { display: grid; grid-template-columns: repeat(3, 1fr); gap: 16px; }
  .bars { list-style: none; margin: 12px 0 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .bars li { display: grid; grid-template-columns: 1fr auto; position: relative; padding-bottom: 6px; font-size: 13px; }
  .bars .k { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bars .bar { position: absolute; left: 0; bottom: 0; height: 3px; border-radius: 2px; background: var(--accent); opacity: .7; }
  @media (max-width: 1000px) { .totals, .cols { grid-template-columns: 1fr; } }
</style>
