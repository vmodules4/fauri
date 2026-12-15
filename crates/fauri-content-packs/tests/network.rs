//! Server and client talking over a loopback socket.

mod common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

use common::{Scratch, entries, sample_pack, write};
use fauri_content_packs::{Cache, Error, PackId, Served, Server, build, fetch, keygen};

const TIMEOUT: Duration = Duration::from_secs(10);

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

#[test]
fn fetch_downloads_then_reports_up_to_date() {
    let scratch = Scratch::new("fetch_downloads");
    let (secret, public) = keygen();
    let served = sample_pack(&scratch, "served", 4, &secret);
    let server = Server::start(loopback(), served.dir()).unwrap();
    assert_eq!(server.pack_id(), served.id());
    let cache = Cache::new(scratch.path("cache"));

    let pack = fetch(server.local_addr(), &cache, &public, None, TIMEOUT).unwrap().unwrap();
    assert_eq!(pack.id(), served.id());
    assert_eq!(pack.dir(), scratch.path("cache").join(served.id().short()));
    assert_eq!(pack.read("models/big.bin").unwrap(), vec![7u8; 200_000]);
    assert_eq!(entries(cache.root()), [served.id().short()]);
    assert_eq!(cache.newest(&public).unwrap().id(), served.id());

    let again = fetch(server.local_addr(), &cache, &public, Some(pack.id()), TIMEOUT).unwrap();
    assert!(again.is_none());
    // A stale id gets the pack, here straight from the cache.
    let stale = Some(PackId([5; 32]));
    let cached = fetch(server.local_addr(), &cache, &public, stale, TIMEOUT).unwrap().unwrap();
    assert_eq!(cached.id(), served.id());
}

#[test]
fn files_already_in_the_cache_are_not_downloaded() {
    let scratch = Scratch::new("reuses_files");
    let (secret, public) = keygen();
    let first = sample_pack(&scratch, "first", 1, &secret);
    // Second version: one file changed, the other two identical.
    let source = scratch.path("first-source");
    write(&source, "data/gems.txt", b"ruby\nemerald\nopal\n");
    let second = build(&source, &scratch.path("second"), "sample", 2, &secret).unwrap();
    let cache = Cache::new(scratch.path("cache"));

    let server = Server::start(loopback(), first.dir()).unwrap();
    fetch(server.local_addr(), &cache, &public, None, TIMEOUT).unwrap().unwrap();
    drop(server);

    let (sender, receiver) = mpsc::channel();
    let server = Server::start_with_log(loopback(), second.dir(), move |client| {
        let _ = sender.send(client.result.as_ref().ok().copied());
    })
    .unwrap();
    let have = Some(first.id());
    let pack = fetch(server.local_addr(), &cache, &public, have, TIMEOUT).unwrap().unwrap();
    assert_eq!(pack.id(), second.id());
    assert_eq!(pack.read("data/gems.txt").unwrap(), b"ruby\nemerald\nopal\n");
    assert_eq!(pack.read("models/big.bin").unwrap(), vec![7u8; 200_000]);
    let log = receiver.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(log, Some(Served::Sent { files: 1, bytes: 18 }));
    assert_eq!(cache.installed(&public).len(), 2);
}

#[test]
fn pack_signed_by_another_key_is_refused() {
    let scratch = Scratch::new("refuses_foreign");
    let (_, public) = keygen();
    let (stranger, _) = keygen();
    let served = sample_pack(&scratch, "served", 1, &stranger);
    let server = Server::start(loopback(), served.dir()).unwrap();
    let cache = Cache::new(scratch.path("cache"));

    let result = fetch(server.local_addr(), &cache, &public, None, TIMEOUT);
    assert!(matches!(result, Err(Error::BadSignature)));
    assert!(entries(cache.root()).is_empty());
}

#[test]
fn corrupted_download_leaves_nothing_behind() {
    let scratch = Scratch::new("corrupted_download");
    let (secret, public) = keygen();
    let served = sample_pack(&scratch, "served", 1, &secret);
    let server = Server::start(loopback(), served.dir()).unwrap();
    // Same size, other content: the server checked the pack at start and streams what is there now.
    std::fs::write(served.path_of("models/big.bin").unwrap(), vec![8u8; 200_000]).unwrap();
    let cache = Cache::new(scratch.path("cache"));

    let result = fetch(server.local_addr(), &cache, &public, None, TIMEOUT);
    assert!(matches!(result, Err(Error::BadFile { path }) if path == "models/big.bin"));
    assert!(entries(cache.root()).is_empty());
}

#[test]
fn server_survives_misbehaving_clients() {
    let scratch = Scratch::new("misbehaving");
    let (secret, public) = keygen();
    let served = sample_pack(&scratch, "served", 1, &secret);
    let server = Server::start(loopback(), served.dir()).unwrap();

    let mut garbage = TcpStream::connect(server.local_addr()).unwrap();
    garbage.write_all(&[0xff; 64]).unwrap();
    drop(TcpStream::connect(server.local_addr()).unwrap());

    // A valid greeting followed by a file index far outside the pack.
    let mut liar = TcpStream::connect(server.local_addr()).unwrap();
    liar.set_read_timeout(Some(TIMEOUT)).unwrap();
    liar.write_all(b"M3PK\x01").unwrap();
    liar.write_all(&[0; 32]).unwrap();
    liar.write_all(&1u32.to_le_bytes()).unwrap();
    liar.write_all(&u32::MAX.to_le_bytes()).unwrap();
    let mut reply = Vec::new();
    let _ = liar.read_to_end(&mut reply);
    let manifest_bytes = std::fs::read(served.dir().join("pack.manifest")).unwrap();
    assert_eq!(reply.len(), 1 + 4 + manifest_bytes.len() + 64, "no file bytes were sent");

    let cache = Cache::new(scratch.path("cache"));
    assert!(fetch(server.local_addr(), &cache, &public, None, TIMEOUT).unwrap().is_some());
}

#[test]
fn server_refuses_a_damaged_pack_and_stops_on_drop() {
    let scratch = Scratch::new("server_lifecycle");
    let (secret, public) = keygen();
    let served = sample_pack(&scratch, "served", 1, &secret);
    let server = Server::start(loopback(), served.dir()).unwrap();
    let addr = server.local_addr();
    drop(server);
    let cache = Cache::new(scratch.path("cache"));
    assert!(matches!(fetch(addr, &cache, &public, None, TIMEOUT), Err(Error::Io(_))));

    std::fs::remove_file(served.path_of("rules.wasm").unwrap()).unwrap();
    assert!(matches!(Server::start(loopback(), served.dir()), Err(Error::BadFile { .. })));
}
