mod common;
use clipstack_core::model::*;
use clipstack_core::settings::*;
use clipstack_core::store::Store;
use common::*;

#[test]
fn copying_the_same_text_again_moves_it_up_instead_of_duplicating() {
    let (s, st) = (store(), Settings::default());
    let a = added(s.ingest_at(&text("alpha"), &st, 1).unwrap());
    s.ingest_at(&text("beta"), &st, 2).unwrap();
    assert_eq!(s.ingest_at(&text("alpha"), &st, 3).unwrap(), Ingest::Bumped(a.clone()));
    let e = all(&s);
    assert_eq!(e.len(), 2);
    assert_eq!((e[0].id.as_str(), e[0].captured_at, e[0].created_at), (a.as_str(), 3, 1));
}

#[test]
fn identical_images_share_one_file_and_are_removed_with_the_last_entry() {
    let (s, st) = (store(), Settings::default());
    let clip = Clip { image: Some(pixels(3)), ..Clip::default() };
    let id = added(s.ingest(&clip, &st).unwrap());
    assert!(matches!(s.ingest(&clip, &st).unwrap(), Ingest::Bumped(_)));
    let files = || std::fs::read_dir(s.dir.path().join("images")).unwrap().count();
    assert_eq!(files(), 1);
    let hash = all(&s)[0].blob_hash.clone().unwrap();
    assert!(s.image_bytes(&hash, true).unwrap().len() < s.image_bytes(&hash, false).unwrap().len());
    assert_eq!(s.restore(&id, false).unwrap().image.unwrap().rgba, pixels(3).rgba);
    s.delete(&[id]).unwrap();
    assert_eq!(files(), 0);
}

#[test]
fn image_names_cannot_escape_the_image_folder() {
    let s = store();
    assert!(s.image_path("../../clipstack", false).is_none());
    assert!(s.image_path(&"a".repeat(64), false).is_some());
}

#[test]
fn secrets_are_masked_unsearchable_encrypted_and_expire() {
    let (s, st) = (store(), Settings::default());
    let secret = "DB_PASSWORD=hunter2222xyz";
    let id = added(s.ingest_at(&text(secret), &st, 1_000).unwrap());
    let e = &all(&s)[0];
    assert_eq!(e.sensitive.as_deref(), Some("Credentials"));
    assert!(!e.preview.contains("hunter"));
    assert_eq!(s.count(&Query { text: "hunter".into(), ..Query::default() }).unwrap(), 0);
    assert_eq!(s.detail(&id, false).unwrap().content, None);
    assert_eq!(s.detail(&id, true).unwrap().content.as_deref(), Some(secret));
    assert!(s.restore(&id, false).unwrap().concealed);
    for f in ["clipstack.db", "clipstack.db-wal"] {
        let raw = std::fs::read(s.dir.path().join(f)).unwrap_or_default();
        assert!(!raw.windows(10).any(|w| w == b"hunter2222"), "plaintext secret found in {f}");
    }
    s.prune(&st, 1_000 + 59 * 60_000).unwrap();
    assert_eq!(all(&s).len(), 1);
    s.prune(&st, 1_000 + 60 * 60_000).unwrap();
    assert_eq!(all(&s).len(), 0);
}

#[test]
fn capture_rules_are_respected() {
    let s = store();
    let base = Settings::default();
    let skipped = |clip: &Clip, st: &Settings| matches!(s.ingest(clip, st).unwrap(), Ingest::Skipped(_));
    assert!(skipped(&text("x y"), &Settings { paused: true, ..base.clone() }));
    assert!(skipped(&Clip { concealed: true, ..text("x y") }, &base));
    assert!(skipped(&Clip { source_path: Some(r"C:\Apps\KeePass.exe".into()), ..text("x y") }, &base));
    assert!(skipped(&text("password=hunter2222"), &Settings { sensitive_mode: SensitiveMode::Exclude, ..base.clone() }));
    assert!(skipped(&text(&"a ".repeat(20_000)), &Settings { max_text_kb: 16, ..base.clone() }));
    assert!(skipped(&text(" \n\t "), &base));
    assert_eq!(all(&s).len(), 0);
}

#[test]
fn search_filters_combine_and_user_text_is_never_query_syntax() {
    let (s, st) = (store(), Settings::default());
    s.ingest_at(&text("const useConnection = () => null;\nimport x from 'y';"), &st, 10).unwrap();
    s.ingest_at(&Clip { source_app: Some("Chrome".into()), ..text("https://example.com/Connection") }, &st, 20).unwrap();
    s.ingest_at(&text("100% \"quoted\" AND (odd"), &st, 30).unwrap();
    let n = |q: Query| s.count(&q).unwrap();
    let q = |t: &str| Query { text: t.into(), ..Query::default() };
    assert_eq!(n(q("CONNECT")), 2);
    assert_eq!(n(q("ctio seco")), 1);
    assert_eq!(n(q("ctio zebra")), 0);
    assert_eq!(n(Query { kinds: vec![Kind::Url], ..q("connect") }), 1);
    assert_eq!(n(Query { app: Some("chrome".into()), ..Query::default() }), 1);
    assert_eq!(n(Query { after: Some(20), before: Some(30), ..Query::default() }), 1);
    assert_eq!(n(q("\"quoted\" AND (odd")), 1);
    assert_eq!(n(q("0%")), 1);
    assert_eq!(n(q("NEAR(")), 0);
}

#[test]
fn paging_visits_every_entry_once_even_with_equal_timestamps() {
    let (s, st) = (store(), Settings::default());
    for i in 0..25 { s.ingest_at(&text(&format!("entry number {i}")), &st, 5).unwrap(); }
    let (mut seen, mut cursor) = (vec![], None);
    loop {
        let p = s.list(&Query { cursor, limit: Some(10), ..Query::default() }).unwrap();
        seen.extend(p.entries.into_iter().map(|e| e.id));
        cursor = p.next;
        if cursor.is_none() { break; }
    }
    let total = seen.len();
    seen.sort(); seen.dedup();
    assert_eq!((total, seen.len()), (25, 25));
}

#[test]
fn limits_never_remove_pinned_or_collected_entries() {
    let s = store();
    let st = Settings { max_entries: 1, ..Settings::default() };
    let ids: Vec<String> = (0..4).map(|i| added(s.ingest_at(&text(&format!("item {i}")), &st, i).unwrap())).collect();
    let c = s.save_collection(Collection { name: "Work".into(), ..Collection::default() }, &st).unwrap();
    s.set_pinned(&ids[..1], true).unwrap();
    s.set_collection(&ids[1..2], Some(&c.id)).unwrap();
    s.prune(&st, 100).unwrap();
    let mut left: Vec<String> = all(&s).into_iter().map(|e| e.preview).collect();
    left.sort();
    assert_eq!(left, ["item 0", "item 1", "item 3"]);
    s.delete_collection(&c.id).unwrap();
    assert_eq!(all(&s).len(), 3);
}

#[test]
fn clashing_triggers_are_refused() {
    let (s, st) = (store(), Settings::default());
    let sn = |t: &str| Snippet { content: "x".into(), trigger: t.into(), ..Snippet::default() };
    s.save_snippet(sn(";sig"), &st).unwrap();
    assert!(s.save_snippet(sn(";sig"), &st).is_err());
    assert!(s.save_snippet(sn(";signature"), &st).is_err());
    assert!(s.save_snippet(sn(";"), &st).is_err());
    assert!(s.save_snippet(sn(";addr"), &st).is_ok());
}

#[test]
fn data_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    { Store::open(dir.path(), &[1; 32]).unwrap().ingest(&text("kept"), &Settings::default()).unwrap(); }
    let s = Store::open(dir.path(), &[1; 32]).unwrap();
    assert!(matches!(s.ingest(&text("kept"), &Settings::default()).unwrap(), Ingest::Bumped(_)));
}

#[test]
fn a_lost_key_costs_only_the_secrets() {
    let dir = tempfile::tempdir().unwrap();
    {
        let s = Store::open(dir.path(), &[1; 32]).unwrap();
        s.ingest(&text("ordinary"), &Settings::default()).unwrap();
        s.ingest(&text("password=hunter2222"), &Settings::default()).unwrap();
    }
    let s = Store::open(dir.path(), &[2; 32]).unwrap();
    assert_eq!(all(&s).len(), 1);
    assert!(matches!(s.ingest(&text("ordinary"), &Settings::default()).unwrap(), Ingest::Bumped(_)));
}

#[test]
fn searching_recent_rows_first_does_not_change_the_results() {
    let (s, st) = (store(), Settings::default());
    for i in 0..3_400 {
        let word = if i % 9 == 0 || i < 100 { "Needle" } else { "hay" };
        s.ingest_at(&text(&format!("{word} straw {i}")), &st, i).unwrap();
    }
    let (mut seen, mut cursor) = (vec![], None);
    loop {
        let p = s.list(&Query { text: "needle".into(), cursor, ..Query::default() }).unwrap();
        seen.extend(p.entries);
        cursor = p.next;
        if cursor.is_none() { break; }
    }
    assert_eq!(seen.len() as i64, s.count(&Query { text: "needle".into(), ..Query::default() }).unwrap());
    assert!(seen.windows(2).all(|w| w[0].captured_at > w[1].captured_at));
}
