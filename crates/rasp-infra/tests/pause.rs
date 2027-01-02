use std::path::{Path, PathBuf};
use std::time::Duration;

use rasp_infra::limit::within;
use rasp_infra::{buf, tflint};

const LIMIT: Duration = Duration::from_secs(1);

#[test]
fn a_pause_is_not_spent_on_a_file() -> std::io::Result<()> {
    let mut files = buf::Memory::default();
    files.add("buf.yaml", "version: v2\n");
    files.add("a.proto", "syntax = \"proto3\";\npackage a;\n");
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pause");
    std::fs::create_dir_all(&root)?;
    std::fs::write(root.join("main.tf"), "variable \"a\" {}\n")?;
    let buf = || buf::lint(&files, ".").map(|report| report.files).ok();
    let terraform = || tflint::lint(&root, &[PathBuf::new()], None).is_ok();
    let paused = |work: &dyn Fn()| {
        within(Some(LIMIT), || {
            std::thread::sleep(LIMIT * 2);
            work();
        })
    };
    assert_eq!(paused(&|| assert_eq!(buf(), Some(1))), Ok(()));
    assert_eq!(paused(&|| assert!(terraform())), Ok(()));
    Ok(())
}
