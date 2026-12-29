import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { dayLabel } from "../lib/format";
import { ipc } from "../lib/ipc";
import type { Entry } from "../lib/types";
import { attempt, removeEntries, useStore } from "../store";
import { EntryRow, ROW_HEIGHT } from "./EntryRow";

const HEADER_HEIGHT = 30;
type Item = { day: string } | { entry: Entry; index: number };

export interface ListState {
  active: Entry | null; selected: ReadonlySet<string>; clear: () => void;
  onKeyDown: (e: KeyboardEvent) => void; element: ReactNode;
}

/** Selection, keyboard control and virtualized rendering, shared by both windows. */
export function useEntryList(o: { entries: Entry[]; more: () => void; resetKey: string; empty: ReactNode; onOpen: (e: Entry) => void; onEnter: (e: Entry, how: { plain: boolean; paste: boolean }) => void; multi?: boolean }): ListState {
  const { entries, more, onOpen, onEnter } = o;
  const collections = useStore((s) => s.collections);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [copied, setCopied] = useState<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const position = useRef(0);

  const found = entries.findIndex((e) => e.id === activeId);
  // If the active entry was deleted, stay at the same place in the list.
  const index = found >= 0 ? found : Math.min(position.current, entries.length - 1);
  position.current = Math.max(0, index);
  const active = entries[index] ?? null;

  const items = useMemo(() => {
    const out: Item[] = [];
    let day = "";
    entries.forEach((entry, index) => {
      const d = dayLabel(entry.capturedAt);
      if (d !== day) out.push({ day: (day = d) });
      out.push({ entry, index });
    });
    return out;
  }, [entries]);
  const rowOf = useMemo(() => { const m: number[] = []; items.forEach((it, i) => { if ("entry" in it) m[it.index] = i; }); return m; }, [items]);

  const virtual = useVirtualizer({
    count: items.length, getScrollElement: () => scroller.current, overscan: 8,
    estimateSize: (i) => ("day" in items[i]! ? HEADER_HEIGHT : ROW_HEIGHT),
    getItemKey: (i) => { const it = items[i]!; return "day" in it ? it.day : it.entry.id; },
  });
  const visible = virtual.getVirtualItems();
  const last = visible.at(-1)?.index ?? 0;
  useEffect(() => { if (items.length && last >= items.length - 20) more(); }, [last, items.length, more]);
  useEffect(() => { virtual.measure(); }, [items, virtual]);
  useEffect(() => { setActiveId(null); position.current = 0; setSelected(new Set()); scroller.current?.scrollTo(0, 0); }, [o.resetKey]);

  const moveTo = useCallback((i: number) => {
    const e = entries[Math.max(0, Math.min(entries.length - 1, i))];
    if (!e) return;
    setActiveId(e.id);
    virtual.scrollToIndex(rowOf[entries.indexOf(e)] ?? 0);
  }, [entries, rowOf, virtual]);

  const flash = (id: string) => { setCopied(id); setTimeout(() => setCopied((c) => (c === id ? null : c)), 1200); };
  const copyTimer = useRef(0);
  const click = useCallback((ev: MouseEvent, e: Entry) => {
    const i = entries.indexOf(e);
    if (o.multi && ev.shiftKey) {
      const [a, b] = [Math.min(position.current, i), Math.max(position.current, i)];
      setSelected(new Set(entries.slice(a, b + 1).map((x) => x.id)));
      return;
    }
    setActiveId(e.id);
    if (o.multi && (ev.ctrlKey || ev.metaKey)) {
      setSelected((s) => { const n = new Set(s); if (!n.delete(e.id)) n.add(e.id); return n; });
      return;
    }
    setSelected(new Set());
    // Wait just long enough to tell a click from a double-click, so opening does not replace the clipboard.
    clearTimeout(copyTimer.current);
    if (ev.detail > 1) return;
    copyTimer.current = window.setTimeout(() => { flash(e.id); onEnter(e, { plain: false, paste: false }); }, 220);
  }, [entries, o.multi, onEnter]);
  const pin = useCallback((e: Entry) => void attempt(() => ipc.pin([e.id], !e.pinned)), []);
  const remove = useCallback((e: Entry) => removeEntries([e.id]), []);

  const onKeyDown = (ev: KeyboardEvent) => {
    const typing = ev.target instanceof HTMLInputElement && ev.target.value !== "";
    const mod = ev.ctrlKey || ev.metaKey;
    const page = Math.max(1, Math.floor((scroller.current?.clientHeight ?? 400) / ROW_HEIGHT) - 1);
    const step = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page }[ev.key];
    if (step) {
      const target = Math.max(0, Math.min(entries.length - 1, index + step));
      if (ev.shiftKey && o.multi && active && entries[target]) setSelected((s) => new Set([...s, active.id, entries[target]!.id]));
      moveTo(target);
    } else if ((ev.key === "Home" || ev.key === "End") && !typing) moveTo(ev.key === "Home" ? 0 : entries.length - 1);
    else if (ev.key === "Enter" && active) { if (!mod) flash(active.id); onEnter(active, { plain: ev.shiftKey, paste: mod }); }
    else if (ev.key === "Delete" && !typing && active) { removeEntries(selected.size ? [...selected] : [active.id]); setSelected(new Set()); }
    else if (mod && ev.key === "p" && active) pin(active);
    else if (mod && ev.key === "o" && active) onOpen(active);
    else if (mod && ev.key === "a" && !typing && o.multi) setSelected(new Set(entries.map((e) => e.id)));
    else if (ev.key === "Escape" && selected.size) setSelected(new Set());
    else return;
    ev.preventDefault();
    ev.stopPropagation();
  };

  const element = (
    <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto">
      {entries.length === 0 ? o.empty : (
        <div role="listbox" aria-label="Clipboard entries" aria-multiselectable={o.multi} aria-activedescendant={active ? `entry-${active.id}` : undefined}
          style={{ height: virtual.getTotalSize() }} className="relative">
          {visible.map((v) => {
            const it = items[v.index]!;
            return (
              <div key={v.key} className="absolute inset-x-0 top-0" style={{ transform: `translateY(${v.start}px)` }}>
                {"day" in it
                  ? <div role="presentation" style={{ height: HEADER_HEIGHT }} className="flex items-end px-4 pb-1 text-xs font-semibold text-soft">{it.day}</div>
                  : <EntryRow entry={it.entry} active={it.entry.id === active?.id} selected={selected.has(it.entry.id)} copied={copied === it.entry.id}
                      collection={collections.find((c) => c.id === it.entry.collectionId)} onClick={click} onOpen={onOpen} onPin={pin} onDelete={remove} />}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
  return { active, selected, clear: () => setSelected(new Set()), onKeyDown, element };
}
