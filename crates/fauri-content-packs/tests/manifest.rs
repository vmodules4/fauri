//! Manifest text format: round trip, strictness, path sanitisation.

use fauri_content_packs::{Error, FileEntry, MAX_FILE_BYTES, Manifest, PackId};

fn sample() -> Manifest {
    Manifest {
        name: "Winter pack, second try".to_owned(),
        version: 7,
        requires: 0,
        files: vec![
            FileEntry { path: "data/gems.txt".to_owned(), size: 13, hash: [0xab; 32] },
            FileEntry { path: "rules.wasm".to_owned(), size: 0, hash: [1; 32] },
        ],
    }
}

fn with_path(path: &str) -> Vec<u8> {
    format!("m3-pack 1\nname x\nversion 1\nfile {} 1 {path}\n", "00".repeat(32)).into_bytes()
}

#[test]
fn round_trip() {
    let manifest = sample();
    let bytes = manifest.to_bytes();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.starts_with("m3-pack 1\nname Winter pack, second try\nversion 7\nfile abab"));
    assert!(text.ends_with(" 0 rules.wasm\n"));
    assert_eq!(Manifest::parse(&bytes).unwrap(), manifest);
}

#[test]
fn id_is_the_hash_of_the_bytes() {
    let id = sample().id();
    assert_eq!(id.to_string().len(), 64);
    assert_eq!(id.short(), id.to_string()[..16]);
    assert_eq!(PackId::from_hex(&id.to_string()), Some(id));
    let mut other = sample();
    other.version = 8;
    assert_ne!(other.id(), id);
}

#[test]
fn unsafe_paths_are_rejected() {
    assert!(Manifest::parse(&with_path("ok/file.txt")).is_ok());
    let hostile = [
        "../x", "/x", "a\\b", "c:/x", "a/../b", "a//b", "./a", "a/", "", "pack.manifest",
        "pack.sig", "a/nul.txt", "COM1", "a./b", "a\tb",
    ];
    for path in hostile {
        let result = Manifest::parse(&with_path(path));
        assert!(matches!(result, Err(Error::BadManifest(_))), "accepted {path:?}");
    }
}

#[test]
fn non_canonical_text_is_rejected() {
    let good = String::from_utf8(sample().to_bytes()).unwrap();
    let variants = [
        good.replace('\n', "\r\n"),
        good.replace("version 7", "version +7"),
        good.replace("abab", "ABAB"),
        good.replace("m3-pack 1", "m3-pack 2"),
        good.replace("version 7\n", "version 7\n\n"),
        good.trim_end().to_owned(),
        format!("{good}junk\n"),
    ];
    for text in variants {
        assert!(Manifest::parse(text.as_bytes()).is_err(), "accepted {text:?}");
    }
}

#[test]
fn unsorted_and_repeated_files_are_rejected() {
    let mut manifest = sample();
    manifest.files.swap(0, 1);
    assert!(Manifest::parse(&manifest.to_bytes()).is_err());
    let mut manifest = sample();
    manifest.files[1] = manifest.files[0].clone();
    assert!(Manifest::parse(&manifest.to_bytes()).is_err());
}

#[test]
fn limits_are_enforced() {
    let mut manifest = sample();
    manifest.files[0].size = MAX_FILE_BYTES + 1;
    assert!(matches!(Manifest::parse(&manifest.to_bytes()), Err(Error::TooLarge(_))));

    let mut manifest = sample();
    manifest.files = (0..9)
        .map(|n| FileEntry { path: format!("f{n}"), size: MAX_FILE_BYTES, hash: [0; 32] })
        .collect();
    assert!(matches!(Manifest::parse(&manifest.to_bytes()), Err(Error::TooLarge(_))));

    let mut manifest = sample();
    manifest.files =
        (0..4097).map(|n| FileEntry { path: format!("f{n:05}"), size: 1, hash: [0; 32] }).collect();
    assert!(matches!(Manifest::parse(&manifest.to_bytes()), Err(Error::TooLarge(_))));
}
