import en from "../../../../locales/en.json";

const strings: Record<string, string> = en;

/** Looks up a user-facing string; `{name}` placeholders are filled from `vars`. */
export function t(key: string, vars: Record<string, string | number> = {}): string {
  const s = strings[key];
  if (s === undefined) {
    console.warn("missing string", key);
    return key;
  }
  return s.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? ""));
}
