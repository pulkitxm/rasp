use std::path::PathBuf;
use std::sync::Arc;

use super::{Brought, bare, files_before, tool_before};
use crate::pipeline::programs::Tool;

#[test]
fn a_program_of_windows_has_one_name_in_every_form() {
    for name in [
        "ffmpeg",
        "FFmpeg",
        "ffmpeg.exe",
        "FFMPEG.EXE",
        "ffmpeg.cmd",
        "ffmpeg.Bat",
    ] {
        assert_eq!(bare(name), "ffmpeg", "{name}");
    }
    for name in ["ffmpeg.sh", "ffmpeg2", "exe"] {
        assert_eq!(bare(name), name);
    }
}

fn change(name: &str, before: &Arc<Tool>, after: &Arc<Tool>) -> Brought {
    let change = (Arc::clone(before), Arc::clone(after));
    Brought {
        tools: std::iter::once((name.to_owned(), change)).collect(),
        ..Brought::default()
    }
}

#[test]
fn a_program_is_seen_as_before_all_setups_only_when_nothing_else_changed_it() {
    let [missing, one, two, other] = ["", "1", "2", "3"].map(|seen| Arc::new(Tool::holding(seen)));
    let first = change("kettle", &missing, &one);
    let second = change("kettle", &one, &two);
    let all = [&first, &second];
    assert_eq!(tool_before(&all, "kettle", &two).as_ref(), Some(&missing));
    assert_eq!(
        tool_before(&[&first], "kettle", &one).as_ref(),
        Some(&missing)
    );
    assert_eq!(tool_before(&all, "teapot", &other).as_ref(), Some(&other));
    for now in [&missing, &one, &other] {
        assert_eq!(tool_before(&all, "kettle", now), None);
    }
}

#[test]
fn a_file_that_a_setup_brought_has_to_be_there_unchanged() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("package.json");
    std::fs::write(&path, "{}").unwrap();
    let brought = Brought {
        files: std::iter::once((path.clone(), b"new".to_vec())).collect(),
        ..Brought::default()
    };
    let other = (PathBuf::from("other.json"), b"other".to_vec());
    let now = |seen: &[u8]| vec![other.clone(), (path.clone(), seen.to_vec())];
    let before = Some(vec![other.clone()]);
    assert_eq!(files_before(&[&brought], now(b"new")), before);
    assert_eq!(files_before(&[&brought], now(b"changed")), None);
    assert_eq!(files_before(&[&brought], vec![other.clone()]), before);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(files_before(&[&brought], vec![other.clone()]), None);
}
