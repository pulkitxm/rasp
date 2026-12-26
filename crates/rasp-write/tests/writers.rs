use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rasp_write::Writers;
use tempfile::TempDir;

const OLD: &str = "a long original text";

fn repository(files: usize) -> (TempDir, Vec<PathBuf>) {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join(".git")).unwrap();
    fs::write(folder.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let paths: Vec<PathBuf> = (0..files)
        .map(|n| folder.path().join(format!("{} f/{n}.txt", n % 7)))
        .collect();
    for path in &paths {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, OLD).unwrap();
    }
    (folder, paths)
}

fn everything(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(everything(&path));
        }
        found.push(path);
    }
    found.sort();
    found
}

fn save(paths: &[PathBuf]) -> Vec<rasp_write::Unsaved> {
    let writers = Writers::default();
    for path in paths {
        writers.update(path, OLD, "new");
    }
    writers.finish()
}

fn texts(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| fs::read_to_string(path).unwrap())
        .collect()
}

fn forgotten(path: &Path) {
    let old = SystemTime::now() - Duration::from_hours(1);
    let file = if path.is_dir() {
        fs::File::open(path)
    } else {
        fs::OpenOptions::new().write(true).open(path)
    };
    file.unwrap().set_modified(old).unwrap();
}

#[test]
fn all_files_are_replaced_and_nothing_is_left() {
    let (folder, paths) = repository(3000);
    let before = everything(folder.path());
    assert!(save(&paths).is_empty());
    assert_eq!(everything(folder.path()), before);
    assert!(texts(&paths).iter().all(|text| text == "new"));
}

#[test]
fn writers_that_are_dropped_finish_their_work() {
    let (folder, paths) = repository(200);
    let before = everything(folder.path());
    let writers = Writers::default();
    for path in &paths {
        writers.update(path, OLD, "new");
    }
    drop(writers);
    assert_eq!(everything(folder.path()), before);
    assert!(texts(&paths).iter().all(|text| text == "new"));
}

#[test]
fn every_file_that_changed_since_it_was_read_is_named_and_left_alone() {
    let (_folder, paths) = repository(300);
    let edited = [&paths[7], &paths[150], &paths[299]];
    for path in edited {
        fs::write(path, "saved by an edit.r").unwrap();
    }
    fs::remove_file(&paths[8]).unwrap();
    let unsaved = save(&paths);
    let mut named: Vec<&PathBuf> = unsaved.iter().map(|unsaved| &unsaved.path).collect();
    named.sort();
    let mut expected = vec![&paths[7], &paths[8], &paths[150], &paths[299]];
    expected.sort();
    assert_eq!(named, expected);
    for path in edited {
        assert_eq!(fs::read_to_string(path).unwrap(), "saved by an edit.r");
    }
    assert!(!paths[8].exists());
    let changed =
        |unsaved: &&rasp_write::Unsaved| unsaved.error.to_string().contains("changed while");
    assert_eq!(unsaved.iter().filter(changed).count(), 3);
    let deleted = unsaved.iter().find(|unsaved| unsaved.path == paths[8]);
    assert_eq!(
        deleted.unwrap().error.to_string(),
        "the file was deleted while rasp was running"
    );
}

#[test]
fn a_folder_without_git_works_too() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join(".git")).unwrap();
    let path = folder.path().join("a.txt");
    fs::write(&path, OLD).unwrap();
    assert!(save(std::slice::from_ref(&path)).is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(everything(folder.path()).len(), 2);
}

#[test]
fn what_a_killed_run_left_is_removed_and_a_running_one_is_kept() {
    let (folder, paths) = repository(1);
    let rooms = folder.path().join(".git/rasp-staged");
    let room = |name: &str| {
        fs::create_dir_all(rooms.join(name)).unwrap();
        fs::write(rooms.join(name).join(".rasp-abcdef.tmp"), "half").unwrap();
        rooms.join(name)
    };
    let hold = |name: &str| fs::File::create(room(name).join("lock")).unwrap();
    drop(hold("killed"));
    let running = hold("running");
    running.lock().unwrap();
    let starting = room("starting");
    #[cfg(unix)]
    let without_lock = room("without a lock");
    #[cfg(unix)]
    forgotten(&without_lock);
    rasp_write::sweep(paths[0].parent().unwrap());
    assert!(!rooms.join("killed").exists());
    #[cfg(unix)]
    assert!(!without_lock.exists());
    assert!(starting.exists());
    assert!(rooms.join("running/.rasp-abcdef.tmp").exists());
    assert!(save(&paths).is_empty());
    assert!(rooms.join("running/.rasp-abcdef.tmp").exists());
}

#[test]
fn only_an_old_text_beside_a_file_is_forgotten() {
    let folder = tempfile::tempdir().unwrap();
    let staged = folder.path().join(".rasp-aB3xY9.tmp");
    fs::write(&staged, "half").unwrap();
    rasp_write::forget(&staged);
    assert!(staged.exists());
    forgotten(&staged);
    rasp_write::forget(&staged);
    assert!(!staged.exists());
}

#[test]
fn all_hard_links_of_a_file_get_the_text_of_one_run() {
    let (folder, mut paths) = repository(1);
    for n in 0..5 {
        let link = folder.path().join(format!("link{n}.txt"));
        fs::hard_link(&paths[0], &link).unwrap();
        paths.push(link);
    }
    let other = folder.path().join("other.txt");
    fs::hard_link(&paths[0], &other).unwrap();
    let unsaved = save(&paths);
    assert!(unsaved.is_empty(), "{unsaved:?}");
    assert!(texts(&paths).iter().all(|text| text == "new"));
    assert_eq!(fs::read_to_string(&other).unwrap(), "new");
    assert_eq!(
        everything(folder.path())
            .iter()
            .filter(|name| name.to_string_lossy().contains(".rasp-"))
            .count(),
        0
    );
}

#[test]
fn whole_texts_of_two_names_are_written_when_all_names_agree() {
    for (second, agrees) in [(Some("new"), true), (Some("another"), false), (None, false)] {
        let (folder, paths) = repository(1);
        let link = folder.path().join("link.txt");
        fs::hard_link(&paths[0], &link).unwrap();
        let writers = Writers::of_whole_texts();
        writers.update(&paths[0], OLD, "new");
        if let Some(second) = second {
            writers.update(&link, OLD, second);
        }
        let unsaved = writers.finish_among([paths[0].as_path(), &link]);
        assert_eq!(unsaved.is_empty(), agrees, "{unsaved:?}");
        for path in [&paths[0], &link] {
            let text = fs::read_to_string(path).unwrap();
            assert_eq!(text, if agrees { "new" } else { OLD });
        }
        for unsaved in unsaved {
            let said = unsaved.error.to_string();
            assert!(said.contains("it is the same file as "), "{said}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_stays_a_link() {
    use std::os::unix::fs::PermissionsExt as _;

    let (folder, paths) = repository(1);
    fs::set_permissions(&paths[0], fs::Permissions::from_mode(0o751)).unwrap();
    let link = folder.path().join("link.txt");
    std::os::unix::fs::symlink(&paths[0], &link).unwrap();
    assert!(save(std::slice::from_ref(&link)).is_empty());
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "new");
    let mode = fs::metadata(&paths[0]).unwrap().permissions().mode();
    assert_eq!(mode & 0o7777, 0o751);
}

#[test]
fn a_file_that_another_run_already_saved_is_no_failure() {
    let (_folder, paths) = repository(3);
    fs::write(&paths[1], "new").unwrap();
    let unsaved = save(&paths);
    assert!(unsaved.is_empty(), "{unsaved:?}");
    assert_eq!(texts(&paths), ["new", "new", "new"]);
}

#[test]
fn many_fixes_of_one_file_are_all_saved() {
    let lines = |changed: &dyn Fn(usize) -> bool| -> String {
        (0..60)
            .map(|n| format!("line {n}{}\r\n", if changed(n) { " fixed" } else { "" }))
            .collect()
    };
    let (_folder, paths) = repository(1);
    let read = lines(&|_| false);
    fs::write(&paths[0], &read).unwrap();
    let writers = Writers::default();
    for fix in 0..30 {
        writers.update(&paths[0], read.as_str(), lines(&|n| n == fix * 2));
    }
    let unsaved = writers.finish();
    assert!(unsaved.is_empty(), "{unsaved:?}");
    assert_eq!(
        fs::read_to_string(&paths[0]).unwrap(),
        lines(&|n| n.is_multiple_of(2))
    );
}

#[test]
fn two_fixes_of_the_same_line_do_not_blame_the_user() {
    let (_folder, paths) = repository(1);
    let writers = Writers::default();
    writers.update(&paths[0], OLD, "one");
    writers.update(&paths[0], OLD, "two");
    let unsaved = writers.finish();
    assert_eq!(unsaved.len(), 1);
    let said = unsaved[0].error.to_string();
    assert!(said.contains("another fix of rasp"), "{said}");
    let text = fs::read_to_string(&paths[0]).unwrap();
    assert!(["one", "two"].contains(&text.as_str()), "{text}");
}

#[test]
fn two_whole_texts_are_never_mixed() {
    let (_folder, paths) = repository(1);
    let read = "a\nb\nc\nd\n";
    fs::write(&paths[0], read).unwrap();
    let writers = Writers::of_whole_texts();
    writers.update(&paths[0], read, "A\nb\nc\nd\n");
    writers.update(&paths[0], read, "a\nb\nc\nD\n");
    let unsaved = writers.finish();
    assert_eq!(unsaved.len(), 1);
    let text = fs::read_to_string(&paths[0]).unwrap();
    assert!(
        ["A\nb\nc\nd\n", "a\nb\nc\nD\n"].contains(&text.as_str()),
        "{text}"
    );
}

#[test]
fn a_fix_of_a_fixed_text_follows_it() {
    let (_folder, paths) = repository(1);
    rasp_write::update(&paths[0], OLD, "a\nb\nc\n").unwrap();
    rasp_write::update(&paths[0], "a\nb\nc\n", "A\nb\nc\n").unwrap();
    rasp_write::update(&paths[0], "a\nb\nc\n", "a\nb\nC\n").unwrap();
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "A\nb\nC\n");
    fs::write(&paths[0], "mine").unwrap();
    let error = rasp_write::update(&paths[0], "a\nb\nc\n", "a\nB\nc\n").unwrap_err();
    assert!(error.to_string().contains("changed while"), "{error}");
    assert_eq!(fs::read_to_string(&paths[0]).unwrap(), "mine");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn an_editor_that_saves_all_the_time_never_loses_its_last_text() {
    use std::sync::atomic::{AtomicBool, Ordering};

    const ROUNDS: usize = 200;
    const SAVES: usize = 12;

    let (folder, paths) = repository(1);
    let path = &paths[0];
    let other = folder.path().join("editor.tmp");
    for round in 0..ROUNDS {
        let ended = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let run = scope.spawn(|| {
                loop {
                    let alone = ended.load(Ordering::Acquire);
                    let read = fs::read_to_string(path).unwrap();
                    if !read.ends_with("fixed") {
                        let fix = format!("{read} fixed");
                        let saved = rasp_write::update(path, read, fix);
                        assert!(saved.is_ok() || !alone, "{saved:?}");
                    }
                    if alone {
                        return;
                    }
                }
            });
            for save in 0..SAVES {
                fs::write(&other, format!("edit {round} {save}")).unwrap();
                fs::rename(&other, path).unwrap();
                std::thread::sleep(Duration::from_micros(97 * (save as u64 % 5)));
            }
            ended.store(true, Ordering::Release);
            run.join().unwrap();
        });
        let text = fs::read_to_string(path).unwrap();
        assert_eq!(text, format!("edit {round} {} fixed", SAVES - 1));
    }
}

#[test]
fn hard_links_that_are_written_at_the_same_time_are_no_edits() {
    for _ in 0..60 {
        all_hard_links_of_a_file_get_the_text_of_one_run();
    }
}
