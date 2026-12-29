import { KINDS, type Collection, type Kind, type Query } from "./types";

const DAY = 86_400_000;
const ALIASES: Record<string, Kind> = { link: "url", links: "url", file: "files", images: "image", cmd: "command", colour: "color" };

/** Local midnight for "2026-12-24", "today" or "yesterday". */
export function parseDate(v: string, now = Date.now()): number | null {
  const d = new Date(now), today = new Date(d.getFullYear(), d.getMonth(), d.getDate());
  if (v === "today") return today.getTime();
  if (v === "yesterday") { today.setDate(today.getDate() - 1); return today.getTime(); }
  const m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(v);
  if (!m) return null;
  const date = new Date(+m[1]!, +m[2]! - 1, +m[3]!);
  return date.getMonth() === +m[2]! - 1 ? date.getTime() : null;
}
const nextDay = (t: number) => { const d = new Date(t + DAY / 2); d.setDate(d.getDate() + 1); return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime(); };

/**
 * Splits `type:code app:"visual studio" is:pinned invoice` into filters and text.
 * Anything that is not a valid filter stays part of the search text.
 */
export function parseQuery(input: string, collections: Pick<Collection, "id" | "name">[] = [], now = Date.now()): Query {
  const q: Query = { text: "", kinds: [] };
  const words: string[] = [];
  for (const token of input.match(/\w+:"[^"]*"?|\S+/g) ?? []) {
    const m = /^(\w+):"?([^"]+)"?$/.exec(token);
    const key = m?.[1]!.toLowerCase(), value = m?.[2]!.toLowerCase() ?? "";
    let used = false;
    if (key === "type" || key === "kind") {
      const kind = ALIASES[value] ?? KINDS.find((k) => k === value);
      if (kind) { q.kinds!.push(kind); used = true; }
    } else if (key === "app" || key === "from") { q.app = value; used = true; }
    else if (key === "is" && value === "pinned") { q.pinned = true; used = true; }
    else if (key === "in") {
      const c = collections.find((c) => c.name.toLowerCase() === value) ?? collections.find((c) => c.name.toLowerCase().startsWith(value));
      if (c) { q.collectionId = c.id; used = true; }
    } else if (key === "after" || key === "before" || key === "on") {
      const t = parseDate(value, now);
      if (t !== null) {
        if (key !== "before") q.after = t;
        if (key !== "after") q.before = key === "on" ? nextDay(t) : t;
        used = true;
      }
    }
    if (!used) words.push(token);
  }
  q.text = words.join(" ");
  return q;
}
