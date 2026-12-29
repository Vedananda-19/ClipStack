const MODIFIERS = ["Control", "Shift", "Alt", "Meta"];

/** Turns a key press into "Ctrl+Shift+V", or null while only modifiers are held. */
export function hotkeyFrom(e: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string | null {
  if (MODIFIERS.includes(e.key)) return null;
  const key = e.code.replace(/^Key(?=[A-Z]$)/, "").replace(/^Digit(?=\d$)/, "");
  if (!key) return null;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super", key].filter(Boolean).join("+");
}

const NAMES: Record<string, string> = {
  Super: "Win", Semicolon: ";", Comma: ",", Period: ".", Slash: "/", Backquote: "`", Minus: "-", Equal: "=", Quote: "'",
  BracketLeft: "[", BracketRight: "]", Backslash: "\\", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→",
};
export const hotkeyParts = (h: string) => h.split("+").filter(Boolean).map((k) => NAMES[k] ?? k);
