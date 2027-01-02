use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn file(name: &str) -> (TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(name);
    fs::write(&path, "a long original text").unwrap();
    (directory, path)
}

#[test]
fn the_old_file_stays_complete_until_the_new_one_takes_its_place() {
    let (directory, path) = file("a.txt");
    let before = fs::File::open(&path).unwrap();
    rasp_write::replace(&path, "new").unwrap();
    assert_eq!(
        std::io::read_to_string(before).unwrap(),
        "a long original text"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(names(directory.path()), ["a.txt"]);
}

#[test]
fn a_file_is_found_at_every_moment_of_its_replacement() {
    let (_directory, path) = file("a.json");
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            for round in 0..500 {
                rasp_write::replace(&path, format!("text {round}")).unwrap();
            }
        });
        let real = fs::canonicalize(path.parent().unwrap()).unwrap();
        while !writer.is_finished() {
            let text = rasp_write::read_to_string(&path).unwrap();
            assert!(text.contains("text"), "{text}");
            assert!(rasp_write::metadata(&path).unwrap().is_file());
            assert!(rasp_write::is_file(&path));
            assert!(rasp_write::is_there(&path));
            assert!(rasp_write::exists(&path));
            assert!(rasp_write::symlink_metadata(&path).unwrap().is_file());
            assert_eq!(
                rasp_write::canonicalize(&path).unwrap(),
                real.join("a.json")
            );
            let listed = rasp_write::list(&real).unwrap();
            assert!(listed.iter().any(|entry| entry.file_name() == "a.json"));
        }
    });
}

#[test]
fn a_missing_file_is_created() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("new.txt");
    rasp_write::replace(&path, "new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
}

#[test]
fn a_file_with_a_very_long_path_is_created_and_saved() {
    let directory = tempfile::tempdir().unwrap();
    let mut folder = directory.path().to_path_buf();
    folder.extend(std::iter::repeat_n("a folder with a long name, ä", 12));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("a.txt");
    assert!(path.as_os_str().len() > 300);
    rasp_write::create_new(&path, "one").unwrap();
    rasp_write::update(&path, "one", "two").unwrap();
    rasp_write::replace(&path, "three").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "three");
    assert_eq!(names(&folder), ["a.txt"]);
}

#[test]
fn only_a_name_that_gets_a_file_of_its_own_leaves_a_hard_link() {
    let (directory, path) = file("a.txt");
    let link = directory.path().join("b.txt");
    fs::hard_link(&path, &link).unwrap();
    rasp_write::replace(&path, "both").unwrap();
    assert_eq!(fs::read_to_string(&link).unwrap(), "both");
    rasp_write::replace_this_name(&path, "new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(fs::read_to_string(&link).unwrap(), "both");
    assert_eq!(names(directory.path()), ["a.txt", "b.txt"]);
}

#[test]
fn a_read_only_file_is_refused_and_unchanged() {
    let (directory, path) = file("a.txt");
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions).unwrap();
    let writable = fs::OpenOptions::new().write(true).open(&path).is_ok();
    assert_eq!(rasp_write::replace(&path, "new").is_ok(), writable);
    let expected = if writable {
        "new"
    } else {
        "a long original text"
    };
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert!(fs::metadata(&path).unwrap().permissions().readonly());
    assert_eq!(names(directory.path()), ["a.txt"]);
}

#[test]
fn a_symlink_stays_and_its_target_changes() {
    let (directory, path) = file("a.txt");
    let link = directory.path().join("link.txt");
    #[cfg(unix)]
    std::os::unix::fs::symlink("a.txt", &link).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_file("a.txt", &link).is_err() {
        return;
    }
    rasp_write::replace(&link, "new").unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};

    use super::{file, fs, names};

    #[test]
    fn the_mode_is_kept() {
        for mode in [0o600, 0o640, 0o755, 0o666] {
            let (_directory, path) = file("a.sh");
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            rasp_write::replace(&path, "new").unwrap();
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o7777, mode);
        }
    }

    #[test]
    fn the_right_to_run_as_the_owner_is_kept() {
        let (_directory, path) = file("tool");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o6755)).unwrap();
        rasp_write::replace(&path, "new").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
            0o6755
        );
    }

    #[test]
    fn the_capabilities_of_a_program_are_kept() {
        let (_directory, path) = file("tool");
        let shown = path.to_str().unwrap();
        if run("setcap", &["cap_net_raw=ep", shown]).is_none() {
            return;
        }
        rasp_write::replace(&path, "new").unwrap();
        let kept = run("getcap", &[shown]).unwrap();
        assert!(kept.contains("cap_net_raw=ep"), "{kept}");
    }

    #[test]
    fn a_dangling_symlink_creates_its_target() {
        let (directory, _) = file("a.txt");
        let link = directory.path().join("link.txt");
        symlink("missing.txt", &link).unwrap();
        rasp_write::replace(&link, "new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(
            fs::read_to_string(directory.path().join("missing.txt")).unwrap(),
            "new"
        );
    }

    #[test]
    fn a_directory_that_takes_no_new_files_leaves_the_file_alone() {
        let (directory, path) = file("a.txt");
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let probe = directory.path().join("probe");
        let takes_files = fs::write(&probe, "").is_ok();
        drop(fs::remove_file(&probe));
        let replaced = rasp_write::replace(&path, "new");
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(replaced.is_ok(), takes_files);
        let expected = if takes_files {
            "new"
        } else {
            "a long original text"
        };
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        assert_eq!(names(directory.path()), ["a.txt"]);
    }

    #[test]
    fn a_new_file_gets_the_mode_of_any_new_file() {
        let (directory, path) = file("a.txt");
        let created = directory.path().join("new.txt");
        rasp_write::replace(&created, "new").unwrap();
        assert_eq!(
            fs::metadata(&created).unwrap().mode(),
            fs::metadata(&path).unwrap().mode()
        );
        assert_eq!(names(directory.path()), ["a.txt", "new.txt"]);
    }

    #[test]
    fn extended_attributes_are_kept() {
        let (_directory, path) = file("a.txt");
        let set = |value: &str| {
            if cfg!(target_os = "macos") {
                run("xattr", &["-w", "user.note", value, path.to_str().unwrap()])
            } else {
                run(
                    "setfattr",
                    &["-n", "user.note", "-v", value, path.to_str().unwrap()],
                )
            }
        };
        let get = || {
            if cfg!(target_os = "macos") {
                run("xattr", &["-p", "user.note", path.to_str().unwrap()])
            } else {
                run(
                    "getfattr",
                    &["--only-values", "-n", "user.note", path.to_str().unwrap()],
                )
            }
        };
        if set("kept").is_none() {
            return;
        }
        rasp_write::replace(&path, "new").unwrap();
        assert_eq!(get().unwrap().trim(), "kept");
    }

    #[test]
    fn an_access_list_is_kept() {
        let (_directory, path) = file("a.txt");
        let shown = path.to_str().unwrap();
        let (set, get): (&[&str], &[&str]) = if cfg!(target_os = "macos") {
            (&["chmod", "+a", "everyone allow read"], &["ls", "-le"])
        } else {
            (&["setfacl", "-m", "u:65534:rw"], &["getfacl", "-p"])
        };
        let run_on = |command: &[&str]| {
            let mut args = command[1..].to_vec();
            args.push(shown);
            run(command[0], &args)
        };
        if run_on(set).is_none() {
            return;
        }
        rasp_write::replace(&path, "new").unwrap();
        let access = run_on(get).unwrap();
        assert!(
            access.contains("everyone allow read") || access.contains("user:nobody:rw"),
            "{access}"
        );
    }

    fn run(program: &str, args: &[&str]) -> Option<String> {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8(output.stdout).unwrap())
    }
}

#[cfg(windows)]
#[test]
fn an_explicit_access_list_is_kept() {
    let (_directory, path) = file("a.txt");
    let icacls = |args: &[&str]| {
        let output = std::process::Command::new("icacls")
            .arg(&path)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    icacls(&["/grant", "*S-1-1-0:(R)"]);
    let before = icacls(&[]);
    rasp_write::replace(&path, "new").unwrap();
    assert_eq!(icacls(&[]), before);
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
}

#[cfg(windows)]
#[test]
fn a_hidden_file_stays_hidden() {
    use std::os::windows::fs::MetadataExt as _;
    let (_directory, path) = file("a.txt");
    let status = std::process::Command::new("attrib")
        .arg("+h")
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    rasp_write::replace(&path, "new").unwrap();
    assert_eq!(fs::metadata(&path).unwrap().file_attributes() & 2, 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
}

#[test]
fn a_file_that_a_killed_run_left_is_removed_later() {
    let folder = tempfile::tempdir().unwrap();
    let write = |name: &str, hours: u64| {
        let path = folder.path().join(name);
        fs::write(&path, "half").unwrap();
        let written = SystemTime::now() - Duration::from_hours(hours);
        let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(written).unwrap();
        path
    };
    let forgotten = write(".rasp-aB3xY9.tmp", 1);
    let kept = [
        write(".rasp-aB3xY8.tmp", 0),
        write(".rasp-notes.tmp", 1),
        write(".rasp-aB3xY9.txt", 1),
        write("rasp-aB3xY9.tmp", 1),
    ];
    let path = write("a.txt", 1);
    rasp_write::replace(&path, "new").unwrap();
    assert!(!forgotten.exists());
    for path in kept {
        assert!(path.exists(), "{}", path.display());
    }
}

#[cfg(windows)]
#[test]
fn a_file_that_another_program_holds_is_left_alone_until_it_lets_go() {
    use std::os::windows::fs::OpenOptionsExt as _;
    const READ: u32 = 1;
    const READ_WRITE_DELETE: u32 = 7;

    let (directory, path) = file("a.txt");
    let open = |share| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(share)
            .open(&path)
            .unwrap()
    };
    let old = fs::read(&path).unwrap();
    let held = open(READ);
    assert!(rasp_write::replace(&path, "new").is_err());
    drop(held);
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(names(directory.path()), ["a.txt"]);
    let shared = open(READ_WRITE_DELETE);
    rasp_write::replace(&path, "new").unwrap();
    drop(shared);
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(names(directory.path()), ["a.txt"]);
}

#[cfg(windows)]
#[test]
fn a_file_that_another_program_holds_for_a_moment_is_replaced() {
    use std::os::windows::fs::OpenOptionsExt as _;
    const NOTHING: u32 = 0;
    const READ: u32 = 1;

    for share in [NOTHING, READ] {
        let (directory, path) = file("a.txt");
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(share)
            .open(&path)
            .unwrap();
        let program = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(held);
        });
        rasp_write::update(&path, "a long original text", "new").unwrap();
        program.join().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(names(directory.path()), ["a.txt"]);
    }
}

#[cfg(windows)]
#[test]
fn the_reason_of_windows_is_kept_when_a_file_cannot_be_replaced() {
    use std::os::windows::fs::OpenOptionsExt as _;
    const SHARING_VIOLATION: i32 = 32;
    const READ_WRITE: u32 = 3;

    let (_directory, path) = file("a.txt");
    let _held = fs::OpenOptions::new()
        .read(true)
        .share_mode(READ_WRITE)
        .open(&path)
        .unwrap();
    let error = rasp_write::update(&path, "a long original text", "new").unwrap_err();
    assert_eq!(error.raw_os_error(), Some(SHARING_VIOLATION), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "a long original text");
}

#[cfg(windows)]
#[test]
fn a_file_without_the_archive_mark_is_saved() {
    let (_directory, path) = file("a.txt");
    let status = std::process::Command::new("attrib")
        .arg("-a")
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    rasp_write::update(&path, "a long original text", "new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
}

#[test]
fn only_the_text_that_was_read_is_removed() {
    let (directory, path) = file("a.txt");
    let error = rasp_write::remove(&path, "another text").unwrap_err();
    assert!(error.to_string().contains("changed while"), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "a long original text");
    rasp_write::remove(&path, "a long original text").unwrap();
    assert!(names(directory.path()).is_empty());
    let error = rasp_write::remove(&path, "a long original text").unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn a_file_moves_only_to_a_free_name() {
    let (directory, path) = file("a.txt");
    let other = directory.path().join("b.txt");
    fs::write(&other, "taken").unwrap();
    let error = rasp_write::move_new(&path, &other).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(names(directory.path()), ["a.txt", "b.txt"]);
    assert_eq!(fs::read_to_string(&other).unwrap(), "taken");
    rasp_write::move_new(&path, &directory.path().join("c.txt")).unwrap();
    assert_eq!(names(directory.path()), ["b.txt", "c.txt"]);
}

#[test]
fn a_file_that_already_holds_the_new_text_is_no_change() {
    let (_directory, path) = file("a");
    rasp_write::update(&path, "read before", fs::read(&path).unwrap()).unwrap();
}

#[test]
fn a_file_that_changed_since_it_was_read_is_left_alone() {
    let (directory, path) = file("a.txt");
    let error = rasp_write::update(&path, "another text", "new").unwrap_err();
    assert!(error.to_string().contains("changed while"), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "a long original text");
    rasp_write::update(&path, "a long original text", "new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    fs::remove_file(&path).unwrap();
    drop(rasp_write::update(&path, "new", "newer").unwrap_err());
    assert!(names(directory.path()).is_empty());
}

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
#[test]
fn a_save_at_any_moment_of_a_replacement_survives() {
    let (directory, path) = file("a.txt");
    let saved = tempfile::tempdir_in(directory.path()).unwrap();
    for round in 0..3000_u32 {
        let read = fs::read(&path).unwrap();
        let save = saved.path().join("save");
        fs::write(&save, format!("save {round}")).unwrap();
        std::thread::scope(|scope| {
            drop(scope.spawn(|| {
                for _ in 0..(round % 60) * 100 {
                    std::hint::spin_loop();
                }
                fs::rename(&save, &path).unwrap();
            }));
            drop(rasp_write::update(&path, &read, format!("fixed {round}")));
        });
        let now = fs::read_to_string(&path).unwrap();
        assert_eq!(now, format!("save {round}"));
    }
    drop(saved);
    assert_eq!(names(directory.path()), ["a.txt"]);
}
