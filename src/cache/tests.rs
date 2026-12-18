use std::path::Path;
use std::time::{Duration, SystemTime};

use super::{Computed, ResultCache};

fn compute(cache: &ResultCache, path: &Path, calls: &mut usize) -> Option<String> {
    cache.get_or_compute(path, "a.txt", |bytes| {
        *calls += 1;
        let text = String::from_utf8(bytes?).ok()?;
        Some(Computed::keep(text.to_uppercase()))
    })
}

fn age(path: &Path) {
    let old = SystemTime::now() - Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(old)
        .unwrap();
}

#[test]
fn hits_until_content_or_namespace_changes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let store = dir.path().join("store.bin");
    std::fs::write(&file, "one").unwrap();
    age(&file);
    let mut calls = 0;
    {
        let cache = ResultCache::at(store.clone(), 1);
        assert_eq!(
            compute(&cache, &file, &mut calls).as_deref(),
            Some("ONE"),
            "computed"
        );
        assert_eq!(
            compute(&cache, &file, &mut calls).as_deref(),
            Some("ONE"),
            "hit"
        );
        assert_eq!(calls, 1, "second call is a hit");
        cache.save().unwrap();
    }
    let cache = ResultCache::at(store.clone(), 1);
    assert_eq!(
        compute(&cache, &file, &mut calls).as_deref(),
        Some("ONE"),
        "persisted"
    );
    assert_eq!(calls, 1, "loaded from disk");
    let other = ResultCache::at(store, 2);
    assert_eq!(
        compute(&other, &file, &mut calls).as_deref(),
        Some("ONE"),
        "recomputed"
    );
    assert_eq!(calls, 2, "namespace change misses");
    std::fs::write(&file, "two").unwrap();
    age(&file);
    assert_eq!(
        compute(&cache, &file, &mut calls).as_deref(),
        Some("TWO"),
        "new content"
    );
    assert_eq!(calls, 3, "content change misses");
}

#[test]
fn same_stamp_with_new_content_is_caught_by_the_hash() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "abc").unwrap();
    let cache = ResultCache::at(dir.path().join("store.bin"), 1);
    let mut calls = 0;
    assert_eq!(
        compute(&cache, &file, &mut calls).as_deref(),
        Some("ABC"),
        "first"
    );
    std::fs::write(&file, "xyz").unwrap();
    assert_eq!(
        compute(&cache, &file, &mut calls).as_deref(),
        Some("XYZ"),
        "racy edit"
    );
    assert_eq!(calls, 2, "recently modified files are always hashed");
}

#[test]
fn skipped_results_are_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "abc").unwrap();
    let cache = ResultCache::at(dir.path().join("store.bin"), 1);
    let mut calls = 0;
    for _ in 0..2 {
        let value: Option<u8> = cache.get_or_compute(&file, "a.txt", |_| {
            calls += 1;
            Some(Computed::skip(1))
        });
        assert_eq!(value, Some(1), "value returned");
    }
    assert_eq!(calls, 2, "never cached");
}

#[test]
fn corrupt_store_starts_empty() {
    assert!(super::decode(b"RASPRC02\xff\xff").is_none(), "truncated");
    assert!(super::decode(b"nope").is_none(), "bad magic");
    let encoded = super::encode(&std::collections::HashMap::new());
    assert_eq!(
        super::decode(&encoded).map(|m| m.len()),
        Some(0),
        "empty roundtrip"
    );
}
