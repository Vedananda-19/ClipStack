export type Token = { text: string; type?: "comment" | "string" | "number" | "keyword" | "key" };

const KEYWORDS = new Set((
  "abstract always and as assign async await begin break case catch class const continue def default defer del do elif else end endmodule enum except export extends " +
  "extern false finally fn for from func function go if impl import in initial input interface is lambda let logic loop match mod module mut new nil none not null or output " +
  "package pass posedge negedge private protected pub public raise ref reg return self static struct super switch this throw trait true try type typeof undefined use var void where while wire with yield " +
  "int float double char bool string select insert update delete into values set join left right inner outer on group by order limit create table alter drop index view having distinct union primary references"
).split(" "));
const HASH_COMMENTS = new Set(["python", "yaml", "command"]);

/** A small, language-agnostic highlighter. Good enough for a preview, and it never fails. */
export function highlight(code: string, language: string): Token[] {
  const hash = HASH_COMMENTS.has(language) ? "|#[^\\n]*" : "";
  const dash = language === "sql" ? "|--[^\\n]*" : "";
  const re = new RegExp(`(/\\*[\\s\\S]*?\\*/|(?<!:)//[^\\n]*${hash}${dash})|("(?:\\\\.|[^"\\\\\\n])*"|'(?:\\\\.|[^'\\\\\\n])*'|\`(?:\\\\.|[^\`\\\\])*\`)|(\\b\\d[\\w.]*\\b)|([A-Za-z_]\\w*)`, "g");
  const out: Token[] = [];
  let last = 0;
  for (const m of code.matchAll(re)) {
    let type: Token["type"];
    if (m[1]) type = "comment";
    else if (m[2]) type = language === "json" && /^\s*:/.test(code.slice(m.index + m[0].length, m.index + m[0].length + 10)) ? "key" : "string";
    else if (m[3]) type = "number";
    else if (KEYWORDS.has(language === "sql" ? m[0].toLowerCase() : m[0])) type = "keyword";
    else continue;
    if (m.index > last) out.push({ text: code.slice(last, m.index) });
    out.push({ text: m[0], type });
    last = m.index + m[0].length;
  }
  if (last < code.length) out.push({ text: code.slice(last) });
  return out;
}
