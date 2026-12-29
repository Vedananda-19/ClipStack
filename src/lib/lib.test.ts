import { describe, expect, it } from "vitest";
import { colorFormats, parseColor } from "./color";
import { dayLabel } from "./format";
import { highlight } from "./highlight";
import { hotkeyFrom } from "./hotkey";
import { parseQuery } from "./query";
import { TRANSFORMS } from "./transforms";

const run = async (id: string, s: string) => TRANSFORMS.find((t) => t.id === id)!.run(s);
const collections = [{ id: "c1", name: "Coding" }, { id: "c2", name: "College notes" }];

describe("search syntax", () => {
  it("separates filters from text", () => {
    expect(parseQuery('type:code app:"visual studio" is:pinned use hook', collections)).toEqual({ text: "use hook", kinds: ["code"], app: "visual studio", pinned: true });
    expect(parseQuery("type:link type:image").kinds).toEqual(["url", "image"]);
    expect(parseQuery('in:"college notes"', collections).collectionId).toBe("c2");
    expect(parseQuery("in:cod", collections).collectionId).toBe("c1");
  });
  it("keeps unknown filters as text", () => {
    expect(parseQuery("https://a.com type:nonsense in:missing on:2026-02-31", collections).text).toBe("https://a.com type:nonsense in:missing on:2026-02-31");
  });
  it("understands dates in local time", () => {
    const now = new Date(2026, 11, 24, 15).getTime();
    const q = parseQuery("on:yesterday", [], now);
    expect([q.after, q.before]).toEqual([new Date(2026, 11, 23).getTime(), new Date(2026, 11, 24).getTime()]);
    expect(parseQuery("after:2026-01-05").after).toBe(new Date(2026, 0, 5).getTime());
  });
});

describe("transformations", () => {
  const cases: [string, string, string][] = [
    ["spaces", "  a   b \n\n\n\n c\t d ", "a b\n\nc d"],
    ["dedupe", "a\nb\na", "a\nb"],
    ["camel", "some_long name", "someLongName"],
    ["snake", "someLongName", "some_long_name"],
    ["title", "HELLO big-world", "Hello Big-World"],
    ["json", '{"a":[1]}', '{\n  "a": [\n    1\n  ]\n}'],
    ["b64e", "héllo 世界", "aMOpbGxvIOS4lueVjA=="],
    ["b64d", "aMOpbGxvIOS4lueVjA==", "héllo 世界"],
    ["urld", "a%20b+c", "a b c"],
    ["htmle", `<a href="x">&'`, "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"],
    ["htmld", "&lt;b&gt; &#39;&#x41; &amp;lt; &unknown;", "<b> 'A &lt; &unknown;"],
    ["sort", "item 10\nitem 2", "item 2\nitem 10"],
  ];
  it.each(cases)("%s", async (id, input, want) => expect(await run(id, input)).toBe(want));
  it("formats SQL", async () => expect(await run("sql", "select a from b where c=1")).toContain("SELECT\n  a\nFROM"));
  it("explains bad input", async () => {
    await expect(run("json", "{a}")).rejects.toThrow("Not valid JSON");
    await expect(run("b64d", "!!")).rejects.toThrow("not Base64");
    await expect(run("urld", "50%")).rejects.toThrow("incomplete");
  });
});

describe("display helpers", () => {
  it("converts colors", () => {
    expect(colorFormats(parseColor("#f80")!)).toEqual({ hex: "#ff8800", rgb: "rgb(255 136 0)", hsl: "hsl(32 100% 50%)" });
    expect(colorFormats(parseColor("hsl(32, 100%, 50%)")!).hex).toBe("#ff8800");
    expect(parseColor("rgb(0 0 0 / 50%)")!.a).toBe(0.5);
  });
  it("labels days", () => {
    const now = new Date(2026, 11, 24, 0, 5).getTime();
    expect(dayLabel(new Date(2026, 11, 23, 23, 59).getTime(), now)).toBe("Yesterday");
    expect(dayLabel(now, now)).toBe("Today");
  });
  it("never loses characters when highlighting", () => {
    const code = 'const a = "x\\"y"; // done\nif (a) { return 12; }';
    expect(highlight(code, "javascript").map((t) => t.text).join("")).toBe(code);
  });
  it("reads hotkeys by physical key", () => {
    const k = { key: "V", code: "KeyV", ctrlKey: true, shiftKey: true, altKey: false, metaKey: false };
    expect(hotkeyFrom(k)).toBe("Ctrl+Shift+V");
    expect(hotkeyFrom({ ...k, key: "Shift", code: "ShiftLeft" })).toBeNull();
  });
});
