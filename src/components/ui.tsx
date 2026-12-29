import { Loader2, X, type LucideIcon } from "lucide-react";
import { useEffect, useRef, type ButtonHTMLAttributes, type InputHTMLAttributes, type ReactNode, type SelectHTMLAttributes } from "react";
import { hotkeyParts } from "../lib/hotkey";
import { dismiss, useStore } from "../store";

export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "plain" | "ghost" | "danger"; icon?: LucideIcon; busy?: boolean };
export function Button({ variant = "plain", icon: Icon, busy, className, children, disabled, ...p }: ButtonProps) {
  return (
    <button
      type="button" {...p} disabled={disabled || busy}
      className={cx(
        "inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-md px-3 font-medium whitespace-nowrap transition-colors active:translate-y-px disabled:opacity-50",
        variant === "primary" && "bg-mark text-[#15181c] hover:brightness-95",
        variant === "plain" && "border border-line bg-raised hover:bg-hover",
        variant === "ghost" && "text-soft hover:bg-hover hover:text-ink",
        variant === "danger" && "border border-line bg-raised text-danger hover:bg-hover",
        className,
      )}
    >
      {busy ? <Loader2 size={15} className="animate-spin" /> : Icon && <Icon size={15} />}
      {children}
    </button>
  );
}

export function IconButton({ icon: Icon, label, active, className, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { icon: LucideIcon; label: string; active?: boolean }) {
  return (
    <button type="button" aria-label={label} title={label} aria-pressed={active} {...p}
      className={cx("grid size-7 shrink-0 place-items-center rounded-md transition-colors hover:bg-ink/10 disabled:opacity-40", active ? "text-ink" : "text-soft hover:text-ink", className)}>
      <Icon size={15} fill={active ? "var(--mark)" : "none"} />
    </button>
  );
}

const field = "rounded-md border border-line bg-canvas placeholder:text-soft/80";
export const Input = ({ className, ...p }: InputHTMLAttributes<HTMLInputElement>) => <input spellCheck={false} {...p} className={cx(field, "h-8 min-w-0 px-2.5", className)} />;
export const Select = ({ className, ...p }: SelectHTMLAttributes<HTMLSelectElement>) => <select {...p} className={cx(field, "h-8 min-w-0 px-2", className)} />;

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return <label className="grid content-start gap-1"><span className="font-medium">{label}</span>{children}{hint && <span className="text-xs text-soft">{hint}</span>}</label>;
}

export function Switch({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button type="button" role="switch" aria-checked={checked} aria-label={label} disabled={disabled} onClick={() => onChange(!checked)}
      className={cx("relative h-5 w-9 shrink-0 rounded-full border transition-colors disabled:opacity-40", checked ? "border-ink bg-ink" : "border-soft bg-transparent")}>
      <span className={cx("absolute top-[3px] left-[3px] size-3 rounded-full transition-transform", checked ? "translate-x-4 bg-mark" : "bg-soft")} />
    </button>
  );
}

export const Keys = ({ hotkey }: { hotkey: string }) => (
  <span className="inline-flex gap-1">{hotkeyParts(hotkey).map((k) => <kbd key={k} className="grid h-5 min-w-5 place-items-center rounded border border-line bg-raised px-1 font-sans text-[11px] text-soft">{k}</kbd>)}</span>
);

export function Dialog({ title, onClose, children, wide }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { const d = ref.current!; if (!d.open) d.showModal(); return () => d.close(); }, []);
  return (
    <dialog ref={ref} aria-label={title} onCancel={(e) => { e.preventDefault(); onClose(); }} onKeyDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => { if (e.target === ref.current) onClose(); }}
      className={cx("m-auto animate-pop rounded-xl border border-line bg-canvas p-0 text-ink shadow-2xl backdrop:animate-fade backdrop:bg-black/45", wide ? "h-[84vh] w-[min(1000px,92vw)]" : "w-[min(440px,92vw)]")}>
      <div className="flex h-full max-h-[90vh] flex-col">
        <header className="flex h-12 shrink-0 items-center justify-between border-b border-line pr-2.5 pl-4">
          <h2 className="text-sm font-semibold">{title}</h2>
          <IconButton icon={X} label="Close" onClick={onClose} />
        </header>
        <div className="min-h-0 flex-1 overflow-auto">{children}</div>
      </div>
    </dialog>
  );
}

export function Confirm({ title, body, action, onConfirm, onClose }: { title: string; body: ReactNode; action: string; onConfirm: () => void; onClose: () => void }) {
  return (
    <Dialog title={title} onClose={onClose}>
      <div className="grid gap-5 p-4">
        <div className="text-soft">{body}</div>
        <div className="flex justify-end gap-2"><Button onClick={onClose} autoFocus>Cancel</Button><Button variant="danger" onClick={() => { onClose(); onConfirm(); }}>{action}</Button></div>
      </div>
    </Dialog>
  );
}

export function Empty({ icon: Icon, title, children }: { icon: LucideIcon; title: string; children?: ReactNode }) {
  return (
    <div className="grid h-full place-content-center justify-items-center gap-2 p-8 text-center">
      <Icon size={26} strokeWidth={1.5} className="text-soft" />
      <p className="text-sm font-semibold">{title}</p>
      <div className="max-w-xs text-soft">{children}</div>
    </div>
  );
}

export function Toasts() {
  const toasts = useStore((s) => s.toasts);
  return (
    <div role="status" className="pointer-events-none fixed inset-x-0 bottom-4 z-50 grid justify-items-center gap-2">
      {toasts.map((t) => (
        <div key={t.id} className="pointer-events-auto flex min-h-9 max-w-[80vw] animate-pop items-center gap-3 rounded-lg bg-[#15181c] px-3.5 py-2 text-[#eceef0] shadow-lg ring-1 ring-white/10">
          {t.error && <span className="size-2 shrink-0 rounded-full bg-[#ff8a80]" />}
          <span>{t.text}</span>
          {t.undo && <button type="button" className="font-semibold text-mark hover:underline" onClick={t.undo}>Undo</button>}
          {t.error && <button type="button" aria-label="Dismiss" onClick={() => dismiss(t.id)}><X size={14} /></button>}
        </div>
      ))}
    </div>
  );
}
