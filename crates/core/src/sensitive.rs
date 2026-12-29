//! Recognises secrets. False positives cost a little convenience (the entry
//! is masked and expires); false negatives leave a secret in history, so
//! known token formats are matched broadly.
use regex::{Regex, RegexSet};
use std::sync::LazyLock;

const FORMATS: &[(&str, &str)] = &[
    ("Private key", r"-----BEGIN [A-Z ]*PRIVATE KEY( BLOCK)?-----"),
    ("AWS access key", r"\b(AKIA|ASIA)[A-Z0-9]{16}\b"),
    ("GitHub token", r"\b(gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,})\b"),
    ("GitLab token", r"\bglpat-[A-Za-z0-9_-]{20,}"),
    ("Slack token", r"\bxox[abprs]-[A-Za-z0-9-]{10,}"),
    ("Stripe key", r"\b[sr]k_(live|test)_[A-Za-z0-9]{16,}"),
    ("Google API key", r"\bAIza[A-Za-z0-9_-]{35}"),
    ("Anthropic API key", r"\bsk-ant-[A-Za-z0-9_-]{20,}"),
    ("OpenAI API key", r"\bsk-(proj-)?[A-Za-z0-9_-]{32,}"),
    ("npm token", r"\bnpm_[A-Za-z0-9]{36}\b"),
    ("Access token (JWT)", r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}"),
    ("Bearer token", r"(?i)\b(authorization:\s*)(bearer|basic)\s+[A-Za-z0-9._~+/=-]{16,}"),
    ("Credentials in a link", r"(?i)\b[a-z][a-z0-9+.-]*://[^\s/:@]+:[^\s/@]{3,}@[^\s/]+"),
];

static SET: LazyLock<RegexSet> = LazyLock::new(|| RegexSet::new(FORMATS.iter().map(|f| f.1)).unwrap());
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(password|passwd|pwd|secret|api[_-]?key|access[_-]?key|(?:auth|access|refresh)[_-]?token)["']?\s*(?:=|:)\s*["']?([^\s"',;]{8,})"#).unwrap()
});
static CARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[3-6]\d{3}(?:[ -]?\d){9,15}\b").unwrap());

/// Returns a short, human-readable reason when the text looks like a secret.
pub fn detect(text: &str, passwords: bool) -> Option<&'static str> {
    if let Some(i) = SET.matches(text).iter().next() {
        return Some(FORMATS[i].0);
    }
    if ASSIGNMENT.captures_iter(text).any(|c| is_literal_secret(&c[1], &c[2])) {
        return Some("Credentials");
    }
    if CARD.find_iter(text).any(|m| luhn(m.as_str())) {
        return Some("Card number");
    }
    (passwords && looks_like_password(text.trim())).then_some("Possible password")
}

/// Separates `password=hunter22` from code such as `password = getPassword()`.
fn is_literal_secret(name: &str, value: &str) -> bool {
    if value.contains(['(', '{', '[', '<', '$']) || value.starts_with("process.") || value.starts_with("os.") || value.starts_with("env.") {
        return false;
    }
    let has_digit = value.bytes().any(|b| b.is_ascii_digit());
    has_digit || (name.to_lowercase().starts_with('p') && !value.contains('.') && value.bytes().any(|b| !b.is_ascii_alphabetic()))
}

fn looks_like_password(t: &str) -> bool {
    const SYMBOLS: &str = "!@#$%^&*?~";
    if !(8..=64).contains(&t.len()) || !t.is_ascii() || t.contains(|c: char| c.is_whitespace() || "/\\(){}[]<>\"',;=".contains(c)) {
        return false;
    }
    let class = |c: char| match c {
        'a'..='z' => 0,
        'A'..='Z' => 1,
        '0'..='9' => 2,
        c if SYMBOLS.contains(c) => 3,
        _ => 4,
    };
    let classes: Vec<u8> = t.chars().map(class).collect();
    let has = |k| classes.contains(&k);
    let changes = classes.windows(2).filter(|w| w[0] != w[1]).count();
    has(0) && has(1) && has(2) && has(3) && changes >= 4
}

fn luhn(s: &str) -> bool {
    let digits: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    if !(13..=19).contains(&digits.len()) || digits.iter().all(|d| *d == digits[0]) {
        return false;
    }
    let sum: u32 = digits.iter().rev().enumerate()
        .map(|(i, d)| if i % 2 == 0 { *d } else { let x = d * 2; if x > 9 { x - 9 } else { x } })
        .sum();
    sum % 10 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built at run time so that secret scanners do not flag this file.
    fn fake(prefix: &str, n: usize) -> String { format!("{prefix}{}", "a1B2".repeat(n)) }

    #[test]
    fn finds_known_formats() {
        for (text, want) in [
            (fake("ghp_", 10), "GitHub token"),
            (format!("AKIA{}", "ABCD".repeat(4)), "AWS access key"),
            (format!("key is {}", fake("sk-ant-", 8)), "Anthropic API key"),
            (format!("-----BEGIN {} KEY-----\nabc", "RSA PRIVATE"), "Private key"),
            ("postgres://admin:s3cretpw@db.example.com/app".into(), "Credentials in a link"),
            ("DB_PASSWORD=hunter2222".into(), "Credentials"),
            (r#""api_key": "9f8e7d6c5b4a3210""#.into(), "Credentials"),
            ("4242 4242 4242 4242".into(), "Card number"),
            ("P@ssw0rd!x".into(), "Possible password"),
        ] {
            assert_eq!(detect(&text, true), Some(want), "{text}");
        }
    }

    #[test]
    fn leaves_ordinary_content_alone() {
        for text in [
            "const password = getPassword();", "password: string", "token = process.env.TOKEN_V2",
            "Sept-2024", "v1.2.3-Beta4", "https://example.com/a:b@c", "useConnection2", "Enter your password: ",
            "550e8400-e29b-41d4-a716-446655440000", "1735000000000", "person@example.com", "C:\\Users\\A1\\b!",
            "The secret: practice makes perfect",
        ] {
            assert_eq!(detect(text, true), None, "{text}");
        }
    }

    #[test]
    fn password_guessing_can_be_disabled() {
        assert_eq!(detect("P@ssw0rd!x", false), None);
    }
}
