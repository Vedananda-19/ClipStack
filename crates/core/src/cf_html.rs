//! The Windows "HTML Format" clipboard envelope: a text header whose byte
//! offsets point at the copied fragment.

const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

pub fn decode(raw: &[u8]) -> Option<String> {
    let offset = |name: &str| -> Option<usize> {
        let head = &raw[..raw.len().min(1024)];
        let head = String::from_utf8_lossy(head);
        let at = head.find(name)? + name.len();
        let digits: String = head[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse().ok()
    };
    let (start, end) = (offset("StartFragment:")?, offset("EndFragment:")?);
    let html = String::from_utf8_lossy(raw.get(start..end.min(raw.len()))?);
    let html = html.trim_matches('\0').trim();
    (!html.is_empty()).then(|| html.to_string())
}

pub fn encode(fragment: &str) -> Vec<u8> {
    let header = |a: usize, b: usize, c: usize, d: usize| {
        format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n")
    };
    let base = header(0, 0, 0, 0).len();
    let open = format!("<html><body>{START}");
    let close = format!("{END}</body></html>");
    let start = base + open.len();
    let end = start + fragment.len();
    let mut out = header(base, end + close.len(), start, end).into_bytes();
    out.extend_from_slice(open.as_bytes());
    out.extend_from_slice(fragment.as_bytes());
    out.extend_from_slice(close.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_multibyte_text() {
        let html = "<b>héllo → 世界</b>";
        assert_eq!(decode(&encode(html)).as_deref(), Some(html));
    }

    #[test]
    fn rejects_bad_offsets() {
        assert_eq!(decode(b"StartFragment:0000000900\r\nEndFragment:0000000100\r\n"), None);
        assert_eq!(decode(b"garbage"), None);
    }
}
