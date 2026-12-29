import { Laptop, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ago } from "../lib/format";
import { ipc } from "../lib/ipc";
import type { Device, SyncStatus } from "../lib/types";
import { attempt, toast, useStore } from "../store";
import { Setting, Toggle } from "./SettingsView";
import { Button, Confirm, cx, Dialog, Field, Input } from "./ui";

export function describeSync(s: SyncStatus): string {
  switch (s.state) {
    case "signedOut": return "Not signed in";
    case "paused": return "Sync is off";
    case "syncing": return "Syncing";
    case "offline": return s.pending ? `Offline, ${s.pending.toLocaleString()} waiting` : "Offline";
    case "error": return "Sync needs attention";
    case "idle": return s.pending ? `${s.pending.toLocaleString()} waiting` : s.lastSync ? `Synced ${ago(s.lastSync)}` : "Ready";
  }
}

export function SyncSettings() { return useStore((s) => s.sync.state) === "signedOut" ? <SignIn /> : <Account />; }

function SignIn() {
  const message = useStore((s) => s.sync.message);
  const [create, setCreate] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState({ server: localStorage.getItem("server") ?? "", email: "", password: "", repeat: "" });
  const bind = (name: keyof typeof form) => ({ value: form[name], required: true, onChange: (e: { target: { value: string } }) => setForm({ ...form, [name]: e.target.value }) });
  const submit = async () => {
    if (create && form.password !== form.repeat) return setError("The two passwords are different.");
    setBusy(true); setError(null);
    try { await ipc.signIn(form.server, form.email, form.password, create); localStorage.setItem("server", form.server); toast("Signed in"); }
    catch (e) { setError(String(e)); setBusy(false); }
  };
  return (
    <form className="grid max-w-md gap-4 py-2" onSubmit={(e) => { e.preventDefault(); void submit(); }}>
      <p className="text-soft">Sync is optional. ClipStack works fully without it. What you sync is encrypted on this device first, and the server cannot read it.</p>
      {message && <p className="rounded-md bg-marked px-3 py-2">{message}</p>}
      <Field label="Server address" hint="Your own ClipStack sync server"><Input type="url" placeholder="https://sync.example.com" {...bind("server")} /></Field>
      <Field label="Email"><Input type="email" autoComplete="username" {...bind("email")} /></Field>
      <Field label="Password" hint={create ? "At least 10 characters. It cannot be reset: without it, synced data cannot be read." : undefined}><Input type="password" minLength={create ? 10 : undefined} autoComplete={create ? "new-password" : "current-password"} {...bind("password")} /></Field>
      {create && <Field label="Repeat password"><Input type="password" autoComplete="new-password" {...bind("repeat")} /></Field>}
      {error && <p role="alert" className="text-danger">{error}</p>}
      <div className="flex items-center gap-2"><Button type="submit" variant="primary" busy={busy}>{create ? "Create account" : "Sign in"}</Button><Button variant="ghost" onClick={() => { setCreate(!create); setError(null); }}>{create ? "I have an account" : "Create an account"}</Button></div>
    </form>
  );
}

function Account() {
  const { sync, settings } = useStore();
  const [devices, setDevices] = useState<Device[] | null>(null);
  const [ask, setAsk] = useState<"signout" | "delete" | "password" | Device | null>(null);
  const load = useCallback(() => ipc.devices().then(setDevices, () => setDevices(null)), []);
  useEffect(() => { void load(); }, [load, sync.lastSync]);
  const off = !settings.syncEnabled;
  return (
    <>
      <Setting title={sync.email ?? ""} hint={sync.server}><span className="flex items-center gap-2"><Button icon={RefreshCw} busy={sync.state === "syncing"} disabled={off} onClick={() => void ipc.syncNow()}>Sync now</Button><Button onClick={() => setAsk("signout")}>Sign out</Button></span></Setting>
      <p role="status" className={cx("border-b border-line py-3", (sync.state === "error" || sync.state === "offline") && "text-danger")}>{describeSync(sync)}{sync.message && `. ${sync.message}`}</p>
      <Toggle name="syncEnabled" title="Sync this device" hint="When off, new entries stay on this device." />
      <h3 className="pt-6 pb-1 font-semibold">What to sync</h3>
      <p className="pb-1 text-xs text-soft">Applies to what you copy from now on. Secrets and copied files never sync.</p>
      <Toggle name="syncText" title="Text" disabled={off} /><Toggle name="syncLinks" title="Links" disabled={off} /><Toggle name="syncCode" title="Code and commands" disabled={off} />
      <Toggle name="syncImages" title="Images" disabled={off} /><Toggle name="syncSnippets" title="Snippets" disabled={off} /><Toggle name="syncCollections" title="Collections" disabled={off} />
      <Setting title="Earlier history" hint="Upload what is already on this device, using the choices above."><Button disabled={off} onClick={() => void attempt(async () => { const n = await ipc.syncExisting(); toast(`${n.toLocaleString()} ${n === 1 ? "entry" : "entries"} added to sync`); })}>Sync it too</Button></Setting>
      <h3 className="pt-6 pb-1 font-semibold">Devices</h3>
      {devices ? devices.map((d) => (
        <div key={d.id} className="flex items-center gap-3 border-b border-line py-2.5"><Laptop size={17} className="text-soft" /><div className="min-w-0 flex-1"><p className="truncate font-medium">{d.name}{d.current && <span className="font-normal text-soft"> (this device)</span>}</p><p className="text-xs text-soft">{d.platform}, active {ago(d.last_seen_at)}</p></div>{!d.current && <Button variant="danger" onClick={() => setAsk(d)}>Remove</Button>}</div>
      )) : <p className="py-2 text-soft">The device list is not available right now.</p>}
      <h3 className="pt-6 pb-1 font-semibold">Account</h3>
      <Setting title="Password" hint="Changing it signs out your other devices."><Button onClick={() => setAsk("password")}>Change password</Button></Setting>
      <div className="pt-6"><Button variant="danger" onClick={() => setAsk("delete")}>Delete account and synced data</Button></div>
      {ask === "password" && <PasswordDialog onClose={() => setAsk(null)} onDone={() => { setAsk(null); toast("Password changed"); void load(); }} />}
      {ask === "signout" && <Confirm title="Sign out?" action="Sign out" body="Your history stays on this device and stops syncing." onClose={() => setAsk(null)} onConfirm={() => void attempt(ipc.signOut, "Signed out")} />}
      {ask === "delete" && <Confirm title="Delete your account?" action="Delete account" body="Everything stored on the sync server is erased and all devices are signed out. History on each device stays. This cannot be undone." onClose={() => setAsk(null)} onConfirm={() => void attempt(ipc.deleteAccount, "Account deleted")} />}
      {ask && typeof ask === "object" && <Confirm title={`Remove ${ask.name}?`} action="Remove device" body="It is signed out and stops receiving new entries. What it already has stays on it." onClose={() => setAsk(null)} onConfirm={() => void attempt(() => ipc.revokeDevice(ask.id), "Device removed").then(load)} />}
    </>
  );
}

function PasswordDialog({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
  const [form, setForm] = useState({ current: "", next: "", repeat: "" });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const bind = (name: keyof typeof form) => ({ type: "password", value: form[name], required: true, onChange: (e: { target: { value: string } }) => setForm({ ...form, [name]: e.target.value }) });
  const submit = async () => {
    if (form.next !== form.repeat) return setError("The two new passwords are different.");
    setBusy(true); setError(null);
    try { await ipc.changePassword(form.current, form.next); onDone(); }
    catch (e) { setError(String(e)); setBusy(false); }
  };
  return (
    <Dialog title="Change password" onClose={onClose}>
      <form className="grid gap-4 p-4" onSubmit={(e) => { e.preventDefault(); void submit(); }}>
        <Field label="Current password"><Input autoFocus autoComplete="current-password" {...bind("current")} /></Field>
        <Field label="New password" hint="At least 10 characters. It cannot be reset."><Input minLength={10} autoComplete="new-password" {...bind("next")} /></Field>
        <Field label="Repeat new password"><Input autoComplete="new-password" {...bind("repeat")} /></Field>
        <p className="text-soft">Your other devices are signed out and need the new password. Synced data stays as it is.</p>
        {error && <p role="alert" className="text-danger">{error}</p>}
        <div className="flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button type="submit" variant="primary" busy={busy}>Change password</Button></div>
      </form>
    </Dialog>
  );
}
