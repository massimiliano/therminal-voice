const userAgent =
  typeof navigator !== "undefined" ? navigator.userAgent.toLowerCase() : "";

export const IS_MAC = userAgent.includes("mac");
export const IS_WINDOWS = userAgent.includes("windows");

/// Etichette dei modificatori nella lingua della piattaforma.
export const MODIFIER_LABELS = IS_MAC
  ? { ctrl: "⌃", shift: "⇧", alt: "⌥", meta: "⌘", fn: "fn" }
  : { ctrl: "Ctrl", shift: "Shift", alt: "Alt", meta: "Win", fn: "Fn" };

/// I token interni restano stabili fra piattaforme: e la resa a cambiare.
const TOKEN_TO_LABEL = {
  Ctrl: MODIFIER_LABELS.ctrl,
  Shift: MODIFIER_LABELS.shift,
  Alt: MODIFIER_LABELS.alt,
  Cmd: MODIFIER_LABELS.meta,
  Win: MODIFIER_LABELS.meta,
  Fn: MODIFIER_LABELS.fn,
};

export function formatShortcut(shortcut) {
  if (typeof shortcut !== "string" || !shortcut.trim()) {
    return "";
  }

  const parts = shortcut
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => TOKEN_TO_LABEL[part] ?? part);

  // Su Mac i modificatori si scrivono attaccati, come nei menu di sistema.
  return IS_MAC ? parts.join("") : parts.join(" + ");
}
