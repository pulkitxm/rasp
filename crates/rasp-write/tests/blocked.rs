use std::fs;

#[test]
fn the_holder_of_the_block_still_writes_but_never_over_another_text() {
    let directory = tempfile::tempdir().unwrap();
    let [ours, edited, deleted] =
        ["ours", "edited", "deleted"].map(|name| directory.path().join(name));
    fs::write(&ours, "fixed").unwrap();
    fs::write(&edited, "mine").unwrap();
    let blocked = rasp_write::wait_and_block();
    blocked.update(&ours, "fixed", "before").unwrap();
    for path in [&edited, &deleted] {
        assert!(blocked.update(path, "fixed", "before").is_err());
    }
    drop(blocked);
    assert_eq!(fs::read_to_string(&ours).unwrap(), "before");
    assert_eq!(fs::read_to_string(&edited).unwrap(), "mine");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
    rasp_write::update(&ours, "before", "after").unwrap();
    assert_eq!(fs::read_to_string(&ours).unwrap(), "after");
}
