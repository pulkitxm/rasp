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
    rasp_write::update(&file, "fixed", "again").unwrap();
    assert_eq!(rasp_write::held(&file).unwrap(), b"again");
    drop(rasp_write::update(&file, "disk", "lost").unwrap_err());
    let writers = rasp_write::Writers::default();
    writers.update(&file, "again", "saved");
    assert!(writers.finish().is_empty(), "the buffer takes the text");
    assert_eq!(rasp_write::held(&file).unwrap(), b"saved");
    let writers = rasp_write::Writers::of_whole_texts();
    writers.update(&other, "other", "changed");
    assert_eq!(writers.finish().len(), 1);
    let new = dir.path().join("new.txt");
    for refused in [
        rasp_write::create_new(&new, "new"),
        rasp_write::remove(&other, "other"),
        rasp_write::remove(&file, "saved"),
        rasp_write::remove_link(&other, &file),
        rasp_write::move_new(&other, &new),
    ] {
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::PermissionDenied);
    }
    assert!(!new.exists(), "nothing new reaches the disk");
    assert_eq!(std::fs::read(&file).unwrap(), b"disk");
    assert_eq!(std::fs::read(&other).unwrap(), b"other");
}
