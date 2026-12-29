import { Copy } from "lucide-react";
import { useEffect, useState } from "react";
import { ipc } from "../lib/ipc";
import { TRANSFORMS } from "../lib/transforms";
import { attempt } from "../store";
import { Button, cx, Dialog } from "./ui";

const SHOWN = 40_000;

export function TransformDialog({ text, onClose }: { text: string; onClose: () => void }) {
  const [input, setInput] = useState(text);
  const [id, setId] = useState(TRANSFORMS[0]!.id);
  const [result, setResult] = useState<{ text?: string; error?: string }>({});

  useEffect(() => {
    let current = true;
    void (async () => {
      try { const out = await TRANSFORMS.find((t) => t.id === id)!.run(input); if (current) setResult({ text: out }); }
      catch (e) { if (current) setResult({ error: (e as Error).message }); }
    })();
    return () => { current = false; };
  }, [id, input]);

  const same = result.text === input;
  return (
    <Dialog title="Transform" wide onClose={onClose}>
      <div className="grid h-full grid-cols-[190px_1fr]">
        <nav aria-label="Transformations" className="overflow-y-auto border-r border-line bg-side p-2">
          {(["Text", "Format", "Encode"] as const).map((g) => (
            <div key={g} className="mb-2"><p className="px-2 py-1 text-xs font-semibold text-soft">{g}</p>
              {TRANSFORMS.filter((t) => t.group === g).map((t) => (
                <button key={t.id} type="button" aria-pressed={t.id === id} onClick={() => setId(t.id)} className={cx("block w-full rounded-md px-2 py-1 text-left", t.id === id ? "bg-mark font-medium text-[#15181c]" : "hover:bg-ink/8")}>{t.label}</button>
              ))}
            </div>
          ))}
        </nav>
        <div className="grid min-h-0 min-w-0 grid-rows-[1fr_1fr_auto]">
          <Pane title="Before">{input.slice(0, SHOWN)}</Pane>
          <Pane title={result.error ? "Cannot transform" : same ? "After (no change)" : "After"} error={!!result.error}>{result.error ?? result.text?.slice(0, SHOWN) ?? ""}</Pane>
          <footer className="flex justify-end gap-2 border-t border-line p-3">
            {input !== text && <Button variant="ghost" onClick={() => setInput(text)}>Start over</Button>}
            <Button disabled={result.text === undefined || same} onClick={() => setInput(result.text!)}>Apply another on top</Button>
            <Button variant="primary" icon={Copy} disabled={result.text === undefined} onClick={() => void attempt(() => ipc.copyText(result.text!), "Copied the result").then((ok) => ok && onClose())}>Copy result</Button>
          </footer>
        </div>
      </div>
    </Dialog>
  );
}

const Pane = ({ title, error, children }: { title: string; error?: boolean; children: string }) => (
  <section className="flex min-h-0 flex-col border-b border-line last-of-type:border-0">
    <h3 className={cx("px-4 pt-3 text-xs font-semibold", error ? "text-danger" : "text-soft")}>{title}</h3>
    <pre className={cx("selectable min-h-0 flex-1 overflow-auto px-4 py-2 font-mono text-[12.5px] break-words whitespace-pre-wrap", error && "text-soft")}>{children}</pre>
  </section>
);
