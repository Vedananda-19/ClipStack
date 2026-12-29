//! Two real clients against the real server and a real PostgreSQL database.
//! Needs TEST_DATABASE_URL; without it these tests fail rather than silently pass.
use clipstack_core::error::Error;
use clipstack_core::model::*;
use clipstack_core::settings::Settings;
use clipstack_core::store::Store;
use clipstack_core::sync::{client::*, protocol::DeviceInfo, sync_once};
use clipstack_server::{app, Config};
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;

fn start(config: Config) -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let url = std::env::var("TEST_DATABASE_URL").expect("set TEST_DATABASE_URL to run the server tests");
            let db = PgPoolOptions::new().connect(&url).await.unwrap();
            sqlx::migrate!().run(&db).await.unwrap();
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(format!("http://{}", l.local_addr().unwrap())).unwrap();
            axum::serve(l, app(db, config).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
        })
    });
    rx.recv().unwrap()
}
fn email() -> String { format!("{}@example.test", uuid::Uuid::new_v4().simple()) }
fn info(n: &str) -> DeviceInfo { DeviceInfo { name: n.into(), platform: "test".into() } }
fn settings() -> Settings { Settings { sync_enabled: true, sync_images: true, ..Settings::default() } }
const PW: &str = "a long test password";

struct Device { store: Store, creds: Credentials, _dir: tempfile::TempDir }
impl Device {
    fn new(creds: Credentials) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), &[3; 32]).unwrap();
        store.attach_account(creds.keys().unwrap()).unwrap();
        Self { store, creds, _dir: dir }
    }
    fn sync(&self) -> clipstack_core::Result<clipstack_core::sync::Report> {
        sync_once(&self.store, &self.creds.keys()?, &HttpRemote::new(&self.creds)?, &settings())
    }
    fn entries(&self) -> Vec<Entry> { self.store.list(&Query::default()).unwrap().entries }
}

#[test]
fn two_devices_share_text_images_and_deletions() {
    let (url, mail) = (start(Config::default()), email());
    let a = Device::new(register(&url, &mail, PW, info("laptop")).unwrap());
    let b = Device::new(login(&url, &mail, PW, info("desktop")).unwrap());
    let rgba: Vec<u8> = (0..64 * 64 * 4).map(|i| i as u8).collect();
    a.store.ingest(&Clip { text: Some("hello 世界".into()), ..Clip::default() }, &settings()).unwrap();
    a.store.ingest(&Clip { image: Some(Pixels { width: 64, height: 64, rgba: rgba.clone() }), ..Clip::default() }, &settings()).unwrap();
    assert_eq!(a.sync().unwrap().sent, 2);
    assert_eq!(b.sync().unwrap().received, 2);
    let img = b.entries().into_iter().find(|e| e.kind == Kind::Image).unwrap();
    assert_eq!(b.store.restore(&img.id, false).unwrap().image.unwrap().rgba, rgba);
    b.store.delete(&[img.id]).unwrap();
    b.sync().unwrap();
    a.sync().unwrap();
    assert_eq!(a.entries().len(), 1);
    assert_eq!(a.entries()[0].preview, "hello 世界");
    // Nothing left to exchange.
    assert_eq!(a.sync().unwrap(), Default::default());
}

#[test]
fn accounts_are_isolated_and_passwords_are_checked() {
    let (url, mail) = (start(Config::default()), email());
    let a = Device::new(register(&url, &mail, PW, info("a")).unwrap());
    let other = Device::new(register(&url, &email(), PW, info("b")).unwrap());
    a.store.ingest(&Clip { text: Some("private to a".into()), ..Clip::default() }, &settings()).unwrap();
    a.sync().unwrap();
    assert_eq!(other.sync().unwrap().received, 0);
    assert!(login(&url, &mail, "not the password", info("x")).is_err());
    assert!(login(&url, &email(), PW, info("x")).is_err());
    assert!(register(&url, &mail, PW, info("x")).is_err());
}

#[test]
fn a_revoked_device_loses_access() {
    let (url, mail) = (start(Config::default()), email());
    let a = Device::new(register(&url, &mail, PW, info("keep")).unwrap());
    let b = Device::new(login(&url, &mail, PW, info("lost")).unwrap());
    let api = HttpRemote::new(&a.creds).unwrap();
    let lost = api.devices().unwrap().into_iter().find(|d| !d.current).unwrap();
    assert_eq!(lost.name, "lost");
    api.revoke(&lost.id).unwrap();
    assert!(matches!(b.sync(), Err(Error::Unauthorized)));
    assert!(a.sync().is_ok());
}

#[test]
fn changing_the_password_keeps_the_data_and_signs_out_other_devices() {
    let (url, mail) = (start(Config::default()), email());
    let a = Device::new(register(&url, &mail, PW, info("a")).unwrap());
    let b = Device::new(login(&url, &mail, PW, info("b")).unwrap());
    a.store.ingest(&Clip { text: Some("written before the change".into()), ..Clip::default() }, &settings()).unwrap();
    a.sync().unwrap();

    let new = "another long password";
    assert!(change_password(&a.creds, PW, "short").is_err());
    let wrong = change_password(&a.creds, "not the password", new).unwrap_err();
    assert!(wrong.to_string().contains("current password"), "{wrong}");
    assert!(a.sync().is_ok() && b.sync().is_ok(), "a failed change signs nobody out");

    change_password(&a.creds, PW, new).unwrap();
    assert!(a.sync().is_ok());
    assert!(matches!(b.sync(), Err(Error::Unauthorized)));
    assert!(login(&url, &mail, PW, info("c")).is_err());
    let c = Device::new(login(&url, &mail, new, info("c")).unwrap());
    c.sync().unwrap();
    assert_eq!(c.entries()[0].preview, "written before the change");
}

#[test]
fn deleting_the_account_erases_the_server_copy() {
    let (url, mail) = (start(Config::default()), email());
    let a = Device::new(register(&url, &mail, PW, info("a")).unwrap());
    HttpRemote::new(&a.creds).unwrap().delete_account().unwrap();
    assert!(login(&url, &mail, PW, info("a")).is_err());
    assert!(register(&url, &mail, PW, info("a")).is_ok());
}

#[test]
fn password_guessing_is_throttled() {
    let (url, mail) = (start(Config::default()), email());
    register(&url, &mail, PW, info("a")).unwrap();
    let last = (0..11).map(|_| login(&url, &mail, "wrong password", info("x")).err().unwrap().to_string()).last().unwrap();
    assert!(last.contains("Too many attempts"), "{last}");
}

#[test]
fn a_full_account_refuses_uploads_but_accepts_deletions() {
    let url = start(Config { quota_bytes: 3_000, ..Config::default() });
    let a = Device::new(register(&url, &email(), PW, info("a")).unwrap());
    let put = |t: String| match a.store.ingest(&Clip { text: Some(t), ..Clip::default() }, &settings()).unwrap() { Ingest::Added(id) => id, x => panic!("{x:?}") };
    let first = put("word ".repeat(300));
    a.sync().unwrap();
    let second = put("text ".repeat(400));
    assert!(a.sync().unwrap_err().to_string().contains("full"));
    a.store.delete(&[first, second]).unwrap();
    assert!(a.sync().is_ok());
}
