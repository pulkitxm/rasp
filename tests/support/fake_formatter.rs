use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

pub(crate) const VARIABLE: &str = "RASP_RUBOCOP";

pub(crate) fn that_prints(folder: &Path, body: &str) -> PathBuf {
    let path = folder.join("rubocop");
    let script = format!(
        r#"#!/bin/sh
case "$*" in *--version*) exit ;; esac
print() (
{body}
)
print "$@" || exit
echo '====================' >&2
"#
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}
