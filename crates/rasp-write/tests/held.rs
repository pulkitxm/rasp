use std::io::ErrorKind;

#[test]
fn a_held_file_is_read_and_replaced_in_memory_only() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a b.txt");
    let other = dir.path().join("other.txt");
    std::fs::write(&file, "disk").unwrap();
    std::fs::write(&other, "other").unwrap();
    assert!(!rasp_write::is_holding(), "nothing is held at the start");
    rasp_write::hold(vec![file.clone()], b"buffer".to_vec());
    assert!(rasp_write::is_holding(), "the buffer is held");
    assert_eq!(rasp_write::read(&file).unwrap(), b"buffer");
    assert_eq!(rasp_write::read_to_string(&file).unwrap(), "buffer");
    assert_eq!(rasp_write::read(&other).unwrap(), b"other");
    rasp_write::replace(&file, "fixed").unwrap();
    assert_eq!(rasp_write::held(&file).unwrap(), b"fixed");
    let refused = rasp_write::replace(&other, "changed").unwrap_err();
    assert_eq!(refused.kind(), ErrorKind::PermissionDenied);
    rasp_write::update(&file, "fixed", "a\nb\nc\n").unwrap();
    rasp_write::update(&file, "a\nb\nc\n", "A\nb\nc\n").unwrap();
    rasp_write::update(&file, "a\nb\nc\n", "a\nb\nC\n").unwrap();
    assert_eq!(rasp_write::held(&file).unwrap(), b"A\nb\nC\n");
    let stale = rasp_write::update(&file, "typed", "lost").unwrap_err();
    assert!(stale.to_string().contains("changed"), "{stale}");
    let writers = rasp_write::Writers::of_whole_texts();
    writers.update(&file, "A\nb\nC\n", "saved");
    writers.update(&other, "other", "changed");
    let unsaved = writers.finish();
    assert_eq!(unsaved.len(), 1);
    assert_eq!(unsaved[0].path, other);
    assert_eq!(rasp_write::held(&file).unwrap(), b"saved");
    let new = dir.path().join("new.txt");
    for refused in [
        rasp_write::create_new(&new, "new"),
        rasp_write::remove(&other, "other"),
        rasp_write::remove_link(&other, &file),
        rasp_write::move_new(&other, &new),
    ] {
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::PermissionDenied);
    }
    assert!(!new.exists(), "nothing is created beside the open file");
    assert_eq!(std::fs::read(&file).unwrap(), b"disk");
    assert_eq!(std::fs::read(&other).unwrap(), b"other");
}
