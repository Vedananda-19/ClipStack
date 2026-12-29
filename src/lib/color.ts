export interface Rgba { r: number; g: number; b: number; a: number }

export function parseColor(s: string): Rgba | null {
  const t = s.trim().toLowerCase();
  const hex = /^#([\da-f]{3,8})$/.exec(t)?.[1];
  if (hex && [3, 4, 6, 8].includes(hex.length)) {
    const h = hex.length < 6 ? [...hex].map((c) => c + c).join("") : hex;
    const at = (i: number) => parseInt(h.slice(i, i + 2), 16);
    return { r: at(0), g: at(2), b: at(4), a: h.length === 8 ? at(6) / 255 : 1 };
  }
  const fn = /^(rgb|hsl)a?\((.+)\)$/.exec(t);
  if (!fn) return null;
  const parts = fn[2]!.split(/[\s,/]+/).filter(Boolean);
  const n = parts.map(parseFloat);
  if (n.length < 3 || n.some(Number.isNaN)) return null;
  const a = n[3] === undefined ? 1 : parts[3]!.endsWith("%") ? n[3] / 100 : n[3];
  if (fn[1] === "rgb") {
    const c = [0, 1, 2].map((i) => Math.round(Math.min(255, parts[i]!.endsWith("%") ? n[i]! * 2.55 : n[i]!)));
    return { r: c[0]!, g: c[1]!, b: c[2]!, a };
  }
  const h = ((n[0]! % 360) + 360) % 360, sat = n[1]! / 100, l = n[2]! / 100;
  const f = (k: number) => { const x = (k + h / 30) % 12; return Math.round(255 * (l - sat * Math.min(l, 1 - l) * Math.max(-1, Math.min(x - 3, 9 - x, 1)))); };
  return { r: f(0), g: f(8), b: f(4), a };
}

export function colorFormats({ r, g, b, a }: Rgba) {
  const hex = "#" + [r, g, b, ...(a < 1 ? [Math.round(a * 255)] : [])].map((v) => v.toString(16).padStart(2, "0")).join("");
  const [x, y, z] = [r / 255, g / 255, b / 255];
  const max = Math.max(x, y, z), min = Math.min(x, y, z), d = max - min, l = (max + min) / 2;
  const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  const h = d === 0 ? 0 : max === x ? ((y - z) / d + 6) % 6 : max === y ? (z - x) / d + 2 : (x - y) / d + 4;
  const alpha = a < 1 ? ` / ${+a.toFixed(2)}` : "";
  return { hex, rgb: `rgb(${r} ${g} ${b}${alpha})`, hsl: `hsl(${Math.round(h * 60)} ${Math.round(s * 100)}% ${Math.round(l * 100)}%${alpha})` };
}
