export type Theme = {
  id: string; name: string; mode: "dark" | "light"; builtIn?: boolean;
  colors: Record<string, string>; radius: number; font: { ui: string; mono: string };
};

export const TOKENS = [
  "bg", "surface1", "surface2", "border", "text", "textMuted", "accent", "accentContrast",
  "hypershift", "success", "warning", "danger", "ledGlow",
] as const;

const cssName = (t: string) => "--" + t.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());

export function applyTheme(t: Theme) {
  const s = document.documentElement.style;
  for (const k of TOKENS) if (t.colors[k]) s.setProperty(cssName(k), t.colors[k]);
  s.setProperty("--radius", `${t.radius ?? 10}px`);
  if (t.font?.ui) s.setProperty("--font-ui", t.font.ui);
  s.setProperty("color-scheme", t.mode);
}

function lum(hex: string) {
  const v = parseInt(hex.slice(1), 16);
  const c = [(v >> 16) & 255, (v >> 8) & 255, v & 255].map((x) => {
    const s = x / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}

export function contrast(a: string, b: string) {
  if (!/^#[0-9a-f]{6}$/i.test(a) || !/^#[0-9a-f]{6}$/i.test(b)) return 21;
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}
