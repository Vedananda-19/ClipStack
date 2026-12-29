//! Simulated key presses, used only for "paste into the previous app" and text expansion.
#[cfg(windows)]
mod imp {
    use std::mem::size_of;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow};

    /// Marks our own key presses so that text expansion never reacts to them.
    pub const OWN_KEYS: usize = 0x434C_4950;

    fn key(vk: VIRTUAL_KEY, unicode: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: unicode, dwFlags: flags, time: 0, dwExtraInfo: OWN_KEYS } } }
    }
    fn tap(vk: VIRTUAL_KEY) -> [INPUT; 2] { [key(vk, 0, KEYBD_EVENT_FLAGS(0)), key(vk, 0, KEYEVENTF_KEYUP)] }
    fn send(keys: &[INPUT]) { unsafe { SendInput(keys, size_of::<INPUT>() as i32); } }

    /// Keys the user is still holding from a shortcut would turn Ctrl+V into something else.
    fn release_modifiers() {
        let held: Vec<INPUT> = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter()
            .filter(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0).map(|k| key(k, 0, KEYEVENTF_KEYUP)).collect();
        if !held.is_empty() { send(&held); }
    }
    pub fn paste() {
        release_modifiers();
        let v = tap(VK_V);
        send(&[key(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0)), v[0], v[1], key(VK_CONTROL, 0, KEYEVENTF_KEYUP)]);
    }
    pub fn backspace(n: usize) {
        release_modifiers();
        send(&(0..n).flat_map(|_| tap(VK_BACK)).collect::<Vec<_>>());
    }
    pub fn type_text(text: &str) {
        let keys: Vec<INPUT> = text.encode_utf16()
            .flat_map(|u| [key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE), key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]).collect();
        send(&keys);
    }
    /// The window in front, unless it is one of ours.
    pub fn foreground() -> isize {
        unsafe {
            let w = GetForegroundWindow();
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            if pid == std::process::id() { 0 } else { w.0 as isize }
        }
    }
    pub fn activate(window: isize) {
        if window != 0 { unsafe { let _ = SetForegroundWindow(HWND(window as *mut _)); } }
    }
}

#[cfg(not(windows))]
mod imp {
    use enigo::{Direction::*, Enigo, Key, Keyboard, Settings};
    fn with(f: impl FnOnce(&mut Enigo)) {
        match Enigo::new(&Settings::default()) { Ok(mut e) => f(&mut e), Err(e) => log::warn!("cannot simulate keys: {e}") }
    }
    pub fn paste() {
        let modifier = if cfg!(target_os = "macos") { Key::Meta } else { Key::Control };
        with(|e| { let _ = e.key(modifier, Press); let _ = e.key(Key::Unicode('v'), Click); let _ = e.key(modifier, Release); });
    }
    pub fn foreground() -> isize { 0 }
    pub fn activate(_window: isize) {}
}

pub use imp::*;
