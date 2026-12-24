use std::io::{Error, Result};
use std::path::Path;

const LOOKS_TWICE: bool = cfg!(any(target_os = "linux", target_vendor = "apple"));

fn guard(at: &Path, target: &Path) -> Result<()> {
    let is_open = target.ends_with("open") || (target.ends_with("late") && at != target);
    if is_open {
        Err(Error::other("open"))
    } else {
        Ok(())
    }
}

#[test]
fn a_guard_can_stop_a_replacement_until_the_very_end() {
    let folder = tempfile::tempdir().unwrap();
    rasp_write::ask_before_each_replacement(guard);
    for (name, is_replaced) in [("free", true), ("open", false), ("late", !LOOKS_TWICE)] {
        let path = folder.path().join(name);
        std::fs::write(&path, "old").unwrap();
        let replaced = rasp_write::replace_unchanged(&path, "old", "new");
        assert_eq!(replaced.is_ok(), is_replaced, "{name}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, if is_replaced { "new" } else { "old" }, "{name}");
        rasp_write::put_back(&path, text, "older").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "older", "{name}");
    }
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 3);
}
