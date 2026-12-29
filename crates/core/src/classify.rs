//! Guesses what a piece of copied text is. Order matters: the most specific
//! checks run first, and anything uncertain stays plain text.
use crate::model::{Kind, Meta};
use regex::Regex;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());
    };
}

re!(COLOR, r"(?i)^(#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})|(rgb|hsl)a?\(\s*[\d.]+(deg|%)?[\s,]+[\d.]+%?[\s,]+[\d.]+%?([\s,/]+[\d.]+%?)?\s*\)|oklch\([^)]{5,40}\))$");
re!(EMAIL, r"(?i)^(mailto:)?[a-z0-9._%+-]+@[a-z0-9-]+(\.[a-z0-9-]+)*\.[a-z]{2,}$");
re!(PHONE, r"^\+?[\d\s().-]{10,22}$");
re!(DATE_OR_IP, r"^(\d{4}[-./ ]\d{1,2}[-./ ]\d{1,2}|\d{1,3}(\.\d{1,3}){3})");
re!(URL, r"(?i)^((https?|ftp|file|ws|wss)://\S+|www\.\S+\.\S+|([a-z0-9-]+\.)+(com|org|net|io|dev|app|ai|co|edu|gov|in|uk)(/\S*)?)$");
re!(SQL, r"(?i)^\s*(insert\s+into\s+\S+|update\s+\S+\s+set\s+\S+\s*=|delete\s+from\s+\S+\s*(where\b|;|$)|create\s+(or\s+replace\s+)?(unique\s+)?(table|index|view|function|trigger|database)\s+\S+|alter\s+table\s+\S+|drop\s+(table|index|view|database)\s+\S+|with\s+\w+\s+as\s*\()");
re!(SELECT, r"(?is)^\s*select\s.+?\sfrom\s+\S+");
re!(SELECT_HINT, r"(?i)(select\s+(\*|distinct|count\()|;\s*$|\b(where|join|group by|order by|limit)\b\s*\S*\s*[\w.]*\s*[=<>\d]|,)|SELECT");
re!(RICH, r"(?i)<(b|strong|i|em|u|table|ul|ol|li|h[1-6]|a|img|blockquote|mark)[\s>]");

const COMMANDS: &[&str] = &[
    "git", "npm", "npx", "pnpm", "yarn", "bun", "docker", "docker-compose", "kubectl", "helm", "cargo", "rustup",
    "pip", "pip3", "python", "python3", "node", "deno", "curl", "wget", "ssh", "scp", "rsync", "sudo", "apt", "apt-get",
    "brew", "winget", "choco", "chmod", "chown", "mkdir", "systemctl", "terraform", "aws", "gcloud", "az", "gh", "cd",
    "ls", "grep", "sed", "awk", "tar", "psql", "ffmpeg", "dotnet", "flutter", "adb", "powershell", "iverilog",
];
/// Real commands that are also everyday English words: these need extra evidence.
const AMBIGUOUS: &[&str] = &["make", "go", "find", "cat", "kill", "echo", "touch", "head", "tail", "sort", "less", "man", "which", "set", "export", "source"];
const ENGLISH: &[&str] = &["is", "are", "was", "has", "and", "or", "the", "a", "an", "to", "can", "will", "for", "in", "of", "on", "that", "this", "with", "does"];

re!(SHELL_HINT, r"(\s--?[a-zA-Z]|\s\|\s|\s&&\s|[~./\\]\S*/|\$\w|=)");
re!(CMDLET, r"^(Get|Set|New|Remove|Start|Stop|Invoke|Test|Add|Import|Export|Select|Where|Install)-[A-Z]\w+");

struct Lang { name: &'static str, signals: Vec<Regex> }

static LANGS: LazyLock<Vec<Lang>> = LazyLock::new(|| {
    let l = |name, signals: &[&str]| Lang { name, signals: signals.iter().map(|p| Regex::new(p).unwrap()).collect() };
    vec![
        l("rust", &[r"\bfn\s+\w+\s*[<(]", r"\blet\s+(mut\s+)?\w+\s*(:|=)", r"\bimpl\b.*\{", r"->\s*(Result|Option|Self|&|\w+)\b.*\{", r"\b(pub|use)\s+\w+(::|\s+\w+)", r"\w+!\(", r"#\[\w+"]),
        l("typescript", &[r"\b(interface|type)\s+\w+\s*(=|\{)", r":\s*(string|number|boolean|void|unknown)\b", r"\bimport\s+.*\sfrom\s+['\x22]", r"\bconst\s+\w+\s*(:|=)", r"=>\s*[\{(\w]", r"\bexport\s+(const|function|default|type|interface)\b"]),
        l("javascript", &[r"\b(const|let|var)\s+[\w{\[]", r"=>\s*[\{(\w]", r"\bfunction\s*\w*\s*\(", r"\bconsole\.\w+\(", r"\brequire\(['\x22]", r"\bimport\s+.*\sfrom\s+['\x22]", r"\b(document|window)\.\w+"]),
        l("python", &[r"(?m)^\s*def\s+\w+\(.*\).*:\s*$", r"(?m)^\s*(from\s+[\w.]+\s+)?import\s+[\w.]+", r"(?m)^\s*(if|for|while|with|try|elif|else|class)\b.*:\s*$", r"\bself\.\w+", r"\bprint\(", r"__\w+__"]),
        l("java", &[r"\bpublic\s+(static\s+)?(class|void|final|\w+)\s+\w+", r"\bSystem\.out\.", r"\bprivate\s+(final\s+)?\w+\s+\w+", r"\bnew\s+\w+(<.*>)?\(", r"(?m)^import\s+java"]),
        l("c", &[r"(?m)^\s*#include\s*[<\x22]", r"\b(int|void|char|float|double)\s+\*?\w+\s*\(", r"\bprintf\(", r"\bstd::\w+", r"\b(int|char|float|double)\s+\w+\s*(=|;|\[)", r"(?m)^\s*#define\s"]),
        l("go", &[r"(?m)^package\s+\w+\s*$", r"\bfunc\s+(\(\w+\s+\*?\w+\)\s*)?\w+\(", r":=\s", r"\bfmt\.\w+\("]),
        l("verilog", &[r"\bmodule\s+\w+\s*(#\s*)?\(", r"\balways(_ff|_comb)?\s*@?", r"\b(posedge|negedge)\s+\w+", r"\b(reg|wire|logic)\s*(\[|\w)", r"\bendmodule\b", r"\bassign\s+\w+"]),
        l("html", &[r"(?i)<!doctype\s+html", r"(?i)<(html|head|body|div|span|script|section|p|a|ul|table|button|input)\b[^>]*>", r"(?i)</(html|head|body|div|span|script|section|p|a|ul|table|button)>"]),
        l("css", &[r"(?m)^\s*[.#]?[\w-]+(\s*[,>:]\s*[.#]?[\w-]+)*\s*\{\s*$", r"(?m)^\s*[\w-]+\s*:\s*[^;{}]+;\s*$", r"@(media|import|keyframes|apply)\b"]),
        l("yaml", &[r"(?m)^---\s*$", r"(?m)^\w[\w-]*:\s*$\n\s+(-\s+)?\w[\w-]*:", r"(?m)^\s+-\s+\w[\w-]*:\s"]),
    ]
});

pub fn language(text: &str) -> Option<&'static str> {
    let sample = head(text, 8_000);
    let score = |l: &Lang| l.signals.iter().filter(|r| r.is_match(sample)).count();
    let mut best: Option<(&'static str, usize)> = None;
    for l in LANGS.iter() {
        let s = score(l);
        if s > best.map_or(1, |b| b.1) {
            best = Some((l.name, s));
        }
    }
    best.map(|b| b.0)
}

fn is_command(t: &str) -> bool {
    if t.lines().count() > 6 {
        return false;
    }
    if t.starts_with("$ ") || CMDLET.is_match(t) {
        return true;
    }
    let mut words = t.split_whitespace();
    let Some(first) = words.next() else { return false };
    let Some(second) = words.next() else { return false };
    if ENGLISH.contains(&second.to_lowercase().as_str()) {
        return false;
    }
    COMMANDS.contains(&first) || (AMBIGUOUS.contains(&first) && SHELL_HINT.is_match(t))
}

pub fn classify(text: &str, html: Option<&str>) -> (Kind, Meta) {
    let t = text.trim();
    let mut meta = Meta {
        lines: text.lines().count() as u32,
        words: text.split_whitespace().count() as u32,
        chars: text.chars().count() as u32,
        has_rich: html.is_some_and(|h| RICH.is_match(h)),
        ..Meta::default()
    };
    let one_line = !t.contains('\n');
    let digits = t.bytes().filter(u8::is_ascii_digit).count();

    let kind = if one_line && t.len() < 60 && COLOR.is_match(t) {
        Kind::Color
    } else if one_line && t.len() < 255 && EMAIL.is_match(t) {
        Kind::Email
    } else if one_line && t.len() < 8_192 && URL.is_match(t) {
        Kind::Url
    } else if one_line && PHONE.is_match(t) && (10..=15).contains(&digits)
        && !DATE_OR_IP.is_match(t) && t.bytes().any(|b| !b.is_ascii_digit()) {
        Kind::Phone
    } else if t.starts_with(['{', '[']) && serde_json::from_str::<serde::de::IgnoredAny>(t).is_ok() {
        Kind::Json
    } else if SQL.is_match(t) || (SELECT.is_match(t) && SELECT_HINT.is_match(t)) {
        Kind::Sql
    } else if is_command(t) {
        Kind::Command
    } else if let Some(lang) = language(t) {
        meta.language = Some(lang.into());
        Kind::Code
    } else if meta.has_rich {
        Kind::Rich
    } else {
        Kind::Text
    };
    (kind, meta)
}

/// The first `max` bytes, cut at a character boundary.
pub fn head(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A short preview: leading blank lines and trailing space removed, tabs narrowed.
pub fn preview(text: &str) -> String {
    let start = head(text.trim_start_matches(['\r', '\n']), 4_000);
    let lines: Vec<String> = start.lines().filter(|l| !l.trim().is_empty()).take(6)
        .map(|l| l.trim_end().replace('\t', "  ")).collect();
    let indent = lines.iter().map(|l| l.len() - l.trim_start_matches(' ').len()).min().unwrap_or(0);
    let joined = lines.iter().map(|l| &l[indent..]).collect::<Vec<_>>().join("\n");
    joined.chars().take(400).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(t: &str) -> Kind { classify(t, None).0 }

    #[test]
    fn recognises_each_kind() {
        for (text, want) in [
            ("https://example.com/a?b=1", Kind::Url),
            ("github.com/tauri-apps/tauri", Kind::Url),
            ("person@example.co.uk", Kind::Email),
            ("+1 (415) 555-0132", Kind::Phone),
            ("#ff8800", Kind::Color),
            ("rgb(12, 34, 56)", Kind::Color),
            (r#"{"a": [1, 2]}"#, Kind::Json),
            ("SELECT id, name FROM users WHERE id = 4", Kind::Sql),
            ("update users set name = 'x' where id = 2", Kind::Sql),
            ("git commit -m \"fix\"", Kind::Command),
            ("$ ls", Kind::Command),
            ("Get-ChildItem -Recurse", Kind::Command),
            ("find . -name '*.rs'", Kind::Command),
            ("fn main() {\n    let x = 1;\n    println!(\"{x}\");\n}", Kind::Code),
            ("module adder(input a, output b);\n  assign b = a;\nendmodule", Kind::Code),
        ] {
            assert_eq!(kind(text), want, "{text}");
        }
    }

    #[test]
    fn everyday_text_is_not_misread() {
        for text in [
            "make sure to call them", "go to the shop", "find the keys", "git is a version control system",
            "Please select one from the list", "2026-12-24", "192.168.100.200", "1234567890", "[see notes]",
            "Meeting: 10:30 tomorrow", "e.g. this one", "Let me know what you think.",
        ] {
            assert_eq!(kind(text), Kind::Text, "{text}");
        }
    }

    #[test]
    fn language_is_detected() {
        assert_eq!(language("def f(x):\n    return self.y\nimport os"), Some("python"));
        assert_eq!(language("import { a } from 'b';\nexport const c: string = a;"), Some("typescript"));
        assert_eq!(language("module m(input clk);\nalways @(posedge clk) q <= d;\nendmodule"), Some("verilog"));
    }

    #[test]
    fn preview_handles_multibyte_and_indentation() {
        assert_eq!(preview("\n\n    a\n      b\n"), "a\n  b");
        assert_eq!(preview(&"世".repeat(5_000)).chars().count(), 400);
    }
}
