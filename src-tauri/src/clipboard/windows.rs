use super::Result;
use clipboard_win::{options::NoClear, raw, Clipboard, Monitor};
use clipstack_core::{cf_html, model::Clip, store::{decode_png, encode_png}};
use std::{sync::LazyLock, thread::sleep, time::Duration};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const CF_UNICODETEXT: u32 = 13;
const CF_BITMAP: u32 = 2;
const CF_HDROP: u32 = 15;
const ATTEMPTS: usize = 12;

struct Formats { html: u32, rtf: u32, png: u32, origin: u32, exclude: u32, ignore: u32, history: u32, cloud: u32 }

static FORMATS: LazyLock<Formats> = LazyLock::new(|| {
    let f = |name| raw::register_format(name).map_or(0, |f| f.get());
    Formats {
        html: f("HTML Format"),
        rtf: f("Rich Text Format"),
        png: f("PNG"),
        origin: f("ClipStack.Origin"),
        // Published conventions that password managers use to stay out of clipboard history.
        exclude: f("ExcludeClipboardContentFromMonitorProcessing"),
        ignore: f("Clipboard Viewer Ignore"),
        history: f("CanIncludeInClipboardHistory"),
        cloud: f("CanUploadToCloudClipboard"),
    }
});

/// Calls `on_change` for each clipboard change that ClipStack did not make itself,
/// with the program file of the app that made it.
pub fn watch(mut on_change: impl FnMut(Option<String>)) -> Result<()> {
    let mut monitor = Monitor::new().map_err(|e| e.to_string())?;
    loop {
        match monitor.recv() {
            Ok(true) => {
                // Ask at once: short-lived programs are gone by the time the formats settle.
                let source = source_path();
                // Some apps write several formats in quick succession: wait for them to settle.
                sleep(Duration::from_millis(60));
                while let Ok(true) = monitor.try_recv() {}
                if !raw::is_format_avail(FORMATS.origin) {
                    on_change(source);
                }
            }
            Ok(false) => return Ok(()),
            Err(e) => {
                log::warn!("clipboard listener: {e}");
                sleep(Duration::from_millis(500));
            }
        }
    }
}

pub fn read(source_path: Option<String>) -> Result<Clip> {
    let source_app = source_path.as_deref().map(app_name);
    let _open = Clipboard::new_attempts(ATTEMPTS).map_err(|e| format!("The clipboard is busy: {e}"))?;
    let f = &*FORMATS;
    let bytes = |format: u32| {
        let mut out = Vec::new();
        (format != 0 && raw::is_format_avail(format) && raw::get_vec(format, &mut out).is_ok()).then_some(out)
    };
    let concealed = raw::is_format_avail(f.exclude) || raw::is_format_avail(f.ignore)
        || bytes(f.history).is_some_and(|v| v.len() >= 4 && v[..4] == [0; 4]);
    let mut clip = Clip { source_app, source_path, concealed, ..Clip::default() };
    if concealed {
        return Ok(clip);
    }
    if raw::is_format_avail(CF_HDROP) {
        let _ = raw::get_file_list(&mut clip.files);
        if !clip.files.is_empty() {
            return Ok(clip);
        }
    }
    if raw::is_format_avail(CF_UNICODETEXT) {
        let mut out = Vec::new();
        if raw::get_string(&mut out).is_ok() {
            clip.text = String::from_utf8(out).ok().map(|t| t.trim_end_matches('\0').replace("\r\n", "\n"));
        }
    }
    if clip.text.as_ref().is_some_and(|t| !t.trim().is_empty()) {
        clip.html = bytes(f.html).and_then(|b| cf_html::decode(&b));
        clip.rtf = bytes(f.rtf).map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').to_string());
    } else {
        // PNG first: it keeps transparency, which CF_BITMAP loses.
        clip.image = bytes(f.png).and_then(|b| decode_png(&b).ok()).or_else(|| {
            let mut bmp = Vec::new();
            (raw::is_format_avail(CF_BITMAP) && raw::get_bitmap(&mut bmp).is_ok()).then(|| decode_png(&bmp).ok()).flatten()
        });
    }
    Ok(clip)
}

pub fn write(clip: &Clip) -> Result<()> {
    // Encode before opening: other apps cannot use the clipboard while it is open.
    let image = clip.image.as_ref().map(|p| -> std::result::Result<_, String> {
        let png = encode_png(p).map_err(|e| e.to_string())?;
        // BMP has no reliable transparency, so flatten onto white for apps that only read bitmaps.
        let rgb: Vec<u8> = p.rgba.chunks_exact(4).flat_map(|c| {
            let a = c[3] as u32;
            [0, 1, 2].map(|i| ((c[i] as u32 * a + 255 * (255 - a)) / 255) as u8)
        }).collect();
        let mut bmp = Vec::new();
        image::codecs::bmp::BmpEncoder::new(&mut bmp).encode(&rgb, p.width, p.height, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
        Ok((png, bmp))
    }).transpose()?;

    let _open = Clipboard::new_attempts(ATTEMPTS).map_err(|e| format!("The clipboard is busy: {e}"))?;
    let f = &*FORMATS;
    let err = |e: clipboard_win::ErrorCode| format!("Could not write to the clipboard: {e}");
    raw::empty().map_err(err)?;
    // First, so a failure later on can never look like a copy made by another app.
    raw::set_without_clear(f.origin, &[1]).map_err(err)?;
    if clip.concealed {
        raw::set_without_clear(f.exclude, &[1]).map_err(err)?;
        raw::set_without_clear(f.history, &0u32.to_le_bytes()).map_err(err)?;
        raw::set_without_clear(f.cloud, &0u32.to_le_bytes()).map_err(err)?;
    }
    if let Some(t) = &clip.text {
        raw::set_string_with(&t.replace("\r\n", "\n").replace('\n', "\r\n"), NoClear).map_err(err)?;
    }
    if let Some(h) = &clip.html {
        raw::set_without_clear(f.html, &cf_html::encode(h)).map_err(err)?;
    }
    if let Some(r) = &clip.rtf {
        raw::set_without_clear(f.rtf, &[r.as_bytes(), b"\0"].concat()).map_err(err)?;
    }
    if !clip.files.is_empty() {
        raw::set_file_list_with(&clip.files, NoClear).map_err(err)?;
    }
    if let Some((png, bmp)) = &image {
        raw::set_without_clear(f.png, png).map_err(err)?;
        raw::set_bitmap_with(bmp, NoClear).map_err(err)?;
    }
    Ok(())
}

/// The app that owns the clipboard, or failing that the one in front.
/// Never ClipStack: its own writes are filtered out before this matters, so if it is
/// in front the real source is simply unknown.
fn source_path() -> Option<String> {
    unsafe {
        let of = |w: HWND| (!w.is_invalid()).then(|| process_path(w)).flatten();
        GetClipboardOwner().ok().and_then(of).or_else(|| of(GetForegroundWindow()))
    }
}

unsafe fn process_path(window: HWND) -> Option<String> {
    let mut pid = 0;
    GetWindowThreadProcessId(window, Some(&mut pid));
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(process);
    ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

/// "Visual Studio Code" rather than "Code.exe".
fn app_name(path: &str) -> String {
    let stem = path.rsplit('\\').next().unwrap_or(path);
    let stem = stem.strip_suffix(".exe").or_else(|| stem.strip_suffix(".EXE")).unwrap_or(stem);
    unsafe { file_description(path) }.filter(|d| (2..=40).contains(&d.chars().count())).unwrap_or_else(|| stem.to_string())
}

unsafe fn file_description(path: &str) -> Option<String> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let file = wide(path);
    let size = GetFileVersionInfoSizeW(PCWSTR(file.as_ptr()), None);
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    GetFileVersionInfoW(PCWSTR(file.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;
    let query = |key: &str| {
        let key = wide(key);
        let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
        (VerQueryValueW(data.as_ptr().cast(), PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() && len > 0 && !ptr.is_null()).then_some((ptr, len))
    };
    let (ptr, len) = query("\\VarFileInfo\\Translation")?;
    if len < 4 {
        return None;
    }
    let lang = std::ptr::read_unaligned(ptr as *const [u16; 2]);
    let (ptr, len) = query(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", lang[0], lang[1]))?;
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr as *const u16, len as usize));
    let text = text.trim_end_matches('\0').trim().to_string();
    (!text.is_empty()).then_some(text)
}
