#![cfg(windows)]

use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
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
