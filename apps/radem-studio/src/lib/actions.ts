import { t } from "./i18n";

export const BUTTONS = ["left", "right", "middle", "wheelUp", "wheelDown", "back", "forward"] as const;
export type ButtonId = (typeof BUTTONS)[number];

export const ACTION_TYPES = [
  "default", "keys", "mouse", "sensitivity", "profile", "launch", "media", "shortcut", "text", "macro", "hypershift", "disable",
] as const;

export const MOUSE_FNS = ["left", "right", "middle", "back", "forward", "doubleClick", "scrollUp", "scrollDown", "scrollLeft", "scrollRight"];
export const MOUSE_LABEL: Record<string, string> = {
  left: "Left click", right: "Right click", middle: "Middle click", back: "Back", forward: "Forward",
  doubleClick: "Double click", scrollUp: "Scroll up", scrollDown: "Scroll down", scrollLeft: "Scroll left", scrollRight: "Scroll right",
};
export const MEDIA: Record<string, string> = {
  playPause: "Play / pause", stop: "Stop", next: "Next track", previous: "Previous track",
  volumeUp: "Volume up", volumeDown: "Volume down", mute: "Mute",
};
export const SHORTCUTS: Record<string, string> = {
  thisPC: "This PC", fileExplorer: "File Explorer", taskView: "Task View", showDesktop: "Show desktop",
  switchApps: "Switch apps", copy: "Copy", cut: "Cut", paste: "Paste", undo: "Undo", redo: "Redo",
  selectAll: "Select all", screenshot: "Screenshot (snip)", lock: "Lock PC", run: "Run dialog",
  settings: "Windows Settings", emojiPanel: "Emoji panel", closeWindow: "Close window",
};

/** Short human description of an action, for the button list. */
export function describe(a: any, macros: any[] = [], profiles: any[] = []): string {
  if (!a || a.type === "default") return t("buttons.default");
  switch (a.type) {
    case "keys": return a.keys.join(" + ") + (a.mode === "hold" ? " (hold)" : "");
    case "mouse": return MOUSE_LABEL[a.button] ?? a.button;
    case "media": return MEDIA[a.key] ?? a.key;
    case "shortcut": return SHORTCUTS[a.id] ?? a.id;
    case "text": return `“${a.text.length > 18 ? a.text.slice(0, 18) + "…" : a.text}”`;
    case "launch": return a.target.split(/[\\/]/).pop() || a.target;
    case "macro": return macros.find((m) => m.id === a.id)?.name ?? a.id;
    case "hypershift": return t("action.hypershift");
    case "disable": return t("action.disable");
    case "sensitivity":
      if (a.op === "clutch") return `${t("action.sens.clutch")} ${a.dpi}`;
      if (a.op === "setStage") return t("sens.stage", { n: a.index + 1 });
      return t(`action.sens.${a.op}`);
    case "profile":
      if (a.op === "switch") return profiles.find((p) => p.id === a.id)?.name ?? a.id;
      return t(`action.profile.${a.op}`);
  }
  return a.type;
}

/** A fresh action of a type, with sensible defaults. */
export function blank(type: string): any {
  switch (type) {
    case "keys": return { type, keys: [], mode: "tap" };
    case "mouse": return { type, button: "middle" };
    case "sensitivity": return { type, op: "stageUp" };
    case "profile": return { type, op: "next" };
    case "launch": return { type, target: "" };
    case "media": return { type, key: "playPause" };
    case "shortcut": return { type, id: "copy" };
    case "text": return { type, text: "" };
    case "macro": return { type, id: "" };
    default: return { type };
  }
}

const CODE_NAMES: Record<string, string> = {
  ControlLeft: "Ctrl", ControlRight: "RCtrl", ShiftLeft: "Shift", ShiftRight: "RShift", AltLeft: "Alt", AltRight: "RAlt",
  MetaLeft: "Win", MetaRight: "RWin", Enter: "Enter", Escape: "Esc", Tab: "Tab", Space: "Space", Backspace: "Backspace",
  Delete: "Delete", Insert: "Insert", Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
  ArrowLeft: "Left", ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down", CapsLock: "CapsLock", NumLock: "NumLock",
  ScrollLock: "ScrollLock", PrintScreen: "PrintScreen", Pause: "Pause", ContextMenu: "Menu", Minus: "Minus",
  Equal: "Equals", BracketLeft: "LeftBracket", BracketRight: "RightBracket", Backslash: "Backslash",
  Semicolon: "Semicolon", Quote: "Quote", Comma: "Comma", Period: "Period", Slash: "Slash", Backquote: "Backquote",
  NumpadAdd: "NumAdd", NumpadSubtract: "NumSubtract", NumpadMultiply: "NumMultiply", NumpadDivide: "NumDivide",
  NumpadDecimal: "NumDecimal", NumpadEnter: "NumEnter",
};

/** Browser key code → the engine's key name (or null if unsupported). */
export function keyName(code: string): string | null {
  if (CODE_NAMES[code]) return CODE_NAMES[code];
  let m;
  if ((m = /^Key([A-Z])$/.exec(code))) return m[1];
  if ((m = /^Digit(\d)$/.exec(code))) return m[1];
  if ((m = /^Numpad(\d)$/.exec(code))) return "Num" + m[1];
  if ((m = /^F(\d{1,2})$/.exec(code)) && +m[1] >= 1 && +m[1] <= 24) return code;
  return null;
}
