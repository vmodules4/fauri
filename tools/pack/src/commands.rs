//! The subcommands. Each returns the message to print on failure.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use fauri_content_packs::{Cache, Fetch, Pack, PublicKey, SecretKey, Server, Source};

use crate::args::Args;

const FETCH_TIMEOUT: Duration = Duration::from_secs(10);
/// `serve` listens on this port unless `--addr` says otherwise.
const DEFAULT_PORT: u16 = 47332;

pub fn keygen(words: &[String]) -> Result<(), String> {
    let args = Args::parse(words, &[])?;
    let [secret_file, public_file] = args.positional()?;
    let (secret, public) = fauri_content_packs::keygen();
    // `create_new`: an existing secret key is never replaced, packs signed with it would be orphaned.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(secret_file)
        .map_err(|error| format!("{secret_file}: {error}"))?;
    writeln!(file, "{}", secret.to_hex()).map_err(|error| format!("{secret_file}: {error}"))?;
    fs::write(public_file, format!("{}\n", public.to_hex()))
        .map_err(|error| format!("{public_file}: {error}"))?;
    println!("public key {}", public.to_hex());
    Ok(())
}

pub fn build(words: &[String]) -> Result<(), String> {
    let args = Args::parse(words, &["name", "version", "key", "requires"])?;
    let [source, out] = args.positional()?;
    let name = args.required("name")?;
    let version: u32 =
        args.required("version")?.parse().map_err(|_| "--version must be a u32".to_owned())?;
    let requires: u32 = match args.option("requires") {
        Some(text) => text.parse().map_err(|_| "--requires must be a u32".to_owned())?,
        None => 0,
    };
    let key = read_key(args.required("key")?, SecretKey::from_hex)?;
    let pack = fauri_content_packs::build_requiring(Path::new(source), Path::new(out), name, version, requires, &key)
        .map_err(|error| error.to_string())?;
    println!("{}", pack.id());
    Ok(())
}

pub fn verify(words: &[String]) -> Result<(), String> {
    let args = Args::parse(words, &["pub"])?;
    let [dir] = args.positional()?;
    let key = read_key(args.required("pub")?, PublicKey::from_hex)?;
    let pack = Pack::open(Path::new(dir), &key).map_err(|error| error.to_string())?;
    describe("ok", &pack);
    Ok(())
}

pub fn serve(words: &[String]) -> Result<(), String> {
    let args = Args::parse(words, &["addr"])?;
    let [dir] = args.positional()?;
    let addr = match args.option("addr") {
        Some(text) => resolve(text)?,
        None => SocketAddr::from(([0, 0, 0, 0], DEFAULT_PORT)),
    };
    let server = Server::start_with_log(addr, Path::new(dir), |client| match &client.result {
        Ok(served) => println!("{} {served:?}", client.peer),
        Err(error) => println!("{} failed: {error}", client.peer),
    })
    .map_err(|error| error.to_string())?;
    println!("serving {} on {}", server.pack_id(), server.local_addr());
    // The server works on its own threads; this one only has to stay alive.
    loop {
        std::thread::park();
    }
}

pub fn fetch(words: &[String]) -> Result<(), String> {
    let args = Args::parse(words, &["pub"])?;
    let [host, cache_dir] = args.positional()?;
    let key = read_key(args.required("pub")?, PublicKey::from_hex)?;
    let cache = Cache::new(cache_dir);
    let have = cache.newest(&key);
    if let Some(pack) = &have {
        describe("have", pack);
    }
    let have_id = have.map(|pack| pack.id());
    if host.starts_with("http://") || host.starts_with("https://") {
        let request = Fetch { key: &key, have: have_id, level: u32::MAX, timeout: FETCH_TIMEOUT, progress: None };
        match fauri_content_packs::fetch_from(&Source::Http(host.trim_end_matches('/').to_owned()), &cache, &request) {
            Ok(Some(pack)) => describe("fetched", &pack),
            Ok(None) => println!("up to date"),
            Err(error) => return Err(error.to_string()),
        }
        return Ok(());
    }
    // A name like `localhost` gives several addresses (::1, 127.0.0.1) and the server
    // listens on one of them, so an i/o failure moves on to the next.
    let mut failure = format!("{host}: no address found");
    for addr in host.to_socket_addrs().map_err(|error| format!("{host}: {error}"))? {
        match fauri_content_packs::fetch(addr, &cache, &key, have_id, FETCH_TIMEOUT) {
            Ok(Some(pack)) => describe("fetched", &pack),
            Ok(None) => println!("up to date"),
            Err(fauri_content_packs::Error::Io(error)) => {
                failure = format!("{addr}: {error}");
                continue;
            }
            Err(error) => return Err(error.to_string()),
        }
        return Ok(());
    }
    Err(failure)
}

pub fn prune(words: &[String]) -> Result<(), String> {
    let args = Args::parse(words, &["pub", "keep"])?;
    let [cache_dir] = args.positional()?;
    let key = read_key(args.required("pub")?, PublicKey::from_hex)?;
    let keep: usize = args.option("keep").unwrap_or("2").parse().map_err(|_| "--keep must be a number".to_owned())?;
    let removed = Cache::new(cache_dir).prune(&key, keep, None);
    println!("removed {removed} director{}", if removed == 1 { "y" } else { "ies" });
    Ok(())
}

fn describe(what: &str, pack: &Pack) {
    let manifest = pack.manifest();
    let bytes: u64 = manifest.files.iter().map(|file| file.size).sum();
    println!(
        "{what} {} \"{}\" version {} ({} files, {bytes} bytes) in {}",
        pack.id(),
        manifest.name,
        manifest.version,
        manifest.files.len(),
        pack.dir().display()
    );
}

fn read_key<K>(file: &str, parse: fn(&str) -> Result<K, fauri_content_packs::Error>) -> Result<K, String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    parse(&text).map_err(|error| format!("{file}: {error}"))
}

fn resolve(text: &str) -> Result<SocketAddr, String> {
    let mut found = text.to_socket_addrs().map_err(|error| format!("{text}: {error}"))?;
    found.next().ok_or_else(|| format!("{text}: no address found"))
}
