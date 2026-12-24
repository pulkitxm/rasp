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
    let stale = rasp_write::update(&file, "fixed", "lost").unwrap_err();
    assert_eq!(stale.to_string(), rasp_write::changed().to_string());
    let writers = rasp_write::Writers::default();
    writers.update(&file, "again", "written");
    writers.update(&other, "other", "changed");
    let unsaved = writers.finish();
    assert_eq!(unsaved.len(), 1, "{unsaved:?}");
    assert_eq!(rasp_write::held(&file).unwrap(), b"written");
    for refused in [
        rasp_write::create_new(&dir.path().join("new.txt"), "new"),
        rasp_write::remove(&other, "other"),
        rasp_write::move_new(&other, &dir.path().join("moved.txt")),
    ] {
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::PermissionDenied);
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    assert_eq!(std::fs::read(&file).unwrap(), b"disk");
    assert_eq!(std::fs::read(&other).unwrap(), b"other");
}
