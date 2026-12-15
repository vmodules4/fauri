//! The store's choices: what to start with, what to keep, serving and fetching on the LAN,
//! activation and setting a broken pack aside.

mod common;

use std::net::{SocketAddr, TcpListener};
use std::time::{Duration, Instant};

use common::{BUILTIN_VERSION, Scratch, config, entries, install};
use fauri_content_packs::keygen;
use fauri_content_store::{ContentStore, Fetched};

#[test]
fn an_empty_cache_starts_with_the_builtin_content() {
    let scratch = Scratch::new("empty");
    let (_, public) = keygen();
    let (store, content) = ContentStore::open(config(&public, 2, 0), Some(scratch.path("cache")));
    assert!(content.is_builtin());
    assert_eq!(content.version(), BUILTIN_VERSION);
    assert!(store.active().is_none());

    let (_, content) = ContentStore::open(config(&public, 2, 0), None);
    assert!(content.is_builtin(), "no cache at all");
}

#[test]
fn the_newest_usable_pack_newer_than_the_builtin_one_is_chosen() {
    let scratch = Scratch::new("newest");
    let (secret, public) = keygen();
    let cache = scratch.path("cache");
    install(&scratch, &cache, BUILTIN_VERSION, 0, &secret);
    let wanted = install(&scratch, &cache, 3, 0, &secret);
    install(&scratch, &cache, 4, 9, &secret); // needs a newer client

    let (store, content) = ContentStore::open(config(&public, 5, 0), Some(cache.clone()));
    assert_eq!(store.active().unwrap().id(), wanted.id());
    assert_eq!(content.version(), 3);
    assert_eq!(content.pack_dir(), Some(wanted.id().short().as_str()));
    assert_eq!(content.table("gems"), "[\"emerald v3\"]", "the pack's table");
    assert_eq!(content.table("rules"), "(moves: 2)", "a table the pack lacks stays built in");
    assert_eq!(content.file("code.wasm").unwrap().as_slice(), b"\0asm fake code");
    assert!(content.file("models/big.bin").is_none(), "only the listed files are kept in memory");
}

#[test]
fn a_pack_not_newer_than_the_builtin_content_is_not_used() {
    let scratch = Scratch::new("not_newer");
    let (secret, public) = keygen();
    let cache = scratch.path("cache");
    install(&scratch, &cache, BUILTIN_VERSION, 0, &secret);
    let (store, content) = ContentStore::open(config(&public, 5, 0), Some(cache));
    assert!(content.is_builtin() && store.active().is_none());
}

#[test]
fn opening_prunes_all_but_the_newest_packs() {
    let scratch = Scratch::new("prune");
    let (secret, public) = keygen();
    let cache = scratch.path("cache");
    let packs: Vec<_> = (2..=5).map(|version| install(&scratch, &cache, version, 0, &secret)).collect();
    assert_eq!(entries(&cache).len(), 4);

    let (store, _) = ContentStore::open(config(&public, 2, 0), Some(cache.clone()));
    let mut kept = vec![packs[2].id().short(), packs[3].id().short()];
    kept.sort();
    assert_eq!(entries(&cache), kept, "keeps the two newest");
    assert_eq!(store.active().unwrap().id(), packs[3].id());
}

#[test]
fn a_guest_gets_the_hosts_pack_on_the_lan_port() {
    let scratch = Scratch::new("lan");
    let (secret, public) = keygen();
    let port = free_port();
    let hosted = install(&scratch, &scratch.path("host"), 3, 0, &secret);
    let (mut host, _) = ContentStore::open(config(&public, 2, port), Some(scratch.path("host")));
    host.serve();

    let (mut guest, content) = ContentStore::open(config(&public, 2, port), Some(scratch.path("guest")));
    assert!(content.is_builtin());
    guest.fetch_from_host(SocketAddr::from(([127, 0, 0, 1], 47000)));
    assert!(guest.fetching());
    let pack = wait(&mut guest).unwrap().expect("the host's pack");
    assert!(!guest.fetching());
    assert_eq!(pack.id(), hosted.id());

    let content = guest.activate(pack);
    assert_eq!(content.version(), 3);
    assert_eq!(guest.active().unwrap().id(), hosted.id());
}

#[test]
fn a_broken_active_pack_is_set_aside_and_left_when_asked() {
    let scratch = Scratch::new("broken");
    let (secret, public) = keygen();
    let cache = scratch.path("cache");
    let pack = install(&scratch, &cache, 3, 0, &secret);
    let (mut store, content) = ContentStore::open(config(&public, 2, 0), Some(cache.clone()));
    assert!(!store.must_leave());

    store.report_broken(&pack.id().short(), "code crashed", &content);
    assert!(store.must_leave());
    assert!(entries(&cache).iter().all(|name| *name != pack.id().short()), "its files are gone");
    let left = store.leave_broken();
    assert!(left.is_builtin() && !store.must_leave() && store.active().is_none());

    let (_, again) = ContentStore::open(config(&public, 2, 0), Some(cache));
    assert!(again.is_builtin(), "never used again");
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn wait(store: &mut ContentStore) -> Fetched {
    let started = Instant::now();
    loop {
        if let Some(fetched) = store.poll() {
            return fetched;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "the download never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
}
