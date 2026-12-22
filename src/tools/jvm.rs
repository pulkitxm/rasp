use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub(crate) fn java() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let name = if cfg!(windows) { "java.exe" } else { "java" };
            let explicit = std::env::var_os("RASP_JAVA").map(PathBuf::from);
            let home = std::env::var_os("JAVA_HOME")
                .map(|home| PathBuf::from(home).join("bin").join(name));
            let on_path: Vec<PathBuf> = std::env::var_os("PATH").map_or_default(|path| {
                std::env::split_paths(&path)
                    .map(|dir| dir.join(name))
                    .collect()
            });
            let installed = home
                .into_iter()
                .chain(on_path)
                .filter(|path| path.is_file());
            explicit
                .into_iter()
                .chain(installed)
                .find(|path| runs(path))
        })
        .as_ref()
}

fn runs(java: &Path) -> bool {
    Command::new(java)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub(crate) fn available() -> bool {
    java().is_some()
}

const JVM_LOGS_TO_STDERR: [&str; 2] = ["-Xlog:disable", "-Xlog:all=warning:stderr"];

pub(crate) fn jvm(java: &Path) -> Command {
    let mut command = Command::new(java);
    _ = command.args(JVM_LOGS_TO_STDERR);
    if cfg!(target_os = "linux") && !utf8_locale() {
        _ = command.env("LC_ALL", "C.UTF-8");
    }
    command
}

fn utf8_locale() -> bool {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(std::env::var_os)
        .find(|value| !value.is_empty())
        .is_some_and(|value| {
            let name = value.to_string_lossy().to_ascii_lowercase();
            name.contains("utf-8") || name.contains("utf8")
        })
}
