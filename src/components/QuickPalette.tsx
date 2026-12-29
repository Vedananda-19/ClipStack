import { listen } from "@tauri-apps/api/event";
import { ClipboardList, Search, StickyNote } from "lucide-react";
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ipc } from "../lib/ipc";
import { parseQuery } from "../lib/query";
import type { Entry } from "../lib/types";
import { useEntries } from "../lib/useEntries";
import { attempt, useStore } from "../store";
import { useEntryList } from "./EntryList";
import { matchSnippets } from "./SnippetsView";
import { cx, Empty, Toasts } from "./ui";

type Mode = "quick" | "snippets";

export function QuickPalette() {
  const { collections, settings, snippets } = useStore();
  const [mode, setMode] = useState<Mode>("quick");
  const [text, setText] = useState("");
  const [opened, setOpened] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const deferred = useDeferredValue(text);

  useEffect(() => {
    const stop = listen<Mode>("quick-open", (e) => { setMode(e.payload); setText(""); setOpened((n) => n + 1); input.current?.focus(); });
    const focus = () => input.current?.focus();
    addEventListener("focus", focus);
    return () => { void stop.then((f) => f()); removeEventListener("focus", focus); };
  }, []);

  const query = useMemo(() => parseQuery(deferred, collections), [deferred, collections]);
  const { entries, ready, more } = useEntries(query);
  const onEnter = useCallback((e: Entry, how: { plain: boolean; paste: boolean }) => void attempt(() => ipc.copy(e.id, { plain: how.plain, paste: how.paste || settings.autoPaste, fromPalette: true })), [settings.autoPaste]);
  const onOpen = useCallback(() => void ipc.showMain("history"), []);
  const list = useEntryList({
    entries, more, resetKey: `${opened} ${JSON.stringify(query)}`, onOpen, onEnter,
    empty: ready && <Empty icon={ClipboardList} title={text ? "Nothing matches" : "Nothing copied yet"} />,
  });

  const found = useMemo(() => matchSnippets(snippets, deferred), [snippets, deferred]);
  const [at, setAt] = useState(0);
  useEffect(() => setAt(0), [deferred, opened, mode]);
  useEffect(() => { document.getElementById(`snippet-${at}`)?.scrollIntoView({ block: "nearest" }); }, [at]);
  const useSnippet = (id: string, paste: boolean) => void attempt(() => ipc.copySnippet(id, paste || settings.autoPaste, true));

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") return void ipc.hideQuick();
    if (e.key === "Tab") { e.preventDefault(); return setMode(mode === "quick" ? "snippets" : "quick"); }
    if (mode === "quick") return list.onKeyDown(e);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); setAt((i) => Math.max(0, Math.min(found.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))); }
    if (e.key === "Enter" && found[at]) useSnippet(found[at].id, e.ctrlKey || e.metaKey);
  };

  return (
    <div className="flex h-full flex-col border border-line" onKeyDown={onKeyDown}>
      <div className="flex shrink-0 items-center gap-3 border-b border-line px-4">
        <Search size={18} className="shrink-0 text-soft" />
        <input ref={input} autoFocus value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} aria-label="Search" placeholder={mode === "quick" ? "Search everything you copied" : "Search snippets"} className="h-13 min-w-0 flex-1 bg-transparent text-base outline-none placeholder:text-soft" />
        <div role="tablist" aria-label="Search in" className="flex gap-1">
          {([["quick", "History"], ["snippets", "Snippets"]] as const).map(([m, label]) => <button key={m} type="button" tabIndex={-1} role="tab" aria-selected={mode === m} onClick={() => { setMode(m); input.current?.focus(); }} className={cx("rounded-md px-2.5 py-1 text-xs font-medium", mode === m ? "bg-mark text-[#15181c]" : "text-soft hover:bg-hover")}>{label}</button>)}
        </div>
      </div>
      {mode === "quick" ? list.element : (
        <ul role="listbox" aria-label="Snippets" className="min-h-0 flex-1 overflow-y-auto">
          {found.map((s, i) => (
            <li key={s.id} id={`snippet-${i}`} role="option" aria-selected={i === at} onClick={() => useSnippet(s.id, false)} className={cx("relative border-b border-line/60 px-4 py-2.5", i === at ? "bg-hover" : "hover:bg-hover")}>
              {i === at && <span className="absolute inset-y-0 left-0 w-1 bg-mark" />}
              <p className="flex justify-between gap-3"><span className="truncate font-medium">{s.title}</span>{s.trigger && <code className="font-mono text-xs text-soft">{s.trigger}</code>}</p>
              <p className="truncate text-xs text-soft">{s.content.replace(/\s+/g, " ").slice(0, 160)}</p>
            </li>
          ))}
          {!found.length && <li className="h-64"><Empty icon={StickyNote} title={text ? "Nothing matches" : "No snippets yet"} /></li>}
        </ul>
      )}
      <footer className="flex h-8 shrink-0 items-center gap-4 border-t border-line bg-side px-4 text-xs text-soft">
        <span>Enter {settings.autoPaste ? "pastes" : "copies"}</span>{!settings.autoPaste && <span>Ctrl+Enter pastes</span>}{mode === "quick" && <span>Shift+Enter plain text</span>}<span className="ml-auto">Tab switches</span><span>Esc closes</span>
      </footer>
      <Toasts />
    </div>
  );
}
