// Tiny typed client for the engine's local API (the same API every other app uses).
import { invoke } from "@tauri-apps/api/core";

export class ApiError extends Error {
  constructor(public status: number, public code: string, message: string) {
    super(message);
  }
}

let base = "";
let token = "";

export const inTauri = "__TAURI_INTERNALS__" in window;

/** Finds the API (port + token). In a plain browser (development) they come from the URL. */
export async function discover(): Promise<void> {
  if (inTauri) {
    const c = await invoke<{ base: string; token: string }>("connection");
    base = c.base;
    token = c.token;
  } else {
    const q = new URLSearchParams(location.search);
    base = q.get("base") ?? "http://127.0.0.1:29821";
    token = q.get("token") ?? "";
  }
}

export async function api<T = any>(method: string, path: string, body?: unknown): Promise<T> {
  let res: Response;
  try {
    res = await fetch(base + path, {
      method,
      headers: { Authorization: `Bearer ${token}`, ...(body !== undefined ? { "Content-Type": "application/json" } : {}) },
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
  } catch {
    throw new ApiError(0, "ENGINE_UNREACHABLE", "The engine isn't running.");
  }
  const text = await res.text();
  const data = text ? (() => { try { return JSON.parse(text); } catch { return text; } })() : null;
  if (!res.ok) {
    throw new ApiError(res.status, data?.error?.code ?? "HTTP", data?.error?.message ?? res.statusText);
  }
  return data as T;
}

export const get = <T = any>(p: string) => api<T>("GET", p);
export const post = <T = any>(p: string, b?: unknown) => api<T>("POST", p, b);
export const put = <T = any>(p: string, b: unknown) => api<T>("PUT", p, b);
export const patch = <T = any>(p: string, b: unknown) => api<T>("PATCH", p, b);
export const del = <T = any>(p: string) => api<T>("DELETE", p);

/** Raw text download (CSV export). */
export async function getText(path: string): Promise<string> {
  const res = await fetch(base + path, { headers: { Authorization: `Bearer ${token}` } });
  if (!res.ok) throw new ApiError(res.status, "HTTP", res.statusText);
  return res.text();
}

let filters: string[] = [];
let liveWs: WebSocket | null = null;

/** Which events the stream delivers (`[]` = all except opt-in ones such as `button.pressed`).
 *  Kept across reconnects. */
export function setEventFilters(next: string[]) {
  filters = next;
  if (liveWs?.readyState === WebSocket.OPEN) liveWs.send(JSON.stringify({ subscribe: filters }));
}

/** Live events. Reconnects with backoff; `onState(false)` when the engine goes away. */
export function events(onEvent: (e: any) => void, onState: (up: boolean) => void): () => void {
  let ws: WebSocket | null = null;
  let stopped = false;
  let delay = 500;
  const open = async () => {
    if (stopped) return;
    if (inTauri) await discover().catch(() => {});
    ws = new WebSocket(`${base.replace("http", "ws")}/v1/events?token=${encodeURIComponent(token)}`);
    liveWs = ws;
    ws.onopen = () => {
      delay = 500;
      if (filters.length) ws?.send(JSON.stringify({ subscribe: filters }));
      onState(true);
    };
    ws.onmessage = (m) => { try { onEvent(JSON.parse(m.data)); } catch { /* ignore */ } };
    ws.onclose = () => {
      onState(false);
      if (!stopped) setTimeout(open, (delay = Math.min(delay * 2, 5000)));
    };
  };
  open();
  return () => { stopped = true; ws?.close(); };
}

export async function startEngine(): Promise<string> {
  if (!inTauri) throw new Error("Start the engine with scripts/dev-engine.ps1 in development.");
  return invoke<string>("start_engine");
}

export async function dataFolder(): Promise<string> {
  return inTauri ? invoke<string>("data_folder") : "";
}

export async function openPath(target: string): Promise<void> {
  if (inTauri) await invoke("open_path", { target });
  else window.open(target, "_blank");
}

/** Saves text as a file through the browser's download mechanism. */
export function download(name: string, text: string, type = "application/json") {
  const url = URL.createObjectURL(new Blob([text], { type }));
  const a = Object.assign(document.createElement("a"), { href: url, download: name });
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** Lets the user pick a file and returns its text. */
export function pickFile(accept = ".json"): Promise<string | null> {
  return new Promise((resolve) => {
    const input = Object.assign(document.createElement("input"), { type: "file", accept });
    input.onchange = async () => resolve(input.files?.[0] ? await input.files[0].text() : null);
    input.click();
  });
}

export const currentToken = () => token;
export const currentBase = () => base;
