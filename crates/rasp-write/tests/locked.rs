#![cfg(windows)]

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const SHARING_VIOLATION: i32 = 32;

type Read = fn(&Path) -> Option<Vec<u8>>;

fn hold(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

#[test]
fn a_file_that_another_program_holds_for_a_moment_is_read() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.txt");
    std::fs::write(&path, "text").unwrap();
    let reads: [Read; 4] = [
        |path| rasp_write::read(path).ok(),
        |path| rasp_write::read_disk(path).ok(),
        |path| rasp_write::read_to_string(path).ok().map(String::into),
        rasp_write::own_file,
    ];
    for read in reads {
        let held = hold(&path);
        let program = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        assert_eq!(read(&path).unwrap(), b"text");
        program.join().unwrap();
    }
}

#[test]
fn a_file_that_stays_locked_is_told_with_the_reason_of_windows_and_waited_for_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.txt");
    std::fs::write(&path, "text").unwrap();
    let _held = hold(&path);
    let started = Instant::now();
    for _ in 0..100 {
        let error = rasp_write::read(&path).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(SHARING_VIOLATION), "{error}");
    }
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(300), "{waited:?}");
    assert!(waited < Duration::from_secs(5), "{waited:?}");
}

#[test]
fn a_file_that_rasp_itself_replaces_is_never_told_as_locked() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.txt");
    std::fs::write(&path, "0").unwrap();
    let is_over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    while !is_over.load(Ordering::Relaxed) {
                        if let Err(error) = rasp_write::read(&path) {
                            assert_eq!(error.kind(), ErrorKind::NotFound, "{error}");
                        }
                    }
                })
            })
            .collect();
        let written = (0..300).try_for_each(|number: u32| {
            rasp_write::update(&path, number.to_string(), (number + 1).to_string())
        });
        is_over.store(true, Ordering::Relaxed);
        for reader in readers {
            reader.join().unwrap();
        }
        written.unwrap();
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "300");
}

#[test]
fn a_file_that_another_program_reads_is_replaced_at_once_without_a_gap() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("kept.bin");
    std::fs::write(&path, "old").unwrap();
    for round in 0..20 {
        let text = format!("new {round}");
        let _reader = File::open(&path).unwrap();
        rasp_write::replace_without_gap(&path, &text).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        let _reader = File::open(&path).unwrap();
        let mut staged = tempfile::NamedTempFile::new_in(folder.path()).unwrap();
        staged.write_all(b"placed").unwrap();
        rasp_write::put_in_place(staged.into_temp_path(), &path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "placed");
    }
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn a_file_that_another_program_lets_nobody_remove_is_replaced_once_it_is_let_go() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("kept.bin");
    std::fs::write(&path, "old").unwrap();
    let mut options = OpenOptions::new();
    let holder = options.read(true).share_mode(1).open(&path).unwrap();
    std::thread::scope(|scope| {
        let replaced = scope.spawn(|| rasp_write::replace_without_gap(&path, "new"));
        std::thread::sleep(Duration::from_millis(50));
        drop(holder);
        replaced.join().unwrap().unwrap();
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    let holder = options.open(&path).unwrap();
    let refused = rasp_write::replace_without_gap(&path, "newer").unwrap_err();
    assert!(rasp_write::may_pass(&refused).is_some(), "{refused:?}");
    drop(holder);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}
