import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { attempt, useStore } from "../store";
import { ipc } from "./ipc";
import type { Cursor, Entry, Query } from "./types";

const PAGE = 100;

/** Loads history page by page and keeps what is loaded up to date. */
export function useEntries(query: Query) {
  const revision = useStore((s) => s.revision);
  const removing = useStore((s) => s.removing);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [total, setTotal] = useState(0);
  const [ready, setReady] = useState(false);
  const next = useRef<Cursor | null>(null);
  const loaded = useRef(0);
  const latest = useRef(0);
  const loading = useRef(false);
  const key = JSON.stringify(query);

  const reload = useCallback(async (want: number) => {
    const run = ++latest.current;
    const q = JSON.parse(key) as Query;
    await attempt(async () => {
      let all: Entry[] = [], cursor: Cursor | null = null;
      do {
        const page = await ipc.list({ ...q, cursor, limit: Math.min(500, Math.max(PAGE, want - all.length)) });
        if (run !== latest.current) return;
        all = all.concat(page.entries);
        cursor = page.next;
      } while (cursor && all.length < want);
      next.current = cursor;
      loaded.current = all.length;
      setEntries(all);
      setReady(true);
      // Counting every match can take longer than finding the first page, so it never delays results.
      const n = cursor ? await ipc.count(q) : all.length;
      if (run === latest.current) setTotal(n);
    });
  }, [key]);

  useEffect(() => { void reload(PAGE); }, [reload]);
  useEffect(() => { if (revision) void reload(loaded.current); }, [revision, reload]);

  const more = useCallback(async () => {
    if (!next.current || loading.current) return;
    loading.current = true;
    const run = latest.current;
    await attempt(async () => {
      const page = await ipc.list({ ...(JSON.parse(key) as Query), cursor: next.current, limit: PAGE });
      if (run !== latest.current) return;
      next.current = page.next;
      setEntries((old) => { const all = old.concat(page.entries); loaded.current = all.length; return all; });
    });
    loading.current = false;
  }, [key]);

  const visible = useMemo(() => (removing.size ? entries.filter((e) => !removing.has(e.id)) : entries), [entries, removing]);
  return { entries: visible, total: Math.max(visible.length, total - (entries.length - visible.length)), ready, more };
}
