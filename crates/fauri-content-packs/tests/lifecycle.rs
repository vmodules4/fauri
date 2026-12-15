//! What happens to packs over time: too new for the client, set aside after failing, old
//! versions cleaned up, download progress - and the same over plain HTTP.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

use common::{Scratch, entries, sample_pack, sample_source, write};
use fauri_content_packs::{Cache, Error, Fetch, Progress, PublicKey, Server, Source, build_requiring, fetch_from, keygen};

const TIMEOUT: Duration = Duration::from_secs(10);

fn request<'a>(key: &'a PublicKey, level: u32, progress: Option<&'a Progress>) -> Fetch<'a> {
    Fetch { key, have: None, level, timeout: TIMEOUT, progress }
}

fn tcp(server: &Server) -> Source {
    Source::Tcp(server.local_addr())
}

#[test]
fn a_pack_for_a_newer_client_is_refused() {
    let scratch = Scratch::new("newer_client");
    let (secret, public) = keygen();
    sample_source(&scratch.path("src"));
    let pack = build_requiring(&scratch.path("src"), &scratch.path("pack"), "next", 5, 3, &secret).unwrap();
    assert_eq!(pack.manifest().requires, 3);
    let server = Server::start("127.0.0.1:0".parse().unwrap(), pack.dir()).unwrap();
    let cache = Cache::new(scratch.path("cache"));

    let old = fetch_from(&tcp(&server), &cache, &request(&public, 2, None));
    assert!(matches!(old, Err(Error::NeedsNewerClient { requires: 3, level: 2 })), "{old:?}");
    assert!(cache.installed(&public).is_empty(), "nothing is downloaded");

    let new = fetch_from(&tcp(&server), &cache, &request(&public, 3, None)).unwrap().unwrap();
    assert_eq!(new.id(), pack.id());
    assert!(cache.newest_usable(&public, 2).is_none());
    assert_eq!(cache.newest_usable(&public, 3).unwrap().id(), pack.id());
}

#[test]
fn a_pack_set_aside_is_never_installed_again() {
    let scratch = Scratch::new("set_aside");
    let (secret, public) = keygen();
    let served = sample_pack(&scratch, "served", 4, &secret);
    let server = Server::start("127.0.0.1:0".parse().unwrap(), served.dir()).unwrap();
    let cache = Cache::new(scratch.path("cache"));
    let pack = fetch_from(&tcp(&server), &cache, &request(&public, 1, None)).unwrap().unwrap();

    cache.mark_broken(&pack.id(), "rules module crashed:\nunreachable").unwrap();
    cache.mark_broken(&pack.id(), "the same failure, seen again").unwrap();
    let list = std::fs::read_to_string(scratch.path("cache/broken.list")).unwrap();
    assert_eq!(list.lines().count(), 1, "recorded once");
    assert!(!scratch.path("cache").join(pack.id().short()).exists(), "its files are gone");
    assert!(cache.find(&pack.id(), &public).is_none());
    assert!(cache.newest(&public).is_none());
    assert_eq!(cache.broken(&pack.id()).unwrap(), "rules module crashed: unreachable");

    let again = fetch_from(&tcp(&server), &cache, &request(&public, 1, None));
    assert!(matches!(again, Err(Error::Broken(_))), "{again:?}");
}

#[test]
fn prune_keeps_the_newest_and_the_active_pack() {
    let scratch = Scratch::new("prune");
    let (secret, public) = keygen();
    let cache = Cache::new(scratch.path("cache"));
    std::fs::create_dir_all(scratch.path("cache")).unwrap();
    let mut ids = Vec::new();
    for version in 1..=4 {
        let staging = scratch.path(&format!("v{version}"));
        let source = scratch.path(&format!("v{version}-src"));
        sample_source(&source);
        write(&source, "version.txt", version.to_string().as_bytes());
        let pack = fauri_content_packs::build(&source, &staging, "sample", version, &secret).unwrap();
        std::fs::rename(&staging, scratch.path("cache").join(pack.id().short())).unwrap();
        ids.push(pack.id());
    }
    std::fs::create_dir_all(scratch.path("cache/.tmp-dead")).unwrap();

    // Keep the two newest, plus v1 because it is in use.
    assert_eq!(cache.prune(&public, 2, Some(ids[0])), 2);
    let versions: Vec<u32> = cache.installed(&public).iter().map(|pack| pack.manifest().version).collect();
    assert_eq!(versions, [1, 3, 4]);
    assert!(!entries(&scratch.path("cache")).iter().any(|name| name.starts_with('.')));
}

#[test]
fn progress_counts_only_what_is_downloaded() {
    let scratch = Scratch::new("progress");
    let (secret, public) = keygen();
    let served = sample_pack(&scratch, "served", 4, &secret);
    let server = Server::start("127.0.0.1:0".parse().unwrap(), served.dir()).unwrap();
    let progress = Progress::default();
    assert_eq!(progress.fraction(), None);
    fetch_from(&tcp(&server), &Cache::new(scratch.path("cache")), &request(&public, 1, Some(&progress))).unwrap();
    let total: u64 = served.manifest().files.iter().map(|file| file.size).sum();
    assert_eq!((progress.done(), progress.total()), (total, total));
    assert_eq!(progress.fraction(), Some(1.0));
}

/// A minimal static file server: GET only, one connection at a time, 404 for missing files.
fn serve_directory(root: PathBuf) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            while reader.read_line(&mut String::new()).unwrap_or(0) > 2 {}
            let path = line.split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_owned();
            let mut stream = &stream;
            match std::fs::read(root.join(&path)) {
                Ok(body) => {
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = stream.write_all(&body);
                }
                Err(_) => {
                    let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            }
        }
    });
    addr
}

#[test]
fn http_follows_latest_and_only_downloads_new_files() {
    let scratch = Scratch::new("http");
    let (secret, public) = keygen();
    // A CDN directory with two versions; `latest` points at v2.
    let site = scratch.path("site");
    let first = sample_pack(&scratch, "site/v1", 1, &secret);
    let source = scratch.path("v2-src");
    sample_source(&source);
    write(&source, "data/new.txt", b"a new file");
    let second = fauri_content_packs::build(&source, &site.join("v2"), "sample", 2, &secret).unwrap();
    write(&site, "latest", b"v2\n");
    let url = format!("http://{}", serve_directory(site.clone()));

    let cache = Cache::new(scratch.path("cache"));
    // The client already has v1: of v2 only the new file travels.
    let have = fetch_from(&Source::Http(format!("{url}/v1")), &cache, &request(&public, 1, None)).unwrap().unwrap();
    assert_eq!(have.id(), first.id());
    let progress = Progress::default();
    let fetched = fetch_from(&Source::parse(&url, 1).unwrap(), &cache, &Fetch { have: Some(have.id()), ..request(&public, 1, Some(&progress)) });
    assert_eq!(fetched.unwrap().unwrap().id(), second.id());
    assert_eq!(progress.total(), b"a new file".len() as u64);

    // Up to date: nothing more to get.
    let again = fetch_from(&Source::Http(url.clone()), &cache, &Fetch { have: Some(second.id()), ..request(&public, 1, None) });
    assert!(again.unwrap().is_none());

    // A tampered file on the server is caught.
    write(&site, "latest", b"v1");
    write(&site, "v1/data/gems.txt", b"ruby\nglass!!\n");
    let tampered = fetch_from(&Source::Http(url), &Cache::new(scratch.path("fresh")), &request(&public, 1, None));
    assert!(matches!(tampered, Err(Error::BadFile { .. })), "{tampered:?}");
}

#[test]
fn sources_parse() {
    assert_eq!(Source::parse("https://cdn.example.com/packs/", 1), Some(Source::Http("https://cdn.example.com/packs".into())));
    assert_eq!(Source::parse("127.0.0.1", 47332), Some(Source::Tcp("127.0.0.1:47332".parse().unwrap())));
    assert_eq!(Source::parse("127.0.0.1:9", 47332), Some(Source::Tcp("127.0.0.1:9".parse().unwrap())));
}
