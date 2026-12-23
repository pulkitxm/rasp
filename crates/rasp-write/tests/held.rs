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
    assert_eq!(std::fs::read(&file).unwrap(), b"disk");
    assert_eq!(std::fs::read(&other).unwrap(), b"other");
}
