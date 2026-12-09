<script lang="ts">
  // An original top-down drawing of a right-handed ergonomic mouse. Buttons are hotspots.
  // The body is porcelain white on purpose: it's a drawing of *this* user's white mouse.
  import { t } from "./i18n";
  import type { ButtonId } from "./actions";

  let {
    selected = null as ButtonId | null,
    bound = [] as string[],
    pressed = [] as string[],
    layer = "standard" as "standard" | "hypershift",
    interactive = true,
    glow = { brightness: 100, effect: "static" } as { brightness: number; effect: string },
    onselect = (_b: ButtonId) => {},
  } = $props();

  const glowOpacity = $derived(glow.effect === "off" ? 0 : 0.15 + (glow.brightness / 100) * 0.85);

  function cls(b: ButtonId) {
    return ["hot", selected === b && "sel", bound.includes(b) && "bound", pressed.includes(b) && "down"].filter(Boolean).join(" ");
  }
  function key(e: KeyboardEvent, b: ButtonId) {
    if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onselect(b); }
  }
</script>

<svg viewBox="0 0 310 490" class:hyper={layer === "hypershift"} class:interactive role="group" aria-label="Mouse">
  <defs>
    <linearGradient id="shell" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#fbfcfd" />
      <stop offset="0.55" stop-color="#e9edf2" />
      <stop offset="1" stop-color="#cfd5dd" />
    </linearGradient>
    <radialGradient id="glow">
      <stop offset="0" stop-color="var(--led-glow)" stop-opacity="1" />
      <stop offset="0.35" stop-color="var(--led-glow)" stop-opacity="0.55" />
      <stop offset="1" stop-color="var(--led-glow)" stop-opacity="0" />
    </radialGradient>
    <filter id="soft" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx="0" dy="14" stdDeviation="16" flood-color="#000" flood-opacity="0.35" />
    </filter>
  </defs>

  <!-- body -->
  <path filter="url(#soft)" fill="url(#shell)" stroke="#aab3bf" stroke-width="1.2"
    d="M155 22 C100 22 66 60 62 130 C59 185 52 230 56 280 C60 320 74 350 70 385 C66 432 104 470 164 470 C229 470 262 427 260 362 C258 292 266 212 252 130 C242 62 210 22 155 22 Z" />

  <!-- logo light (shared with the wheel on this mouse) -->
  <g class="led" class:breathing={glow.effect === "breathing"} style:opacity={glowOpacity}>
    <circle cx="160" cy="360" r="70" fill="url(#glow)" />
    <circle cx="160" cy="360" r="13" fill="var(--led-glow)" />
  </g>
  <circle cx="160" cy="360" r="13" fill="none" stroke="#9aa4b1" stroke-width="1" />

  <!-- left / right buttons -->
  <path class={cls("left")} role="button" tabindex={interactive ? 0 : -1} aria-label={t("button.left")}
    onclick={() => interactive && onselect("left")} onkeydown={(e) => key(e, "left")}
    d="M151 25 C101 25 68 61 64 130 C62 150 61 165 61 177 Q104 188 151 183 Z"><title>{t("button.left")}</title></path>
  <path class={cls("right")} role="button" tabindex={interactive ? 0 : -1} aria-label={t("button.right")}
    onclick={() => interactive && onselect("right")} onkeydown={(e) => key(e, "right")}
    d="M159 25 L159 183 Q206 188 255 177 C255 160 253 146 250 130 C241 63 209 25 159 25 Z"><title>{t("button.right")}</title></path>

  <!-- wheel -->
  <g class="wheel-led" style:opacity={glowOpacity * 0.9}>
    <rect x="137" y="62" width="36" height="78" rx="18" fill="url(#glow)" />
  </g>
  <rect class={cls("middle")} role="button" tabindex={interactive ? 0 : -1} aria-label={t("button.middle")}
    onclick={() => interactive && onselect("middle")} onkeydown={(e) => key(e, "middle")}
    x="144" y="72" width="22" height="58" rx="11"><title>{t("button.middle")}</title></rect>
  <path class={cls("wheelUp")} role="button" tabindex={interactive ? 0 : -1} aria-label={t("button.wheelUp")}
    onclick={() => interactive && onselect("wheelUp")} onkeydown={(e) => key(e, "wheelUp")}
    d="M146 62 L155 50 L164 62 Z"><title>{t("button.wheelUp")}</title></path>
  <path class={cls("wheelDown")} role="button" tabindex={interactive ? 0 : -1} aria-label={t("button.wheelDown")}
    onclick={() => interactive && onselect("wheelDown")} onkeydown={(e) => key(e, "wheelDown")}
    d="M146 140 L155 152 L164 140 Z"><title>{t("button.wheelDown")}</title></path>

  <!-- side buttons (thumb side) -->
  <rect class={cls("forward")} role="button" tabindex={interactive ? 0 : -1} aria-label={t("button.forward")}
    onclick={() => interactive && onselect("forward")} onkeydown={(e) => key(e, "forward")}
    x="47" y="196" width="16" height="48" rx="8" transform="rotate(-3 55 220)"><title>{t("button.forward")}</title></rect>
  <rect class={cls("back")} role="button" tabindex={interactive ? 0 : -1} aria-label={t("button.back")}
    onclick={() => interactive && onselect("back")} onkeydown={(e) => key(e, "back")}
    x="48" y="252" width="16" height="48" rx="8" transform="rotate(2 56 276)"><title>{t("button.back")}</title></rect>
</svg>

<style>
  svg { width: 100%; max-height: 100%; display: block; overflow: visible; }
  .hot { fill: transparent; stroke: #aab3bf; stroke-width: 1.2; transition: fill .15s; }
  rect.hot { fill: #dfe4ea; }
  .interactive .hot { cursor: pointer; }
  .interactive .hot:hover { fill: color-mix(in srgb, var(--accent) 22%, transparent); }
  .hot.bound { fill: color-mix(in srgb, var(--accent) 14%, transparent); }
  .hyper .hot.bound { fill: color-mix(in srgb, var(--hypershift) 20%, transparent); }
  .hot.sel { fill: color-mix(in srgb, var(--accent) 38%, transparent); stroke: var(--accent); stroke-width: 2.5; }
  .hyper .hot.sel { fill: color-mix(in srgb, var(--hypershift) 40%, transparent); stroke: var(--hypershift); }
  /* Physically pressed right now: solid colour and a halo, so it stands out even on a
     button that is already selected (pale fill). */
  .hot.down, .hot.sel.down { fill: var(--accent); stroke: var(--text); stroke-width: 2;
    filter: drop-shadow(0 0 6px var(--accent)) drop-shadow(0 0 14px var(--accent)); transition: none; }
  .hyper .hot.down, .hyper .hot.sel.down { fill: var(--hypershift); stroke: var(--text);
    filter: drop-shadow(0 0 6px var(--hypershift)) drop-shadow(0 0 14px var(--hypershift)); }
  .hot:focus-visible { outline: none; stroke: var(--accent); stroke-width: 3; }
  .led, .wheel-led { transition: opacity .4s; pointer-events: none; }
  .breathing { animation: breathe 3.2s ease-in-out infinite; }
  @keyframes breathe { 0%, 100% { opacity: .08; } 50% { opacity: 1; } }
</style>
