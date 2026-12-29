mod common;
use clipstack_core::crypto::AccountKeys;
use clipstack_core::model::*;
use clipstack_core::settings::Settings;
use clipstack_core::sync::sync_once;
use common::*;

fn keys() -> AccountKeys { AccountKeys::new(&[9; 32]) }
fn device() -> Temp { let s = store(); s.attach_account(keys()).unwrap(); s }
fn sync(s: &Temp, server: &FakeServer) { sync_once(s, &keys(), server, &syncing()).unwrap(); }
fn previews(s: &Temp) -> Vec<String> { let mut v: Vec<_> = all(s).into_iter().map(|e| e.preview).collect(); v.sort(); v }

#[test]
fn everything_reaches_the_other_device() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    let c = a.save_collection(Collection { name: "Coding".into(), ..Collection::default() }, &st).unwrap();
    let id = added(a.ingest(&text("hello there"), &st).unwrap());
    a.ingest(&Clip { image: Some(pixels(5)), ..Clip::default() }, &st).unwrap();
    a.set_collection(&[id.clone()], Some(&c.id)).unwrap();
    a.set_pinned(&[id], true).unwrap();
    a.save_snippet(Snippet { title: "Sig".into(), content: "Regards".into(), trigger: ";sig".into(), ..Snippet::default() }, &st).unwrap();
    sync(&a, &server);
    sync(&b, &server);
    assert_eq!(previews(&b), ["900 × 600 image", "hello there"]);
    let e = all(&b).into_iter().find(|e| e.preview == "hello there").unwrap();
    assert!(e.pinned && e.collection_id == Some(c.id));
    let img = all(&b).into_iter().find(|e| e.kind == Kind::Image).unwrap();
    assert_eq!(b.restore(&img.id, false).unwrap().image.unwrap().rgba, pixels(5).rgba);
    assert_eq!(b.snippets().unwrap()[0].trigger, ";sig");
    assert_eq!((a.pending().unwrap(), b.pending().unwrap()), (0, 0));
}

#[test]
fn local_only_content_is_never_sent_in_any_form() {
    let (a, server, st) = (device(), FakeServer::default(), syncing());
    let secret = added(a.ingest(&text("api_key=abcd1234efgh"), &st).unwrap());
    let files = added(a.ingest(&Clip { files: vec!["C:\\private.txt".into()], ..Clip::default() }, &st).unwrap());
    let off = Settings { sync_text: false, ..syncing() };
    let excluded = added(a.ingest(&text("a kind the user did not choose"), &off).unwrap());
    a.save_snippet(Snippet { content: "mine".into(), local_only: true, ..Snippet::default() }, &st).unwrap();
    a.save_snippet(Snippet { content: "password=hunter2222".into(), ..Snippet::default() }, &st).unwrap();
    // Asking for secrets and files to sync does nothing.
    assert_eq!(a.set_synced(&[secret.clone(), files.clone()], true).unwrap(), 0);
    // Editing and deleting local entries must not reveal that they existed.
    a.set_pinned(&[secret.clone(), files.clone(), excluded.clone()], true).unwrap();
    a.delete(&[secret, files, excluded]).unwrap();
    sync(&a, &server);
    assert_eq!(server.seen.lock().unwrap().len(), 0);
}

#[test]
fn the_server_only_sees_ciphertext() {
    let (a, server) = (device(), FakeServer::default());
    a.ingest(&text("very recognisable sentence"), &syncing()).unwrap();
    sync(&a, &server);
    let seen = server.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].payload.windows(12).any(|w| w == b"recognisable"));
}

#[test]
fn the_same_text_copied_on_two_devices_becomes_one_entry() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    a.ingest(&text("same words"), &st).unwrap();
    b.ingest(&text("same words"), &st).unwrap();
    for _ in 0..2 { sync(&a, &server); sync(&b, &server); }
    assert_eq!((all(&a).len(), all(&b).len()), (1, 1));
    assert_eq!(all(&a)[0].id, all(&b)[0].id);
}

#[test]
fn deletions_travel_and_a_later_copy_brings_the_entry_back() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    let id = added(a.ingest(&text("short lived"), &st).unwrap());
    sync(&a, &server); sync(&b, &server);
    b.delete(&[id]).unwrap();
    sync(&b, &server); sync(&a, &server);
    assert_eq!(all(&a).len(), 0);
    a.ingest(&text("short lived"), &st).unwrap();
    sync(&a, &server); sync(&b, &server);
    assert_eq!(all(&b).len(), 1);
}

#[test]
fn deleting_again_after_an_unsent_deletion_is_still_announced() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    let id = added(a.ingest(&text("blink"), &st).unwrap());
    sync(&a, &server); sync(&b, &server);
    a.delete(&[id]).unwrap();
    let id = added(a.ingest(&text("blink"), &st).unwrap());
    a.delete(&[id]).unwrap();
    sync(&a, &server); sync(&b, &server);
    assert_eq!(all(&b).len(), 0);
}

#[test]
fn making_an_entry_local_removes_it_elsewhere_but_not_here() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    let id = added(a.ingest(&text("changed my mind"), &st).unwrap());
    sync(&a, &server); sync(&b, &server);
    a.set_synced(&[id], false).unwrap();
    for _ in 0..2 { sync(&a, &server); sync(&b, &server); }
    assert_eq!((all(&a).len(), all(&b).len()), (1, 0));
    assert!(!all(&a)[0].synced);
}

#[test]
fn concurrent_snippet_edits_keep_both_versions() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    let sn = a.save_snippet(Snippet { title: "Mail".into(), content: "v1".into(), ..Snippet::default() }, &st).unwrap();
    sync(&a, &server); sync(&b, &server);
    a.save_snippet(Snippet { content: "from a".into(), ..sn.clone() }, &st).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.save_snippet(Snippet { content: "from b".into(), ..sn }, &st).unwrap();
    for _ in 0..2 { sync(&b, &server); sync(&a, &server); }
    for d in [&a, &b] {
        let mut v: Vec<_> = d.snippets().unwrap().into_iter().map(|s| (s.title, s.content)).collect();
        v.sort();
        assert_eq!(v, [("Mail".into(), "from b".to_string()), ("Mail (conflict copy)".into(), "from a".into())]);
    }
}

#[test]
fn offline_changes_wait_and_then_arrive() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    *server.offline.lock().unwrap() = true;
    a.ingest(&text("written on a train"), &st).unwrap();
    assert!(sync_once(&a, &keys(), &server, &st).is_err());
    assert_eq!(a.pending().unwrap(), 1);
    *server.offline.lock().unwrap() = false;
    sync(&a, &server); sync(&b, &server);
    assert_eq!(previews(&b), ["written on a train"]);
}

#[test]
fn signing_in_to_another_account_uploads_nothing_from_the_first() {
    let (a, first, second, st) = (device(), FakeServer::default(), FakeServer::default(), syncing());
    a.ingest(&text("belongs to account one"), &st).unwrap();
    a.save_snippet(Snippet { content: "one".into(), ..Snippet::default() }, &st).unwrap();
    sync(&a, &first);
    a.detach_account().unwrap();
    let other = AccountKeys::new(&[8; 32]);
    a.attach_account(other.clone()).unwrap();
    sync_once(&a, &other, &second, &st).unwrap();
    assert_eq!(second.seen.lock().unwrap().len(), 0);
    assert_eq!(all(&a).len(), 1);
    // Back to the first account: the data is recognised, not duplicated.
    a.detach_account().unwrap();
    a.attach_account(keys()).unwrap();
    sync(&a, &first);
    assert_eq!(all(&a).len(), 1);
    assert!(all(&a)[0].synced);
}

#[test]
fn existing_history_syncs_only_when_asked() {
    let (a, server) = (store(), FakeServer::default());
    a.ingest(&text("from before the account"), &Settings::default()).unwrap();
    a.ingest(&text("password=hunter2222"), &Settings::default()).unwrap();
    a.attach_account(keys()).unwrap();
    sync(&a, &server);
    assert_eq!(server.seen.lock().unwrap().len(), 0);
    assert_eq!(a.sync_existing(&syncing()).unwrap(), 1);
    sync(&a, &server);
    assert_eq!(server.seen.lock().unwrap().len(), 1);
}

#[test]
fn a_tampered_record_is_refused_and_not_skipped() {
    let (a, b, server) = (device(), device(), FakeServer::default());
    a.ingest(&text("genuine"), &syncing()).unwrap();
    sync(&a, &server);
    let mut forged = server.seen.lock().unwrap()[0].clone();
    forged.deleted = true;
    forged.version = a.clock.tick();
    clipstack_core::sync::Remote::push(&server, &[forged]).unwrap();
    assert!(sync_once(&b, &keys(), &server, &syncing()).is_err());
    assert_eq!(b.sync_cursor().unwrap(), 0);
}

#[test]
fn many_records_cross_page_boundaries() {
    let (a, b, server, st) = (device(), device(), FakeServer::default(), syncing());
    for i in 0..450 { a.ingest(&text(&format!("row {i}")), &st).unwrap(); }
    sync(&a, &server); sync(&b, &server);
    assert_eq!(b.count(&Query::default()).unwrap(), 450);
}
