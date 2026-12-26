use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

pub(crate) const VARIABLE: &str = "RASP_GOOGLE_JAVA_FORMAT";

pub(crate) fn that_prints(folder: &Path, body: &str) -> PathBuf {
    let path = folder.join("google-java-format");
    let script = format!(
        r#"#!/bin/sh
print() (
{body}
)
for file; do
  case "$file" in
    -) print; exit ;;
    -*) ;;
    *) print < "$file" > "$file.new" && mv "$file.new" "$file" || exit ;;
  esac
done
"#
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}
