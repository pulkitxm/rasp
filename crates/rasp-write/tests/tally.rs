use std::path::Path;

#[test]
fn a_file_with_two_names_is_one_file_and_its_problems_count_for_each_name() {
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
    let problems = if cfg!(unix) { 11 } else { 10 };
    let told = rasp_write::Tally { files: 3, problems };
    assert_eq!(rasp_write::take_fixed(), told);
    let nothing = rasp_write::Tally {
        files: 0,
        problems: 0,
    };
    assert_eq!(rasp_write::take_fixed(), nothing, "taken once");
}
