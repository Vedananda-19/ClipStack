import type { Entry, Kind } from "./types";

export const kindLabel: Record<Kind, string> = {
  text: "Text", rich: "Rich text", url: "Link", email: "Email", phone: "Phone", color: "Color",
  code: "Code", json: "JSON", sql: "SQL", command: "Command", image: "Image", files: "Files",
};
export const isMono = (k: Kind) => ["code", "json", "sql", "command", "color"].includes(k);

export function bytes(n: number) {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB"];
  let v = n / 1024, i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const full = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
export const time = (ms: number) => clock.format(ms);
export const dateTime = (ms: number) => full.format(ms);

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

export function dayLabel(ms: number, now = Date.now()) {
  const d = new Date(ms), days = Math.round((startOfDay(new Date(now)) - startOfDay(d)) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return new Intl.DateTimeFormat(undefined, { weekday: "long" }).format(d);
  const year = d.getFullYear() === new Date(now).getFullYear() ? undefined : "numeric";
  return new Intl.DateTimeFormat(undefined, { day: "numeric", month: "long", year }).format(d);
}

export function ago(ms: number, now = Date.now()) {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86_400) return `${Math.floor(s / 3600)} h ago`;
  return dateTime(ms);
}

export function sizeLabel(e: Entry) {
  if (e.kind === "files") return `${e.meta.items} ${e.meta.items === 1 ? "item" : "items"}`;
  if (e.kind === "image") return bytes(e.size);
  return e.meta.lines > 1 ? `${e.meta.lines.toLocaleString()} lines` : `${e.meta.chars.toLocaleString()} characters`;
}
