//! Fills a temporary database and times the searches the interface makes.
//! cargo run -p clipstack-core --example bench_search -- 50000
use clipstack_core::{model::*, settings::Settings, store::Store};
use std::time::{Duration, Instant};

const WORDS: &[&str] = &["invoice", "meeting", "connection", "render", "project", "deadline", "function", "coffee", "database", "signal",
    "module", "report", "budget", "travel", "lecture", "buffer", "garden", "window", "session", "thread", "kernel", "market", "photo", "ticket"];

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(50_000);
    let dir = std::env::temp_dir().join(format!("clipstack-bench-{}", std::process::id()));
    let store = Store::open(&dir, &[1; 32]).unwrap();
    let st = Settings { max_entries: 500_000, ..Settings::default() };
    let mut seed = 42u64;
    let mut next = |m: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % m as u64) as usize };

    let start = Instant::now();
    for i in 0..n {
        let body: Vec<&str> = (0..10 + next(60)).map(|_| WORDS[next(WORDS.len())]).collect();
        let text = match i % 5 {
            0 => format!("https://example.com/{}/{i}?q={}", body[0], body[1]),
            1 => format!("const {}{i} = () => {{\n  return {}(\"{}\");\n}};", body[0], body[1], body[2]),
            _ => format!("{} {i}", body.join(" ")),
        };
        store.ingest_at(&Clip { text: Some(text), source_app: Some(["Editor", "Browser", "Chat"][i % 3].into()), ..Clip::default() }, &st, i as i64 * 1000).unwrap();
    }
    println!("{n} entries stored, {:.2} ms each, {} MB", start.elapsed().as_secs_f64() * 1e3 / n as f64, store.stats().unwrap().database_bytes / 1_048_576);

    let text = |t: &str| Query { text: t.into(), ..Query::default() };
    let rare = format!("{}", n / 2);
    for (name, q) in [
        ("latest entries", Query::default()),
        ("common word", text("connection")),
        ("three words", text("invoice meeting coffee")),
        ("part of a word", text("nnect")),
        ("one exact entry", text(&rare)),
        ("no match", text("zzzyx")),
        ("two letters", text("in")),
        ("two letters, no match", text("qz")),
        ("word + type + app", Query { kinds: vec![Kind::Code], app: Some("chat".into()), ..text("render") }),
    ] {
        let mut times: Vec<Duration> = (0..20).map(|_| { let t = Instant::now(); store.list(&q).unwrap(); t.elapsed() }).collect();
        times.sort();
        let t = Instant::now();
        let found = store.count(&q).unwrap();
        println!("{name:<24} results {:>6.1} ms (slowest {:>6.1})   total {:>6.1} ms   {found} found", times[10].as_secs_f64() * 1e3, times[19].as_secs_f64() * 1e3, t.elapsed().as_secs_f64() * 1e3);
    }
    drop(store);
    let _ = std::fs::remove_dir_all(dir);
}
