use std::collections::BTreeSet;
use std::io::{Error, Result, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static HAS_REFUSED: AtomicBool = AtomicBool::new(false);
static HAS_REFUSED_BRIEF: AtomicBool = AtomicBool::new(false);

const LOOKS_TWICE: bool = cfg!(any(target_os = "linux", target_vendor = "apple", windows));

fn append(path: &Path, text: &str) {
    let mut file = std::fs::File::options().append(true).open(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

fn guard(at: &Path, target: &Path) -> Result<()> {
    if target.ends_with("busy") && at != target {
        append(at, "line 1\n");
        append(target, "line 2\n");
    }
    if target.ends_with("brief") && at != target {
        if !HAS_REFUSED_BRIEF.swap(true, Ordering::AcqRel) {
            return Err(Error::other("open"));
        }
        append(at, "line 3\n");
    }
    let is_open = target.ends_with("open")
        || (target.ends_with("late") && at != target && !HAS_REFUSED.swap(true, Ordering::AcqRel));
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
        let replaced = rasp_write::update(&path, "old", "new");
        assert_eq!(replaced.is_ok(), is_replaced, "{name}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, if is_replaced { "new" } else { "old" }, "{name}");
        rasp_write::replace(&path, "older").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "older", "{name}");
    }
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 3);
    let path = folder.path().join("busy");
    std::fs::write(&path, "old\n").unwrap();
    let replaced = rasp_write::update(&path, "old\n", "new\n");
    if LOOKS_TWICE {
        assert!(replaced.unwrap_err().to_string().contains(rasp_write::KEPT));
        let texts: BTreeSet<String> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        assert!(texts.contains("old\nline 1\n") && texts.contains("new\nline 2\n"));
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("brief");
    std::fs::write(&path, "old\n").unwrap();
    let replaced = rasp_write::update(&path, "old\n", "new\n");
    if LOOKS_TWICE {
        assert!(replaced.unwrap_err().to_string().contains(rasp_write::KEPT));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old\n");
        assert!(std::fs::read_dir(folder.path()).unwrap().any(|entry| {
            std::fs::read_to_string(entry.unwrap().path()).unwrap() == "new\nline 3\n"
        }));
    }
}
