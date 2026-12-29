//! Optional text expansion. A low-level keyboard hook keeps the last few typed
//! characters in memory and compares them with snippet triggers. Nothing typed is
//! stored, logged or sent anywhere, and the hook exists only while the feature is on.
use crate::{clipboard, input, state::AppState};
use clipstack_core::model::Clip;
use std::sync::{mpsc, Arc, Mutex, OnceLock, RwLock};
use std::{thread, time::Duration};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Trigger { text: Vec<char>, snippet: String }
#[derive(Default)]
struct Typed { chars: Vec<char>, window: isize }

static TRIGGERS: RwLock<Vec<Trigger>> = RwLock::new(Vec::new());
static TYPED: Mutex<Typed> = Mutex::new(Typed { chars: Vec::new(), window: 0 });
static FOUND: OnceLock<mpsc::Sender<(usize, String)>> = OnceLock::new();
static HOOK_THREAD: Mutex<Option<u32>> = Mutex::new(None);
const MEMORY: usize = 40;

/// Matches the settings and snippets: installs, updates or removes the hook.
pub fn refresh(state: &Arc<AppState>) {
    let on = state.settings().text_expansion;
    let triggers: Vec<Trigger> = if on {
        state.store.snippets().unwrap_or_default().into_iter().filter(|s| !s.trigger.is_empty())
            .map(|s| Trigger { text: s.trigger.chars().take(MEMORY).collect(), snippet: s.id }).collect()
    } else { Vec::new() };
    let needed = !triggers.is_empty();
    *TRIGGERS.write().unwrap() = triggers;

    FOUND.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(usize, String)>();
        let state = state.clone();
        thread::spawn(move || for (len, id) in rx { expand(&state, len, &id) });
        tx
    });
    let mut running = HOOK_THREAD.lock().unwrap();
    match (*running, needed) {
        (None, true) => {
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || unsafe {
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0);
                let _ = tx.send(hook.is_ok().then(|| GetCurrentThreadId()));
                let Ok(hook) = hook else { return };
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
                let _ = UnhookWindowsHookEx(hook);
            });
            *running = rx.recv().ok().flatten();
        }
        (Some(id), false) => {
            unsafe { let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)); }
            *running = None;
            TYPED.lock().unwrap().chars.clear();
        }
        _ => {}
    }
}

fn expand(state: &AppState, typed: usize, id: &str) {
    let Ok(text) = state.store.use_snippet(id) else { return };
    // Let the last character of the trigger reach the app before deleting it.
    thread::sleep(Duration::from_millis(30));
    input::backspace(typed);
    if text.chars().count() <= 200 && !text.contains(['\n', '\t']) {
        input::type_text(&text);
        return;
    }
    // Typed line breaks would press Enter, which sends the message in chat apps. Paste instead.
    let before = clipboard::read(None).ok();
    if clipboard::write(&Clip { text: Some(text), concealed: true, ..Clip::default() }).is_ok() {
        thread::sleep(Duration::from_millis(30));
        input::paste();
        thread::sleep(Duration::from_millis(400));
        if let Some(clip) = before.filter(|c| !c.concealed) { let _ = clipboard::write(&clip); }
    }
}

// Windows removes hooks that are slow, so this only updates a short buffer.
unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != input::OWN_KEYS { track(k); }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe fn track(k: &KBDLLHOOKSTRUCT) {
    let Ok(mut typed) = TYPED.try_lock() else { return };
    let vk = VIRTUAL_KEY(k.vkCode as u16);
    let window = input::foreground();
    if window != typed.window || window == 0 {
        typed.chars.clear();
        typed.window = window;
        if window == 0 { return; }
    }
    let down = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
    if [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU].contains(&vk) { return; }
    if vk == VK_BACK { typed.chars.pop(); return; }
    let (ctrl, alt) = (down(VK_CONTROL), down(VK_MENU));
    // Ctrl and Alt together are AltGr, which types characters on many layouts.
    if ctrl != alt || down(VK_LWIN) || down(VK_RWIN) { typed.chars.clear(); return; }

    let mut keys = [0u8; 256];
    for (v, on) in [(VK_SHIFT, down(VK_SHIFT)), (VK_CONTROL, ctrl), (VK_MENU, alt)] { if on { keys[v.0 as usize] = 0x80; } }
    keys[VK_CAPITAL.0 as usize] = (GetKeyState(VK_CAPITAL.0 as i32) & 1) as u8;
    let layout = GetKeyboardLayout(GetWindowThreadProcessId(HWND(window as *mut _), None));
    let mut buf = [0u16; 8];
    // Flag 4: do not disturb the keyboard state, so accents typed with dead keys still work.
    let n = ToUnicodeEx(k.vkCode, k.scanCode, &keys, &mut buf, 4, Some(layout));
    let chars: Vec<char> = char::decode_utf16(buf[..n.max(0) as usize].iter().copied()).flatten().collect();
    if chars.is_empty() || chars.iter().any(|c| c.is_control()) { typed.chars.clear(); return; }
    typed.chars.extend(chars);
    let extra = typed.chars.len().saturating_sub(MEMORY);
    typed.chars.drain(..extra);

    let Ok(triggers) = TRIGGERS.try_read() else { return };
    if let Some(t) = triggers.iter().find(|t| typed.chars.ends_with(&t.text)) {
        if let Some(tx) = FOUND.get() { let _ = tx.send((t.text.len(), t.snippet.clone())); }
        typed.chars.clear();
    }
}
