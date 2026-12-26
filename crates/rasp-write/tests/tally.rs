use std::path::Path;

#[test]
fn a_file_with_two_names_counts_once_and_every_round_counts() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    std::fs::write(path("one"), "1").unwrap();
    std::fs::write(path("other"), "1").unwrap();
    std::fs::hard_link(path("one"), path("twin")).unwrap();
    rasp_write::note_fixed(&path("one"), 2);
    rasp_write::note_fixed(&path("one"), 1);
    rasp_write::note_fixed(&path("twin"), 2);
    rasp_write::note_fixed(&path("other"), 0);
    rasp_write::note_fixed(Path::new("no such file"), 4);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("other", path("link")).unwrap();
        rasp_write::note_fixed(&path("link"), 1);
    }
    let mut fixed: Vec<usize> = rasp_write::take_fixed().into_values().collect();
    fixed.sort_unstable();
    assert_eq!(fixed, [1, 3, 4]);
    assert!(rasp_write::take_fixed().is_empty(), "taken once");
}
