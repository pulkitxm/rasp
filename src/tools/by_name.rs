use std::borrow::Cow;
use std::path::Path;
use std::sync::LazyLock;

use memchr::memmem::Finder;
use memchr::memrchr;

use super::{Linter, actions, dart, shell, yaml};

pub(super) fn name_of(path: &Path) -> Option<Cow<'_, str>> {
    let plain = path
        .to_str()
        .filter(|_| cfg!(unix))
        .and_then(|text| text.get(memrchr(b'/', text.as_bytes()).map_or(0, |at| at + 1)..))
        .filter(|name| !matches!(*name, "" | "." | ".."));
    plain
        .map(Cow::Borrowed)
        .or_else(|| path.file_name().map(std::ffi::OsStr::to_string_lossy))
}

pub(super) struct Word(LazyLock<Finder<'static>>);

pub(super) static WORKFLOWS: Word = Word(LazyLock::new(|| Finder::new("workflows")));
#[cfg(feature = "js")]
pub(super) static GITLAB: Word = Word(LazyLock::new(|| Finder::new("gitlab")));
#[cfg(feature = "js")]
pub(super) static CIRCLECI: Word = Word(LazyLock::new(|| Finder::new(".circleci")));

impl Word {
    pub(super) fn is_in(&self, path: &Path) -> bool {
        self.0.find(path.as_os_str().as_encoded_bytes()).is_some()
    }
}

pub(super) fn deciding_end(name: &str) -> Option<&str> {
    if name.starts_with(['C', 'D', 'd']) {
        return None;
    }
    let (_, end) = name.rsplit_once('.')?;
    let decides = match end {
        "cjs" | "css" | "html" | "js" | "jsx" | "markdown" | "md" | "mdx" | "mjs" | "py" | "rs"
        | "scss" | "toml" | "ts" | "tsx" | "txt" => true,
        "json" => name != "package.json" && !name.ends_with(".tf.json"),
        "yaml" | "yml" => !dart::is_dart_config(name),
        _ => false,
    };
    decides.then_some(end)
}

pub(super) fn linter(path: &Path, name: &str, end: &str) -> Option<Linter> {
    match end {
        "markdown" | "md" | "mdx" => Some(Linter::Lychee),
        "rs" => Some(Linter::Clippy),
        "yaml" | "yml" => of_yaml(path, name),
        _ => None,
    }
}

fn of_yaml(path: &Path, name: &str) -> Option<Linter> {
    if actions::is_workflow(path) {
        Some(Linter::Actionlint)
    } else if shell::embedded::holds_scripts(path, name) {
        Some(Linter::Scripts)
    } else {
        yaml::is_read(path, name).then_some(Linter::Yaml)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    const STEMS: [&str; 24] = [
        "",
        ".eslintrc",
        ".gitlab-ci",
        "Containerfile",
        "DOCKERFILE",
        "Dockerfile",
        "Fastfile",
        "Gemfile",
        "Makefile",
        "a",
        "a.b",
        "a.dockerfile",
        "a.min",
        "a.tf",
        "action",
        "analysis_options",
        "dockerfile",
        "go",
        "package",
        "pnpm-lock",
        "pubspec",
        "terraform",
        "tsconfig",
        "über",
    ];

    const ENDS: [&str; 30] = [
        "cjs",
        "css",
        "dockerfile",
        "go",
        "html",
        "js",
        "json",
        "jsx",
        "lock",
        "markdown",
        "md",
        "mdx",
        "mjs",
        "mod",
        "php",
        "py",
        "rb",
        "rs",
        "RS",
        "scss",
        "sh",
        "sql",
        "tfvars",
        "toml",
        "ts",
        "tsx",
        "txt",
        "yaml",
        "YML",
        "yml",
    ];

    #[test]
    fn the_short_way_names_the_same_linter() {
        let folders = [
            "",
            "a/b",
            "a/.github/workflows",
            ".gitlab/ci",
            ".gitlab-ci.d/a",
            ".circleci",
            "a/workflows",
        ];
        for folder in folders {
            for stem in STEMS {
                for end in ENDS {
                    let path = Path::new(folder).join(format!("{stem}.{end}"));
                    let name = super::name_of(&path).unwrap();
                    if let Some(end) = super::deciding_end(&name) {
                        assert_eq!(
                            super::linter(&path, &name, end),
                            super::super::linter_with_care(&path, &name),
                            "{}",
                            path.display()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_name_is_the_one_of_the_standard_library() {
        for path in [
            "", "/", ".", "..", "a", "a/", "a/b.rs", "/a/b", "a/.", "a/..", "a/b//", "a//b", "./a",
            "../a", "a/./b", "ü/ß.md",
        ] {
            let path = PathBuf::from(path);
            let known = path.file_name().map(|name| name.to_string_lossy());
            assert_eq!(super::name_of(&path), known, "{}", path.display());
        }
    }
}
