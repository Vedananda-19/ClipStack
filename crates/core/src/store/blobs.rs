//! Image files: `images/<hash>.png` and `thumbs/<hash>.png`, one per distinct picture.
use super::Store;
use crate::crypto::digest;
use crate::error::{Error, Result};
use crate::model::Pixels;
use image::{codecs::png::PngEncoder, imageops::FilterType, ExtendedColorType, ImageEncoder, ImageReader, Limits, RgbaImage};
use rusqlite::Connection;
use std::collections::HashSet;
use std::io::Cursor;
use std::path::PathBuf;

const THUMB_WIDTH: u32 = 480;
const THUMB_HEIGHT: u32 = 320;

pub fn encode_png(p: &Pixels) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out).write_image(&p.rgba, p.width, p.height, ExtendedColorType::Rgba8)?;
    Ok(out)
}

/// Decodes PNG or BMP with a memory limit, since images can come from untrusted apps.
pub fn decode_png(bytes: &[u8]) -> Result<Pixels> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(400 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode()?.into_rgba8();
    Ok(Pixels { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

pub(super) fn image_digest(p: &Pixels) -> [u8; 32] {
    digest("image", &[&p.width.to_le_bytes(), &p.height.to_le_bytes(), &p.rgba])
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Store {
    pub fn image_path(&self, hash: &str, thumb: bool) -> Option<PathBuf> {
        // The hash can come from a URL, so it must not be able to name another path.
        is_hash(hash).then(|| self.dir.join(if thumb { "thumbs" } else { "images" }).join(format!("{hash}.png")))
    }

    pub fn image_bytes(&self, hash: &str, thumb: bool) -> Result<Vec<u8>> {
        Ok(std::fs::read(self.image_path(hash, thumb).ok_or(Error::NotFound)?)?)
    }

    pub(super) fn save_image(&self, hash: &str, pixels: &Pixels, png: &[u8]) -> Result<()> {
        let (full, thumb) = (self.image_path(hash, false).ok_or(Error::NotFound)?, self.image_path(hash, true).ok_or(Error::NotFound)?);
        if !full.exists() {
            let partial = full.with_extension("tmp");
            std::fs::write(&partial, png)?;
            std::fs::rename(partial, full)?;
        }
        if !thumb.exists() {
            let small = if pixels.width > THUMB_WIDTH || pixels.height > THUMB_HEIGHT {
                let img = RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba.clone())
                    .ok_or_else(|| Error::invalid("The image data is incomplete."))?;
                let scale = (THUMB_WIDTH as f32 / pixels.width as f32).min(THUMB_HEIGHT as f32 / pixels.height as f32);
                let (w, h) = ((pixels.width as f32 * scale).max(1.0) as u32, (pixels.height as f32 * scale).max(1.0) as u32);
                let t = image::imageops::resize(&img, w, h, FilterType::Triangle);
                encode_png(&Pixels { width: w, height: h, rgba: t.into_raw() })?
            } else {
                png.to_vec()
            };
            std::fs::write(thumb, small)?;
        }
        Ok(())
    }

    /// Call after the rows are gone and committed.
    pub(super) fn drop_unused_blobs(&self, c: &Connection, hashes: &[String]) -> Result<()> {
        for hash in hashes {
            let used: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM entries WHERE blob_hash = ?1)", [hash], |r| r.get(0))?;
            if !used {
                for thumb in [false, true] {
                    if let Some(p) = self.image_path(hash, thumb) {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }
        Ok(())
    }

    /// Removes image files left behind by a crash.
    pub(super) fn sweep_blobs(&self) -> Result<()> {
        let c = self.write();
        let mut stmt = c.prepare("SELECT blob_hash FROM entries WHERE blob_hash IS NOT NULL")?;
        let used: HashSet<String> = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for sub in ["images", "thumbs"] {
            for file in std::fs::read_dir(self.dir.join(sub))?.flatten() {
                let path = file.path();
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if is_hash(stem) && !used.contains(stem) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Ok(())
    }

    pub(super) fn image_disk_usage(&self) -> u64 {
        ["images", "thumbs"].iter()
            .filter_map(|s| std::fs::read_dir(self.dir.join(s)).ok())
            .flat_map(|d| d.flatten())
            .filter_map(|f| f.metadata().ok())
            .map(|m| m.len())
            .sum()
    }
}
