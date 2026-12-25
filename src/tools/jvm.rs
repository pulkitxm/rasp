use std::path::{Path, PathBuf};
use std::process::Command;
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
    crate::child::unlimited(Command::new(java).arg("-version"))
        .is_ok_and(|output| output.status.success())
}

pub(crate) fn available() -> bool {
    java().is_some()
}

const JVM_LOGS_TO_STDERR: [&str; 2] = ["-Xlog:disable", "-Xlog:all=warning:stderr"];

const SAME_EVERYWHERE: [&str; 4] = [
    "-Duser.language=en",
    "-Dfile.encoding=UTF-8",
    "-Dstdout.encoding=UTF-8",
    "-Dstderr.encoding=UTF-8",
];

const UTF_8_LOCALE: &str = "/usr/lib/locale/C.utf8";

const JVM_OPTIONS: [&str; 3] = ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"];

fn flags_for(options: impl IntoIterator<Item = std::ffi::OsString>) -> Vec<&'static str> {
    let options: Vec<_> = options
        .into_iter()
        .map(|options| options.to_string_lossy().into_owned())
        .collect();
    let elsewhere = ["@", "Flags=", "VMOptionsFile"];
    if options
        .iter()
        .any(|options| elsewhere.iter().any(|file| options.contains(file)))
    {
        return Vec::new();
    }
    let mut flags = vec!["-XX:+UseSerialGC", "-Xss4m", "-XX:TieredStopAtLevel=1"];
    for options in options {
        flags.retain(|flag| match *flag {
            "-XX:+UseSerialGC" => !options.contains("GC"),
            "-Xss4m" => !["-Xss", "ThreadStackSize"]
                .iter()
                .any(|stack| options.contains(stack)),
            _ => !options.contains("Tiered"),
        });
    }
    flags
}

pub(crate) fn jvm(java: &Path) -> Command {
    let options = JVM_OPTIONS.iter().filter_map(std::env::var_os);
    let mut command = Command::new(java);
    _ = command
        .args(JVM_LOGS_TO_STDERR)
        .args(flags_for(options))
        .args(SAME_EVERYWHERE);
    if let Some(mut options) = std::env::var_os("_JAVA_OPTIONS") {
        options.push(" ");
        options.push(SAME_EVERYWHERE.join(" "));
        _ = command.env("_JAVA_OPTIONS", options);
    }
    if cfg!(target_os = "linux") && (Path::new(UTF_8_LOCALE).is_dir() || !names_utf8_locale()) {
        _ = command.env("LC_ALL", "C.UTF-8");
    }
    command
}

fn names_utf8_locale() -> bool {
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(std::env::var_os)
        .find(|value| !value.is_empty())
        .is_some_and(|value| {
            let name = value.to_string_lossy().to_ascii_lowercase();
            name.contains("utf-8") || name.contains("utf8")
        })
}

#[cfg(test)]
mod tests {
    use super::flags_for;

    #[test]
    fn flags_never_contradict_what_the_user_set() {
        let flags = |options: &[&str]| flags_for(options.iter().map(Into::into));
        assert_eq!(flags(&[]).len(), 3);
        assert_eq!(flags(&["-Dfile.encoding=UTF-8"]).len(), 3);
        for options in ["@file", "-XX:Flags=a", "-XX:VMOptionsFile=a"] {
            assert_eq!(flags(&["-Da=b", options]), [""; 0], "{options}");
        }
        assert_eq!(
            flags(&["-XX:+UseG1GC", "-Xss1m"]),
            ["-XX:TieredStopAtLevel=1"]
        );
        assert_eq!(
            flags(&["-XX:-TieredCompilation"]),
            ["-XX:+UseSerialGC", "-Xss4m"]
        );
    }
}
