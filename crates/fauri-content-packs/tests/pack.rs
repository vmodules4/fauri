//! Building, opening and tampering with packs on disk; the cache's view of them.

mod common;

use std::fs;

use common::{Scratch, sample_pack, sample_source};
use fauri_content_packs::{Cache, Error, MANIFEST_NAME, Pack, PublicKey, SecretKey, build, keygen};

#[test]
fn keys_survive_hex() {
    let (secret, public) = keygen();
    let again = SecretKey::from_hex(&format!("{}\n", secret.to_hex())).unwrap();
    assert_eq!(again.public(), public);
    assert_eq!(PublicKey::from_hex(&public.to_hex()).unwrap(), public);
    assert!(matches!(PublicKey::from_hex("abc"), Err(Error::BadKey)));
    assert!(!format!("{secret:?}").contains(&secret.to_hex()));
}

#[test]
fn build_then_open() {
    let scratch = Scratch::new("build_then_open");
    let (secret, public) = keygen();
    let built = sample_pack(&scratch, "pack", 3, &secret);

    let pack = Pack::open(&scratch.path("pack"), &public).unwrap();
    assert_eq!(pack.id(), built.id());
    assert_eq!(pack.id(), pack.manifest().id());
    assert_eq!(pack.manifest().name, "sample");
    assert_eq!(pack.manifest().version, 3);
    let paths: Vec<&str> = pack.manifest().files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["data/gems.txt", "models/big.bin", "rules.wasm"]);

    assert!(pack.has("data/gems.txt"));
    assert_eq!(pack.read("data/gems.txt").unwrap(), b"ruby\nemerald\n");
    assert!(pack.path_of("rules.wasm").unwrap().is_file());
    assert!(!pack.has(MANIFEST_NAME));
    assert!(pack.read(MANIFEST_NAME).is_err());
    assert!(pack.read("../pack-source/rules.wasm").is_err());
    assert!(pack.path_of("missing").is_none());
}

#[test]
fn build_refuses_a_used_output_directory() {
    let scratch = Scratch::new("build_refuses");
    let (secret, _) = keygen();
    sample_pack(&scratch, "pack", 1, &secret);
    let again = build(&scratch.path("pack-source"), &scratch.path("pack"), "sample", 2, &secret);
    assert!(matches!(again, Err(Error::Io(_))));
}

#[test]
fn flipped_byte_in_a_file_fails() {
    let scratch = Scratch::new("flipped_file");
    let (secret, public) = keygen();
    let pack = sample_pack(&scratch, "pack", 1, &secret);
    let victim = pack.path_of("models/big.bin").unwrap();
    let mut bytes = fs::read(&victim).unwrap();
    bytes[100_000] ^= 1;
    fs::write(&victim, bytes).unwrap();

    let result = Pack::open(pack.dir(), &public);
    assert!(matches!(result, Err(Error::BadFile { path }) if path == "models/big.bin"));
    // The pack opened before the damage notices it as well.
    assert!(pack.read("models/big.bin").is_err());
}

#[test]
fn flipped_byte_in_the_manifest_fails() {
    let scratch = Scratch::new("flipped_manifest");
    let (secret, public) = keygen();
    let pack = sample_pack(&scratch, "pack", 1, &secret);
    let manifest = pack.dir().join(MANIFEST_NAME);
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, text.replace("version 1", "version 9")).unwrap();
    assert!(matches!(Pack::open(pack.dir(), &public), Err(Error::BadSignature)));
}

#[test]
fn missing_file_fails() {
    let scratch = Scratch::new("missing_file");
    let (secret, public) = keygen();
    let pack = sample_pack(&scratch, "pack", 1, &secret);
    fs::remove_file(pack.path_of("rules.wasm").unwrap()).unwrap();
    assert!(matches!(Pack::open(pack.dir(), &public), Err(Error::BadFile { .. })));
}

#[test]
fn another_key_fails() {
    let scratch = Scratch::new("another_key");
    let (secret, _) = keygen();
    let (_, stranger) = keygen();
    let pack = sample_pack(&scratch, "pack", 1, &secret);
    assert!(matches!(Pack::open(pack.dir(), &stranger), Err(Error::BadSignature)));
}

#[test]
fn cache_lists_only_valid_packs() {
    let scratch = Scratch::new("cache_lists");
    let (secret, public) = keygen();
    let (other_secret, _) = keygen();
    let root = scratch.path("cache");
    let source = scratch.path("source");
    sample_source(&source);
    let cache = Cache::new(&root);
    assert!(cache.installed(&public).is_empty());

    let ids: Vec<_> = [2, 5, 3]
        .into_iter()
        .map(|version| {
            let staging = scratch.path(&format!("staging-{version}"));
            let id = build(&source, &staging, "sample", version, &secret).unwrap().id();
            fs::create_dir_all(&root).unwrap();
            fs::rename(staging, root.join(id.short())).unwrap();
            id
        })
        .collect();
    // Noise the cache must ignore: a foreign signature, a wrong directory name, a stray file.
    build(&source, &root.join("foreign"), "sample", 99, &other_secret).unwrap();
    build(&source, &root.join("misnamed"), "sample", 98, &secret).unwrap();
    fs::write(root.join("notes.txt"), "hello").unwrap();

    let versions: Vec<u32> =
        cache.installed(&public).iter().map(|pack| pack.manifest().version).collect();
    assert_eq!(versions, [2, 3, 5]);
    assert_eq!(cache.newest(&public).unwrap().id(), ids[1]);
    assert_eq!(cache.find(&ids[2], &public).unwrap().manifest().version, 3);
    assert!(cache.find(&fauri_content_packs::PackId([9; 32]), &public).is_none());
    assert!(root.join("foreign").is_dir(), "invalid directories are left alone");
}
