use std::fs;

#[test]
fn the_holder_of_the_block_can_still_write() {
    let directory = tempfile::tempdir().unwrap();
    let git = directory.path().join(".git");
    fs::create_dir(&git).unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    let path = directory.path().join("a.txt");
    fs::write(&path, "a long original text").unwrap();
    let blocked = rasp_write::wait_and_block();
    rasp_write::put_while_blocked(&blocked, &path, Some(b"a long original text"), "new").unwrap();
    drop(blocked);
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(fs::read_dir(&git).unwrap().count(), 1);
    rasp_write::update(&path, "new", "newer").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "newer");
}
