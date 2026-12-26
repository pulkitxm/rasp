use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::child::Limits;

fn found_java() -> Option<&'static (PathBuf, Option<String>)> {
    static FOUND: OnceLock<Option<(PathBuf, Option<String>)>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let name = if cfg!(windows) { "java.exe" } else { "java" };
            if let Some(java) = crate::variables::path("RASP_JAVA") {
                let shown = java.display().to_string();
                let found = with_version(java);
                if found.is_none() {
                    super::install::say_once(&format!(
                        "RASP_JAVA is {shown}, which does not run as Java"
                    ));
                }
                return found;
            }
            let home = crate::variables::path("JAVA_HOME").map(|home| home.join("bin").join(name));
            let on_path: Vec<PathBuf> = std::env::var_os("PATH").map_or_default(|path| {
                std::env::split_paths(&path)
                    .map(|dir| dir.join(name))
                    .collect()
            });
            let installed = home
                .into_iter()
                .chain(on_path)
                .filter(|path| path.is_file());
            installed.into_iter().find_map(with_version)
        })
        .as_ref()
}

pub(crate) fn java() -> Option<&'static PathBuf> {
    found_java().map(|(path, _)| path)
}

pub(super) fn java_version() -> Option<&'static str> {
    found_java().and_then(|(_, version)| version.as_deref())
}

fn with_version(java: PathBuf) -> Option<(PathBuf, Option<String>)> {
    let mut command = Command::new(&java);
    _ = command.arg("-version");
    let version = match crate::child::output(&mut command, None, Limits::per_file(1)) {
        Ok(output) if output.status.success() => {
            Some(without_logs(&String::from_utf8_lossy(&output.stderr)))
        }
        Err(error) if error.is::<crate::child::Stopped>() => None,
        _ => return None,
    };
    Some((java, version))
}

fn without_logs(text: &str) -> String {
    text.lines()
        .filter(|line| !line.starts_with('['))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn java_locale() -> Option<String> {
    let mut command = Command::new(java()?);
    _ = command.args(["-XshowSettings:locale", "-version"]);
    let output = crate::child::output(&mut command, None, Limits::per_file(1))
        .ok()
        .filter(|output| output.status.success())?;
    Some(default_locale(&String::from_utf8_lossy(&output.stderr)))
}

fn default_locale(settings: &str) -> String {
    settings
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("default ") && line.contains("locale"))
        .collect::<Vec<_>>()
        .join("\n")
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

pub(crate) const JVM_OPTIONS: [&str; 3] =
    ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compiler {
    Quick,
    Full,
}

fn flags_for(
    compiler: Compiler,
    options: impl IntoIterator<Item = std::ffi::OsString>,
) -> Vec<&'static str> {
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
    let mut flags = vec!["-XX:+UseSerialGC", "-Xss4m"];
    if compiler == Compiler::Quick {
        flags.push("-XX:TieredStopAtLevel=1");
    }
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

pub(crate) fn jvm(java: &Path, compiler: Compiler) -> Command {
    let options = JVM_OPTIONS.iter().filter_map(std::env::var_os);
    let mut command = Command::new(java);
    _ = command
        .args(JVM_LOGS_TO_STDERR)
        .args(SAME_EVERYWHERE)
        .args(flags_for(compiler, options));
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
    use super::{Compiler, default_locale, flags_for, without_logs};

    #[test]
    fn flags_never_contradict_what_the_user_set() {
        let flags = |options: &[&str]| flags_for(Compiler::Quick, options.iter().map(Into::into));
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
        assert_eq!(
            flags_for(Compiler::Full, []),
            ["-XX:+UseSerialGC", "-Xss4m"]
        );
    }

    #[test]
    fn what_java_says_about_itself_is_the_same_on_every_run() {
        let text = "openjdk version \"21\"\n[0.003s][warning][gc] slow\nOpenJDK Server VM\n";
        assert_eq!(
            without_logs(text),
            "openjdk version \"21\"\nOpenJDK Server VM"
        );
        let settings = "Locale settings:\n    default locale = English\n    default display locale = Deutsch\n    default timezone = UTC\n    available locales = af\n";
        assert_eq!(
            default_locale(settings),
            "default locale = English\ndefault display locale = Deutsch"
        );
    }
}
