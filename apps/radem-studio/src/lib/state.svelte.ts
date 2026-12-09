// The one shared state of Studio, kept in sync with the engine through the event stream.
import { ApiError, discover, events, get, inTauri, put } from "./api";
import { applyTheme, type Theme } from "./theme";
import { t } from "./i18n";

export type Profile = any;
export type Status = {
  connected: boolean; device: string | null; activeProfile: string; manualProfile: string;
  dpi: [number, number]; stage: number; pollingRate: number; foreground: string | null;
  inputGuard: boolean; lightsAutoOff: boolean;
};

export const app = $state({
  phase: "connecting" as "connecting" | "down" | "ready",
  status: null as Status | null,
  profiles: [] as Profile[],
  selected: "" as string,
  settings: null as any,
  device: null as any,
  macros: [] as any[],
  themes: [] as Theme[],
  input: { paused: false, guard: false, recording: false, runningMacros: [] as string[] },
  problems: [] as string[],
  live: null as null | { distanceTodayM: number; clicksToday: number },
  recordSteps: [] as any[],
  toast: null as null | { text: string; undo?: () => Promise<void>; error?: boolean },
  update: null as null | { available: boolean; latest: string | null; url: string | null },
  name: "",
  welcome: false,
  /** Physical buttons currently held (live, only while the Buttons tab listens). */
  pressed: {} as Record<string, boolean>,
});

const releaseTimers: Record<string, ReturnType<typeof setTimeout>> = {};
function onPress(button: string, down: boolean) {
  clearTimeout(releaseTimers[button]);
  if (down) app.pressed[button] = true;
  // Keep the highlight a moment so quick clicks and wheel notches are visible.
  else releaseTimers[button] = setTimeout(() => delete app.pressed[button], 180);
}

const WELCOMED = "welcomed";
export function dismissWelcome() {
  localStorage.setItem(WELCOMED, "1");
  app.welcome = false;
}

export const selectedProfile = () => app.profiles.find((p) => p.id === app.selected) ?? null;

let toastTimer: ReturnType<typeof setTimeout> | undefined;
export function toast(text: string, undo?: () => Promise<void>, error = false) {
  app.toast = { text, undo, error };
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (app.toast = null), undo ? 6000 : 3500);
}

export function fail(e: unknown) {
  const msg = e instanceof ApiError ? e.message : String(e);
  toast(msg, undefined, true);
}

async function loadProfiles() {
  app.profiles = await get("/v1/profiles");
  if (!app.profiles.some((p) => p.id === app.selected)) {
    app.selected = app.status?.manualProfile ?? app.profiles[0]?.id ?? "";
  }
}
async function loadStatus() { app.status = await get("/v1/status"); }
async function loadSettings() { app.settings = await get("/v1/settings"); }
async function loadMacros() { app.macros = await get("/v1/macros"); }
async function loadInput() { try { app.input = await get("/v1/input"); } catch { /* engine without input */ } }
export async function loadThemes() {
  app.themes = await get("/v1/themes");
  const active = app.themes.find((x) => x.id === app.settings?.activeTheme) ?? app.themes[0];
  if (active) applyTheme(active);
}

export async function loadAll() {
  await loadStatus();
  await Promise.all([loadProfiles(), loadSettings(), loadMacros(), loadInput(), get("/v1/device").then((d) => (app.device = d))]);
  await loadThemes();
  get("/v1/update").then((u) => (app.update = u)).catch(() => {});
  get("/v1/health").then((h) => (app.name = h.name)).catch(() => {});
  // In a plain browser (development), only show it when asked for with ?welcome.
  app.welcome = !localStorage.getItem(WELCOMED) && (inTauri || location.search.includes("welcome"));
}

/** Saves a profile, offering Undo with the previous version. */
export async function saveProfile(next: Profile, label = t("toast.saved")) {
  const prev = app.profiles.find((p) => p.id === next.id);
  const saved = await put(`/v1/profiles/${next.id}`, next);
  app.profiles = app.profiles.map((p) => (p.id === saved.id ? saved : p));
  if (prev) {
    const before = structuredClone($state.snapshot(prev));
    toast(label, async () => {
      const r = await put(`/v1/profiles/${before.id}`, before);
      app.profiles = app.profiles.map((p) => (p.id === r.id ? r : p));
      toast(t("toast.undone"));
    });
  }
}

let stop: (() => void) | null = null;

export async function connect() {
  app.phase = "connecting";
  try {
    await discover();
    await loadAll();
    app.phase = "ready";
  } catch {
    app.phase = "down";
  }
  stop?.();
  stop = events(onEvent, (up) => {
    if (up && app.phase !== "ready") connect();
    if (!up) app.phase = "down";
  });
}

function onEvent(e: any) {
  const ty: string = e.type ?? "";
  if (ty === "hello") { app.status = e.status; return; }
  if (ty === "button.pressed") { onPress(e.button, e.down); return; }
  if (ty === "stats.tick") { app.live = e; return; }
  if (ty === "update.available") { app.update = { available: true, latest: e.version, url: e.url }; return; }
  if (ty === "macro.recordStep") { app.recordSteps = [...app.recordSteps, e.step]; return; }
  if (ty.startsWith("macro.") || ty.startsWith("remap.")) { loadInput(); if (ty === "macro.changed") loadMacros(); return; }
  if (ty === "config.invalid") { app.problems = e.problems ?? []; return; }
  if (ty === "config.reloaded") { app.problems = []; loadAll(); return; }
  if (ty === "theme.changed") { loadThemes(); return; }
  if (ty.startsWith("settings.")) { loadSettings().then(loadThemes); return; }
  if (ty.startsWith("profile.")) { loadProfiles(); }
  if (ty.startsWith("device.")) { get("/v1/device").then((d) => (app.device = d)); }
  loadStatus();
  if (ty.startsWith("inputGuard")) loadInput();
  if (ty === "error" && e.message) toast(e.message, undefined, true);
}
