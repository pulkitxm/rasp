use std::io::ErrorKind;

#[test]
fn a_preview_joins_the_changes_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a b.txt");
    let linked = dir.path().join("linked.txt");
    let twin = dir.path().join("twin.txt");
    let same = dir.path().join("same.txt");
    std::fs::write(&file, "a\nb\nc\n").unwrap();
    std::fs::write(&linked, "one\n").unwrap();
    std::fs::hard_link(&linked, &twin).unwrap();
    std::fs::write(&same, "same\n").unwrap();
    assert!(!rasp_write::is_previewing(), "nothing is previewed yet");
    assert!(rasp_write::previewed().is_empty(), "no change yet");
    rasp_write::preview();
    assert!(rasp_write::is_previewing() && rasp_write::is_holding());
    assert!(!rasp_write::is_held(&file), "nothing changed yet");
    rasp_write::update(&file, "a\nb\nc\n", "A\nb\nc\n").unwrap();
    rasp_write::update(&file, "a\nb\nc\n", "a\nb\nC\n").unwrap();
    assert!(rasp_write::is_held(&file), "the new text is read back");
    assert_eq!(
        rasp_write::read_to_string(&file).unwrap(),
        "A\nb\nC\n",
        "both changes"
    );
    let stale = rasp_write::update(&file, "typed", "lost").unwrap_err();
    assert!(stale.to_string().contains("changed"), "{stale}");
    let left = rasp_write::update_unless_linked(&linked, "one\n", "two\n").unwrap();
    assert!(!left, "a file with two names waits");
    let fixes = [&linked, &twin].map(|path| rasp_write::Fix::new(path, "one\n", "two\n"));
    let paths = [linked.as_path(), twin.as_path()];
    for written in rasp_write::update_linked(&fixes, paths) {
        written.unwrap();
    }
    rasp_write::update(&same, "same\n", "other\n").unwrap();
    rasp_write::update(&same, "other\n", "same\n").unwrap();
    let new = dir.path().join("new.txt");
    for refused in [
        rasp_write::replace(&new, "new"),
        rasp_write::create_new(&new, "new"),
        rasp_write::remove(&file, "a\nb\nc\n"),
        rasp_write::move_new(&file, &new),
    ] {
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::PermissionDenied);
    }
    #[cfg(unix)]
    {
        let project = dir.path().join("project");
        std::fs::create_dir_all(project.join(".git")).unwrap();
        let link = project.join("link.txt");
        std::os::unix::fs::symlink(&same, &link).unwrap();
        let out = rasp_write::update(&link, "same\n", "other\n").unwrap_err();
        assert!(
            out.to_string().contains("leads out of the project"),
            "{out}"
        );
    }
    let changes = rasp_write::previewed();
    let names: Vec<_> = changes
        .iter()
        .map(|change| change.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["a b.txt", "linked.txt"], "each file once");
    assert_eq!(changes[0].before, b"a\nb\nc\n");
    assert_eq!(changes[0].after, b"A\nb\nC\n");
    assert_eq!(changes[1].after, b"two\n");
    assert_eq!(std::fs::read(&file).unwrap(), b"a\nb\nc\n");
    assert_eq!(std::fs::read(&twin).unwrap(), b"one\n");
    assert!(!new.exists(), "nothing is created");
}
