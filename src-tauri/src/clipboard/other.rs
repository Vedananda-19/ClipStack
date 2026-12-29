//! macOS and Linux, through `arboard`. There is no change notification or private
//! marker here, so this polls and recognises ClipStack's own writes by content.
use super::Result;
use arboard::{Clipboard, ImageData};
use clipstack_core::{crypto::digest, model::{Clip, Pixels}};
use std::{path::PathBuf, sync::Mutex, thread::sleep, time::Duration};

static OWN: Mutex<Option<[u8; 32]>> = Mutex::new(None);

fn fingerprint(c: &Clip) -> [u8; 32] {
    let image = c.image.as_ref().map(|p| p.rgba.as_slice()).unwrap_or_default();
    digest("clip", &[c.text.as_deref().unwrap_or("").as_bytes(), c.files.join("\n").as_bytes(), image])
}

pub fn watch(mut on_change: impl FnMut(Option<String>)) -> Result<()> {
    let mut last = read(None).ok().map(|c| fingerprint(&c));
    loop {
        sleep(Duration::from_millis(500));
        let Ok(clip) = read(None) else { continue };
        let now = Some(fingerprint(&clip));
        if now != last {
            last = now;
            if *OWN.lock().unwrap_or_else(|e| e.into_inner()) != now {
                on_change(None); // these systems do not say which app copied
            }
        }
    }
}

pub fn read(_source_path: Option<String>) -> Result<Clip> {
    let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
    let mut clip = Clip::default();
    if let Ok(files) = cb.get().file_list() {
        clip.files = files.into_iter().map(|p| p.to_string_lossy().into_owned()).collect();
        if !clip.files.is_empty() {
            return Ok(clip);
        }
    }
    clip.text = cb.get_text().ok().filter(|t| !t.trim().is_empty());
    if clip.text.is_some() {
        clip.html = cb.get().html().ok();
    } else if let Ok(i) = cb.get_image() {
        clip.image = Some(Pixels { width: i.width as u32, height: i.height as u32, rgba: i.bytes.into_owned() });
    }
    Ok(clip)
}

pub fn write(clip: &Clip) -> Result<()> {
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(fingerprint(clip));
    let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
    let text = clip.text.clone().unwrap_or_default();
    if let Some(p) = &clip.image {
        cb.set_image(ImageData { width: p.width as usize, height: p.height as usize, bytes: p.rgba.as_slice().into() })
    } else if !clip.files.is_empty() {
        cb.set().file_list(&clip.files.iter().map(PathBuf::from).collect::<Vec<_>>())
    } else if let Some(h) = &clip.html {
        cb.set_html(h.as_str(), Some(text))
    } else {
        cb.set_text(text)
    }.map_err(|e| e.to_string())
}
