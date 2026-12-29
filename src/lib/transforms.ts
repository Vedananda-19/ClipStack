export interface Transform { id: string; label: string; group: "Text" | "Format" | "Encode"; run: (s: string) => string | Promise<string> }

const bytesToBase64 = (b: Uint8Array) => { let s = ""; for (const x of b) s += String.fromCharCode(x); return btoa(s); };

export function decodeBase64(s: string) {
  const clean = s.replace(/\s+/g, "").replace(/-/g, "+").replace(/_/g, "/");
  try {
    const raw = Uint8Array.from(atob(clean), (c) => c.charCodeAt(0));
    return new TextDecoder("utf-8", { fatal: true }).decode(raw);
  } catch { throw new Error("This is not Base64-encoded text."); }
}

const ENTITIES: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
const NAMED: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0", copy: "©", reg: "®", hellip: "…", mdash: "—", ndash: "–", trade: "™", euro: "€" };
const words = (s: string) => s.replace(/([a-z\d])([A-Z])/g, "$1 $2").split(/[^\p{L}\p{N}]+/u).filter(Boolean).map((w) => w.toLowerCase());
const json = (s: string): unknown => { try { return JSON.parse(s); } catch (e) { throw new Error(`Not valid JSON: ${(e as Error).message}`); } };
const lines = (s: string) => s.split(/\r?\n/);

export const TRANSFORMS: Transform[] = [
  { id: "upper", label: "UPPERCASE", group: "Text", run: (s) => s.toUpperCase() },
  { id: "lower", label: "lowercase", group: "Text", run: (s) => s.toLowerCase() },
  { id: "title", label: "Title Case", group: "Text", run: (s) => s.toLowerCase().replace(/(^|[\s([{"-])(\p{L})/gu, (_, a, b) => a + b.toUpperCase()) },
  { id: "camel", label: "camelCase", group: "Text", run: (s) => lines(s).map((l) => words(l).map((w, i) => (i ? w[0]!.toUpperCase() + w.slice(1) : w)).join("")).join("\n") },
  { id: "snake", label: "snake_case", group: "Text", run: (s) => lines(s).map((l) => words(l).join("_")).join("\n") },
  { id: "spaces", label: "Remove extra spaces", group: "Text", run: (s) => lines(s).map((l) => l.replace(/[^\S\n]+/g, " ").trim()).join("\n").replace(/\n{3,}/g, "\n\n").trim() },
  { id: "unwrap", label: "Join lines", group: "Text", run: (s) => s.split(/\r?\n\s*\r?\n/).map((p) => p.replace(/\s*\r?\n\s*/g, " ").trim()).join("\n\n") },
  { id: "dedupe", label: "Remove duplicate lines", group: "Text", run: (s) => [...new Set(lines(s))].join("\n") },
  { id: "sort", label: "Sort lines", group: "Text", run: (s) => lines(s).sort((a, b) => a.localeCompare(b, undefined, { numeric: true })).join("\n") },
  { id: "json", label: "Format JSON", group: "Format", run: (s) => JSON.stringify(json(s), null, 2) },
  { id: "json-min", label: "Minify JSON", group: "Format", run: (s) => JSON.stringify(json(s)) },
  {
    id: "sql", label: "Format SQL", group: "Format",
    run: async (s) => {
      const { format } = await import("sql-formatter");
      try { return format(s, { language: "sql", keywordCase: "upper" }); } catch { throw new Error("This SQL could not be read."); }
    },
  },
  { id: "b64e", label: "Encode Base64", group: "Encode", run: (s) => bytesToBase64(new TextEncoder().encode(s)) },
  { id: "b64d", label: "Decode Base64", group: "Encode", run: decodeBase64 },
  { id: "urle", label: "Encode for URL", group: "Encode", run: (s) => encodeURIComponent(s) },
  { id: "urld", label: "Decode URL", group: "Encode", run: (s) => { try { return decodeURIComponent(s.replace(/\+/g, " ")); } catch { throw new Error("This text has an incomplete % code."); } } },
  { id: "htmle", label: "Escape HTML", group: "Encode", run: (s) => s.replace(/[&<>"']/g, (c) => ENTITIES[c]!) },
  {
    id: "htmld", label: "Unescape HTML", group: "Encode",
    run: (s) => s.replace(/&(?:#(\d{1,7})|#x([\da-f]{1,6})|(\w+));/gi, (m, dec, hex, name) => {
      if (name) return NAMED[name.toLowerCase()] ?? m;
      const code = dec ? +dec : parseInt(hex, 16);
      return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : m;
    }),
  },
];
