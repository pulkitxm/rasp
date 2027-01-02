use std::fs;
use std::path::{Path, PathBuf};

use rasp_write::{Fix, update_all};
use tempfile::TempDir;

const OLD: &str = "a long original text";

struct Linked {
    directory: TempDir,
    here: PathBuf,
    beside: PathBuf,
    elsewhere: PathBuf,
}

impl Linked {
    fn new(text: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("in")).unwrap();
        fs::create_dir(directory.path().join("an other")).unwrap();
        let here = directory.path().join("in/a.txt");
        let beside = directory.path().join("in/b.txt");
        let elsewhere = directory.path().join("an other/é.txt");
        fs::write(&here, text).unwrap();
        fs::hard_link(&here, &beside).unwrap();
        fs::hard_link(&here, &elsewhere).unwrap();
        Self {
            directory,
            here,
            beside,
            elsewhere,
        }
    }

    fn assert_all_hold(&self, text: &str) {
        for path in [&self.here, &self.beside, &self.elsewhere] {
            assert_eq!(
                fs::read_to_string(path).unwrap(),
                text,
                "{}",
                path.display()
            );
        }
        assert_eq!(names(self.here.parent().unwrap()), ["a.txt", "b.txt"]);
        fs::write(&self.beside, "one file").unwrap();
        for path in [&self.here, &self.elsewhere] {
            assert_eq!(fs::read_to_string(path).unwrap(), "one file");
        }
        fs::write(&self.beside, text).unwrap();
    }
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn every_name_gets_the_new_text() {
    let long = "é long text\r\n".repeat(50_000);
    for old in [OLD, "", &long] {
        for new in [
            "new",
            "",
            "a long original te",
            OLD,
            "\u{feff}other\r\nend",
            &long,
        ] {
            let file = Linked::new(old);
            rasp_write::replace(&file.here, new).unwrap();
            file.assert_all_hold(new);
            rasp_write::update(&file.elsewhere, new, "last").unwrap();
            file.assert_all_hold("last");
        }
    }
}

#[test]
fn a_file_with_links_can_be_left_for_later() {
    let file = Linked::new(OLD);
    assert!(!rasp_write::update_unless_linked(&file.here, OLD, "new").unwrap());
    file.assert_all_hold(OLD);
    for name in [&file.beside, &file.elsewhere] {
        fs::remove_file(name).unwrap();
    }
    assert!(rasp_write::update_unless_linked(&file.here, OLD, "new").unwrap());
    assert_eq!(fs::read_to_string(&file.here).unwrap(), "new");
}

#[test]
fn a_read_only_file_is_refused_and_unchanged() {
    let file = Linked::new(OLD);
    let before = fs::metadata(&file.here).unwrap().permissions();
    let mut permissions = before.clone();
    permissions.set_readonly(true);
    fs::set_permissions(&file.here, permissions).unwrap();
    let is_writable = fs::OpenOptions::new().write(true).open(&file.here).is_ok();
    assert_eq!(
        rasp_write::replace(&file.beside, "new").is_ok(),
        is_writable
    );
    assert!(fs::metadata(&file.here).unwrap().permissions().readonly());
    fs::set_permissions(&file.here, before).unwrap();
    file.assert_all_hold(if is_writable { "new" } else { OLD });
}

#[test]
fn a_symlink_to_a_file_with_links_stays() {
    let file = Linked::new(OLD);
    let link = file.directory.path().join("link.txt");
    #[cfg(unix)]
    std::os::unix::fs::symlink("in/a.txt", &link).unwrap();
    #[cfg(windows)]
    if std::os::windows::fs::symlink_file("in\\a.txt", &link).is_err() {
        return;
    }
    rasp_write::update(&link, OLD, "new").unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    file.assert_all_hold("new");
}

#[test]
fn threads_that_write_two_names_leave_one_whole_text() {
    let texts: Vec<String> = (0..8).map(|n| format!("{n}\n").repeat(9000 + n)).collect();
    let file = Linked::new(OLD);
    std::thread::scope(|scope| {
        for (text, path) in texts
            .iter()
            .zip([&file.here, &file.elsewhere].into_iter().cycle())
        {
            _ = scope.spawn(move || rasp_write::replace(path, text).unwrap());
        }
    });
    let left = fs::read_to_string(&file.beside).unwrap();
    assert!(texts.contains(&left), "{} bytes", left.len());
    file.assert_all_hold(&left);
}

#[test]
fn names_that_ask_for_one_text_get_it() {
    let one = Linked::new(OLD);
    let two = Linked::new("two");
    let alone = one.directory.path().join("alone.txt");
    fs::write(&alone, "alone").unwrap();
    let fixes = [
        Fix::new(&one.here, OLD, "new"),
        Fix::new(&alone, "alone", "changed"),
        Fix::new(&one.elsewhere, OLD, "new"),
        Fix::new(&two.beside, "two", "changed too"),
    ];
    let checked = [&one.here, &one.elsewhere, &alone, &two.beside];
    for written in update_all(&fixes, checked.map(PathBuf::as_path)) {
        written.unwrap();
    }
    assert_eq!(fs::read_to_string(&alone).unwrap(), "changed");
    one.assert_all_hold("new");
    two.assert_all_hold("changed too");
}

#[test]
fn names_that_ask_for_different_texts_leave_the_file_alone() {
    for others in [
        vec![Some("another")],
        vec![None],
        vec![Some("new"), None],
        vec![Some("new"), Some("another")],
    ] {
        let file = Linked::new(OLD);
        let apart = Linked::new("apart");
        let mut fixes = vec![
            Fix::new(&file.here, OLD, "new"),
            Fix::new(&apart.here, "apart", "new"),
        ];
        let mut checked = vec![file.here.as_path(), &apart.here];
        for (path, text) in [&file.beside, &file.elsewhere].into_iter().zip(&others) {
            checked.push(path);
            fixes.extend(text.map(|text| Fix::new(path, OLD, text)));
        }
        let written = update_all(&fixes, checked);
        for (fix, written) in fixes.iter().zip(written) {
            if fix.path == apart.here {
                written.unwrap();
                continue;
            }
            let error = written.unwrap_err().to_string();
            assert!(error.contains("it is the same file as "), "{error}");
            assert!(
                !error.contains(&*fix.path.to_string_lossy()),
                "{error} names itself"
            );
        }
        file.assert_all_hold(OLD);
        apart.assert_all_hold("new");
    }
}

#[test]
fn a_file_that_another_run_wrote_first_is_no_dispute() {
    let directory = tempfile::tempdir().unwrap();
    let [first, second] = ["a.txt", "b.txt"].map(|name| directory.path().join(name));
    fs::write(&first, "new\n").unwrap();
    fs::hard_link(&first, &second).unwrap();
    let fixes = [Fix::new(&first, "old\n", "new\n")];
    let update = || {
        let names = [first.as_path(), second.as_path()];
        rasp_write::update_linked(&fixes, names).remove(0)
    };
    update().unwrap();
    fs::write(&first, "other\n").unwrap();
    let error = update().unwrap_err().to_string();
    assert!(error.contains("changed while rasp was running"), "{error}");
    assert_eq!(fs::read_to_string(&second).unwrap(), "other\n");
    fs::write(&first, "old\n").unwrap();
    let error = update().unwrap_err().to_string();
    assert!(error.contains("it is the same file as "), "{error}");
}

#[test]
fn a_name_that_was_read_before_another_program_saved_it_is_not_written() {
    let file = Linked::new(OLD);
    let fixes = [
        Fix::new(&file.here, OLD, "new"),
        Fix::new(&file.beside, "saved since", "new"),
    ];
    for written in update_all(&fixes, []) {
        let error = written.unwrap_err().to_string();
        assert!(error.contains("changed while rasp was running"), "{error}");
    }
    file.assert_all_hold(OLD);
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    use super::{Linked, OLD, fs};
    #[cfg(target_os = "linux")]
    use super::{Path, names};

    #[test]
    fn the_inode_the_mode_and_the_owner_are_kept() {
        for mode in [0o600, 0o640, 0o755, 0o666, 0o4755, 0o2755] {
            let file = Linked::new(OLD);
            fs::set_permissions(&file.here, fs::Permissions::from_mode(mode)).unwrap();
            let kept = std::os::unix::fs::chown(&file.here, Some(65534), Some(65534)).is_ok();
            fs::set_permissions(&file.here, fs::Permissions::from_mode(mode)).unwrap();
            let before = fs::metadata(&file.here).unwrap();
            rasp_write::replace(&file.here, "new").unwrap();
            let after = fs::metadata(&file.elsewhere).unwrap();
            assert_eq!(after.mode(), before.mode(), "{mode:o}");
            assert_eq!((after.ino(), after.nlink()), (before.ino(), 3));
            assert_eq!((after.uid(), after.gid()), (before.uid(), before.gid()));
            assert!(!kept || after.uid() == 65534);
            file.assert_all_hold("new");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn extended_attributes_and_access_lists_are_kept() {
        const VERSION: [u8; 4] = [2, 0, 0, 0];
        const NO_ID: u32 = u32::MAX;
        let entries: [(u16, u16, u32); 5] = [
            (0x01, 6, NO_ID),
            (0x02, 6, 65534),
            (0x04, 4, NO_ID),
            (0x10, 6, NO_ID),
            (0x20, 4, NO_ID),
        ];
        let mut access = VERSION.to_vec();
        for (tag, rights, id) in entries {
            access.extend(tag.to_le_bytes());
            access.extend(rights.to_le_bytes());
            access.extend(id.to_le_bytes());
        }
        let file = Linked::new(OLD);
        let wanted = [
            ("user.note", b"kept".to_vec()),
            ("system.posix_acl_access", access),
        ];
        for (name, value) in &wanted {
            xattr::set(&file.here, name, value).unwrap();
        }
        rasp_write::replace(&file.here, "a new text that is longer than the old").unwrap();
        for (name, value) in wanted {
            assert_eq!(xattr::get(&file.elsewhere, name).unwrap(), Some(value));
        }
    }

    #[test]
    fn a_program_that_runs_as_its_owner_still_does() {
        const SET_USER: u32 = 0o4755;
        let file = Linked::new(OLD);
        let alone = file.directory.path().join("alone.txt");
        fs::write(&alone, OLD).unwrap();
        for path in [&file.here, &alone] {
            fs::set_permissions(path, fs::Permissions::from_mode(SET_USER)).unwrap();
            rasp_write::replace(path, "a new text that is longer than the old").unwrap();
            let mode = fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o7777, SET_USER, "{}", path.display());
            assert_ne!(fs::read_to_string(path).unwrap(), OLD);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_capability_is_kept() {
        const NAME: &str = "security.capability";
        const BIND_LOW_PORTS: [u8; 20] =
            [1, 0, 0, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let file = Linked::new(OLD);
        let alone = file.directory.path().join("alone.txt");
        fs::write(&alone, OLD).unwrap();
        for path in [&file.here, &alone] {
            if let Err(error) = xattr::set(path, NAME, &BIND_LOW_PORTS) {
                assert_ne!(fs::metadata(path).unwrap().uid(), 0, "{error}");
                assert!(
                    passes_as_root("unix::a_capability_is_kept")
                        || std::env::var_os("CI").is_none(),
                    "CI can give a file a capability"
                );
                return;
            }
            rasp_write::replace(path, "new").unwrap();
            let kept = xattr::get(path, NAME).unwrap();
            assert_eq!(kept.as_deref(), Some(&BIND_LOW_PORTS[..]));
            assert_eq!(fs::read_to_string(path).unwrap(), "new");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn extended_attributes_and_access_lists_are_kept() {
        let run = |command: &[&str]| {
            let (program, args) = command.split_first().unwrap();
            let output = std::process::Command::new(program)
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "{command:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        let file = Linked::new(OLD);
        let path = file.here.to_str().unwrap();
        _ = run(&["xattr", "-w", "user.note", "kept", path]);
        _ = run(&["chmod", "+a", "everyone allow read", path]);
        rasp_write::replace(&file.here, "a new text that is longer than the old").unwrap();
        assert_eq!(run(&["xattr", "-p", "user.note", path]).trim(), "kept");
        assert!(run(&["ls", "-le", path]).contains("everyone allow read"));
    }

    #[test]
    fn a_directory_that_takes_no_new_files_leaves_the_file_alone() {
        let file = Linked::new(OLD);
        let directory = file.here.parent().unwrap();
        fs::set_permissions(directory, fs::Permissions::from_mode(0o555)).unwrap();
        let probe = directory.join("probe");
        let takes_files = fs::write(&probe, "").is_ok();
        drop(fs::remove_file(&probe));
        let replaced = rasp_write::replace(&file.here, "new");
        fs::set_permissions(directory, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(replaced.is_ok(), takes_files);
        file.assert_all_hold(if takes_files { "new" } else { OLD });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_with_little_room_leaves_the_old_or_the_new_text() {
        let place = tempfile::tempdir().unwrap();
        let Some(_disk) = Disk::mount(place.path()) else {
            assert!(
                std::env::var_os("CI").is_none(),
                "CI can mount a small disk"
            );
            return;
        };
        let old = "old text\n".repeat(4_000);
        let mut outcomes = Vec::new();
        for new in ["new text\n".repeat(9_000), "new\n".repeat(2_000)] {
            for pages in 0..32 {
                let path = place.path().join("a.txt");
                let link = place.path().join("b.txt");
                fs::write(&path, &old).unwrap();
                fs::hard_link(&path, &link).unwrap();
                fill(place.path(), pages);
                let written = rasp_write::update(&path, &old, &new);
                let expected = if written.is_ok() { &new } else { &old };
                for name in [&path, &link] {
                    assert!(
                        fs::read_to_string(name).unwrap() == *expected,
                        "{pages} pages"
                    );
                }
                assert_eq!(names(place.path()), ["a.txt", "b.txt", "filler"]);
                outcomes.push(written.is_ok());
                for name in names(place.path()) {
                    fs::remove_file(place.path().join(name)).unwrap();
                }
            }
        }
        assert!(outcomes.contains(&true) && outcomes.contains(&false));
    }

    #[cfg(target_os = "linux")]
    fn fill(place: &Path, free_pages: usize) {
        use std::io::Write as _;
        let filler = place.join("filler");
        let mut file = fs::File::create(&filler).unwrap();
        while file.write_all(&[0; 4096]).is_ok() {}
        let len = file.metadata().unwrap().len();
        file.set_len(len - 4096 * free_pages as u64).unwrap();
    }

    #[cfg(target_os = "linux")]
    struct Disk<'a>(&'a Path);

    #[cfg(target_os = "linux")]
    impl<'a> Disk<'a> {
        fn mount(place: &'a Path) -> Option<Self> {
            let options = ["-t", "tmpfs", "-o", "size=256k,mode=777", "tmpfs"];
            as_root("mount", &options, place).then(|| Self(place))
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for Disk<'_> {
        fn drop(&mut self) {
            assert!(as_root("umount", &[], self.0));
        }
    }

    #[cfg(target_os = "linux")]
    fn passes_as_root(test: &str) -> bool {
        std::process::Command::new("sudo")
            .arg("-n")
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", test])
            .output()
            .is_ok_and(|output| {
                let said = String::from_utf8_lossy(&output.stdout);
                assert!(!said.contains("1 failed"), "{said}");
                said.contains("1 passed")
            })
    }

    #[cfg(target_os = "linux")]
    fn as_root(program: &str, args: &[&str], place: &Path) -> bool {
        [&[program][..], &["sudo", "-n", program][..]]
            .iter()
            .any(|command| {
                let mut command = command.iter();
                std::process::Command::new(command.next().unwrap())
                    .args(command)
                    .args(args)
                    .arg(place)
                    .output()
                    .is_ok_and(|output| output.status.success())
            })
    }
}

#[cfg(windows)]
#[test]
fn an_access_list_and_a_hidden_file_are_kept() {
    use std::os::windows::fs::MetadataExt as _;
    let file = Linked::new(OLD);
    let run = |program: &str, args: &[&str]| {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let path = file.here.to_str().unwrap();
    _ = run("icacls", &[path, "/grant", "*S-1-1-0:(R)"]);
    _ = run("attrib", &["+h", path]);
    let before = run("icacls", &[path]);
    rasp_write::replace(&file.here, "new").unwrap();
    assert_eq!(run("icacls", &[path]), before);
    assert_eq!(fs::metadata(path).unwrap().file_attributes() & 2, 2);
    file.assert_all_hold("new");
}

#[cfg(unix)]
#[test]
fn a_file_and_a_symlink_to_it_wait_for_each_other_and_are_written_in_turn() {
    use rasp_write::{Twins, update_linked};
    let folder = tempfile::tempdir().unwrap();
    let path = |name: &str| folder.path().join(name);
    let old = "a\nb\nc\nd\ne\n";
    let all = [path("alone"), path("file"), path("link"), path("gone")];
    fs::write(&all[0], old).unwrap();
    std::os::unix::fs::symlink("file", &all[2]).unwrap();
    let write = |first: &str, second: &str| {
        fs::write(&all[1], old).unwrap();
        let twins = Twins::among(all.iter().map(PathBuf::as_path));
        assert_eq!(
            all.each_ref().map(|path| twins.has(path)),
            [false, true, true, false]
        );
        let fixes = [
            Fix::new(&all[2], old, second),
            Fix::new(&all[1], old, first),
        ];
        let written = update_linked(&fixes, all.iter().map(PathBuf::as_path));
        let written: Vec<_> = written.iter().map(Result::is_ok).collect();
        (written, fs::read_to_string(&all[1]).unwrap())
    };
    let same = "A\nb\nc\nd\ne\n";
    assert_eq!(write(same, same), (vec![true, true], same.to_owned()));
    let both = "A\nb\nc\nd\nE\n";
    assert_eq!(
        write(same, "a\nb\nc\nd\nE\n"),
        (vec![true, true], both.to_owned())
    );
    assert_eq!(
        write(same, "x\nb\nc\nd\ne\n"),
        (vec![false, true], same.to_owned()),
        "the first name in order wins, the other one is told"
    );
    assert!(fs::symlink_metadata(&all[2]).unwrap().is_symlink());
}
