import { Cloud, CloudOff, Copy, ExternalLink, Eye, EyeOff, FileWarning, Folder, FolderSearch, FileText, Maximize2, Pin, Trash2, Wand2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { colorFormats, parseColor } from "../lib/color";
import { bytes, dateTime, isMono, kindLabel, sizeLabel } from "../lib/format";
import { highlight } from "../lib/highlight";
import { imageUrl, ipc } from "../lib/ipc";
import type { Entry, EntryDetail } from "../lib/types";
import { attempt, removeEntries, useStore } from "../store";
import { Button, cx, IconButton, Select } from "./ui";

/** Very long text is cut in the preview only. Copying always uses all of it. */
const SHOWN = 60_000;

export function Preview({ entry, large, onExpand, onTransform, onDeleted }: { entry: Entry; large?: boolean; onExpand?: () => void; onTransform: (text: string) => void; onDeleted?: () => void }) {
  const { collections, sync } = useStore();
  const [detail, setDetail] = useState<EntryDetail | null>(null);
  const [revealed, setRevealed] = useState(false);

  useEffect(() => { setRevealed(false); }, [entry.id]);
  useEffect(() => {
    let current = true;
    void attempt(async () => { const d = await ipc.get(entry.id, revealed); if (current) setDetail(d); });
    return () => { current = false; };
  }, [entry, revealed]);

  const d = detail?.id === entry.id ? detail : null;
  const transformable = entry.kind !== "image" && entry.kind !== "files" && !!d?.content;
  const canSync = sync.state !== "signedOut" && !entry.sensitive && entry.kind !== "files";

  return (
    <section aria-label="Preview" className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-1 border-b border-line px-3 py-2">
        <Button variant="primary" icon={Copy} onClick={() => void attempt(() => ipc.copy(entry.id), "Copied")}>Copy</Button>
        {(d?.html || entry.meta.hasRich) && <Button onClick={() => void attempt(() => ipc.copy(entry.id, { plain: true }), "Copied as plain text")} className="px-2.5" title="Copy as plain text">Plain</Button>}
        {transformable && (d!.html && !large // no room for a third label in the side panel
          ? <IconButton icon={Wand2} label="Transform" onClick={() => onTransform(d!.content!)} />
          : <Button icon={Wand2} onClick={() => onTransform(d!.content!)}>Transform</Button>)}
        <span className="flex-1" />
        <IconButton icon={Pin} label={entry.pinned ? "Unpin" : "Pin"} active={entry.pinned} onClick={() => void attempt(() => ipc.pin([entry.id], !entry.pinned))} />
        {onExpand && <IconButton icon={Maximize2} label="Open large preview" onClick={onExpand} />}
        <IconButton icon={Trash2} label="Delete" onClick={() => { removeEntries([entry.id]); onDeleted?.(); }} />
      </div>
      <div className="min-h-0 flex-1 overflow-auto">
        {entry.sensitive && (
          <div className="flex items-center justify-between gap-3 border-b border-line bg-marked px-4 py-2">
            <span>{entry.sensitive}. Kept encrypted on this device{entry.expiresAt ? ` until ${dateTime(entry.expiresAt)}` : ""}.</span>
            <Button icon={revealed ? EyeOff : Eye} onClick={() => setRevealed(!revealed)}>{revealed ? "Hide" : "Reveal"}</Button>
          </div>
        )}
        {d && <Body d={d} large={large} />}
      </div>
      <dl className="grid shrink-0 grid-cols-[auto_1fr] items-center gap-x-4 gap-y-1.5 border-t border-line px-4 py-3 text-xs">
        <Row name="Type">{kindLabel[entry.kind]}{entry.meta.language && `, ${entry.meta.language}`}</Row>
        <Row name="Size">{sizeLabel(entry)}{entry.meta.width ? `, ${entry.meta.width} × ${entry.meta.height} pixels` : entry.meta.words > 1 ? `, ${entry.meta.words.toLocaleString()} words` : ""}</Row>
        {entry.sourceApp && <Row name="From">{entry.sourceApp}</Row>}
        <Row name="Copied">{dateTime(entry.capturedAt)}{entry.createdAt < entry.capturedAt - 60_000 && `, first ${dateTime(entry.createdAt)}`}</Row>
        {entry.useCount > 0 && <Row name="Reused">{entry.useCount} {entry.useCount === 1 ? "time" : "times"}</Row>}
        <Row name="Collection">
          <Select aria-label="Collection" className="h-7 max-w-44" value={entry.collectionId ?? ""} onChange={(e) => void attempt(() => ipc.collect([entry.id], e.target.value || null))}>
            <option value="">None</option>
            {collections.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
          </Select>
        </Row>
        {canSync && (
          <Row name="Sync">
            <button type="button" className="inline-flex items-center gap-1.5 hover:underline" onClick={() => void attempt(() => ipc.setSynced([entry.id], !entry.synced))}>
              {entry.synced ? <><Cloud size={13} /> On all devices. Keep only here</> : <><CloudOff size={13} /> Only on this device. Sync it</>}
            </button>
          </Row>
        )}
      </dl>
    </section>
  );
}

const Row = ({ name, children }: { name: string; children: React.ReactNode }) => <><dt className="text-soft">{name}</dt><dd className="min-w-0 truncate">{children}</dd></>;

function Body({ d, large }: { d: EntryDetail; large?: boolean }) {
  if (d.sensitive && d.content === null) return <p aria-hidden className="p-4 font-mono tracking-widest text-soft">••••••••••••••••</p>;
  switch (d.kind) {
    case "image": return <div className="checker grid min-h-full place-items-center p-4"><img src={imageUrl(d, "image")} alt={d.preview} className={cx("max-w-full object-contain shadow", !large && "max-h-[52vh]")} /></div>;
    case "files": return <FileList d={d} />;
    case "color": return <ColorView value={d.content ?? ""} />;
    case "url": return <LinkView url={d.content?.trim() ?? ""} />;
    default: return d.html && d.meta.hasRich && !isMono(d.kind) ? <Rich d={d} /> : <Text d={d} />;
  }
}

function Text({ d }: { d: EntryDetail }) {
  const mono = isMono(d.kind) || !!d.sensitive;
  const text = useMemo(() => {
    const t = d.content ?? "";
    if (d.kind === "json" && t.length < 500_000) { try { return JSON.stringify(JSON.parse(t), null, 2); } catch { /* shown as copied */ } }
    return t;
  }, [d]);
  const shown = text.slice(0, SHOWN);
  const tokens = useMemo(() => (mono && !d.sensitive ? highlight(shown, d.kind === "code" ? (d.meta.language ?? "") : d.kind) : null), [shown, mono, d]);
  return (
    <>
      <pre className={cx("selectable p-4 break-words whitespace-pre-wrap", mono ? "font-mono text-[12.5px] leading-relaxed" : "font-sans text-sm leading-relaxed")}>
        {tokens ? tokens.map((t, i) => (t.type ? <span key={i} style={{ color: `var(--t-${t.type})` }}>{t.text}</span> : t.text)) : shown}
      </pre>
      {text.length > SHOWN && <p className="px-4 pb-4 text-soft">Showing the first {SHOWN.toLocaleString()} of {text.length.toLocaleString()} characters. Copy uses all of it.</p>}
    </>
  );
}

function Rich({ d }: { d: EntryDetail }) {
  const [plain, setPlain] = useState(false);
  // Copied HTML is untrusted. The empty sandbox blocks scripts, forms and links; the policy blocks all network access.
  const doc = `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'"><style>body{font:14px/1.55 "Segoe UI",system-ui,sans-serif;margin:16px;color:#15181c;background:#fff;overflow-wrap:anywhere}img,table{max-width:100%}img:not([src^="data:"]){display:none}</style>${d.html}`;
  return (
    <div className="flex h-full min-h-60 flex-col">
      <div className="flex gap-1 px-3 pt-2">{["Formatted", "Plain text"].map((l, i) => <Button key={l} variant="ghost" aria-pressed={plain === !!i} className={cx("h-7", plain === !!i && "bg-ink/8 text-ink")} onClick={() => setPlain(!!i)}>{l}</Button>)}</div>
      {plain ? <Text d={d} /> : <iframe title="Formatted preview" sandbox="" srcDoc={doc} className="m-3 min-h-0 flex-1 rounded-md border border-line bg-white" />}
    </div>
  );
}

function LinkView({ url }: { url: string }) {
  const parsed = useMemo(() => { try { return new URL(/^[a-z][a-z\d+.-]*:\/\//i.test(url) ? url : `https://${url}`); } catch { return null; } }, [url]);
  const web = parsed && /^https?:$/.test(parsed.protocol);
  return (
    <div className="grid gap-4 p-4">
      {parsed && <div><p className="selectable text-lg font-semibold break-all">{parsed.host}</p><p className="selectable break-all text-soft">{parsed.pathname !== "/" && decodeURI(safe(parsed.pathname))}</p></div>}
      {web && <Button icon={ExternalLink} className="justify-self-start" onClick={() => void attempt(() => ipc.openLink(url))}>Open in browser</Button>}
      {parsed && parsed.searchParams.size > 0 && (
        <table className="w-full table-fixed text-left"><caption className="pb-1 text-left text-xs font-semibold text-soft">Parameters</caption><tbody>
          {[...parsed.searchParams].map(([k, v], i) => <tr key={i} className="border-t border-line align-top"><th className="w-2/5 py-1.5 pr-3 font-medium break-all">{k}</th><td className="selectable py-1.5 font-mono text-xs break-all">{v}</td></tr>)}
        </tbody></table>
      )}
      <p className="selectable border-t border-line pt-3 font-mono text-xs break-all text-soft">{url}</p>
    </div>
  );
}
const safe = (path: string) => { try { decodeURI(path); return path; } catch { return path.replace(/%/g, "%25"); } };

function ColorView({ value }: { value: string }) {
  const c = parseColor(value);
  return (
    <div className="grid gap-4 p-4">
      <div className="checker h-40 overflow-hidden rounded-lg border border-line"><div className="h-full" style={{ background: value }} /></div>
      {c && <ul className="grid gap-1">{Object.entries(colorFormats(c)).map(([name, v]) => (
        <li key={name}><button type="button" className="flex w-full items-center gap-3 rounded-md px-2 py-1.5 text-left hover:bg-hover" onClick={() => void attempt(() => ipc.copyText(v), `Copied ${v}`)}>
          <span className="w-8 text-xs text-soft uppercase">{name}</span><span className="font-mono">{v}</span><Copy size={13} className="ml-auto text-soft" /></button></li>
      ))}</ul>}
    </div>
  );
}

function FileList({ d }: { d: EntryDetail }) {
  return (
    <ul className="p-2">
      {d.files.map((f) => {
        const Icon = !f.exists ? FileWarning : f.isDir ? Folder : FileText;
        return (
          <li key={f.path} className="flex items-center gap-3 rounded-md px-2 py-2 hover:bg-hover">
            <Icon size={17} className={f.exists ? "text-soft" : "text-danger"} />
            <div className="min-w-0 flex-1"><p className="truncate">{f.path.split(/[\\/]/).filter(Boolean).pop()}</p><p className="selectable truncate text-xs text-soft">{f.exists ? f.path : `Moved or deleted: ${f.path}`}</p></div>
            {f.exists && !f.isDir && <span className="text-xs text-soft">{bytes(f.size)}</span>}
            {f.exists && <IconButton icon={FolderSearch} label="Show in folder" onClick={() => void attempt(() => ipc.revealFile(f.path))} />}
          </li>
        );
      })}
    </ul>
  );
}
