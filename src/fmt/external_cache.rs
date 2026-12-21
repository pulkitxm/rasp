use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::cache::{Lookup, Pending, ResultCache};
use crate::config::{FmtConfig, Home};
use crate::tools::tool_key::Key;
use crate::tools::{self, Formatter};

pub(super) struct Caches {
    open: Vec<ResultCache>,
    files: HashMap<(Formatter, PathBuf), usize>,
}

pub(super) enum Cached {
    Clean,
    Formatted(String),
    Miss(Option<Pending>),
}

impl Caches {
    pub(super) fn none() -> Self {
        Self {
            open: Vec::new(),
            files: HashMap::new(),
        }
    }

    pub(super) fn open(root: &Path, files: Vec<(Formatter, PathBuf, Arc<Home>)>) -> Self {
        if crate::cache::disabled() {
            return Self::none();
        }
        let mut groups: Vec<(Formatter, Arc<Home>, Vec<PathBuf>)> = Vec::new();
        for (formatter, path, home) in files {
            match groups
                .iter_mut()
                .find(|(known, at, _)| *known == formatter && at.key() == home.key())
            {
                Some((_, _, paths)) => paths.push(path),
                None => groups.push((formatter, home, vec![path])),
            }
        }
        let mut caches = Self::none();
        for (formatter, home, paths) in groups {
            let Some(namespace) = namespace(formatter, root, &paths, &home.config.fmt) else {
                continue;
            };
            let results = ResultCache::open(root, &name(formatter), namespace);
            if !results.enabled() {
                continue;
            }
            let index = caches.open.len();
            caches.open.push(results);
            for path in paths {
                _ = caches.files.insert((formatter, path), index);
            }
        }
        caches
    }

    fn get(&self, formatter: Formatter, path: &Path) -> Option<&ResultCache> {
        self.files
            .get(&(formatter, path.to_path_buf()))
            .and_then(|index| self.open.get(*index))
    }

    pub(super) fn lookup(&self, tool: Formatter, path: &Path, rel: &str) -> Cached {
        let Some(results) = self.get(tool, path) else {
            return Cached::Miss(None);
        };
        match results.lookup(path, rel, |_: &Option<String>| true) {
            Lookup::Hit(None) => Cached::Clean,
            Lookup::Hit(Some(output)) => Cached::Formatted(output),
            Lookup::Miss(pending) => Cached::Miss(pending.map(|mut pending| {
                pending.release_bytes();
                pending
            })),
        }
    }

    pub(super) fn store(
        &self,
        tool: Formatter,
        path: &Path,
        pending: Option<Pending>,
        text: &str,
        output: &str,
    ) {
        if let (Some(results), Some(pending)) = (self.get(tool, path), pending) {
            let value = (output != text).then(|| output.to_owned());
            results.store(pending, &value);
        }
    }
}

fn name(formatter: Formatter) -> String {
    format!("fmt-{formatter:?}").to_ascii_lowercase()
}

fn namespace(
    formatter: Formatter,
    root: &Path,
    files: &[PathBuf],
    config: &FmtConfig,
) -> Option<u128> {
    let mut key = Key::new(format!("{formatter:?}\n{config:?}"));
    match formatter {
        Formatter::Shfmt => {
            key.tool(&tools::shell::SHFMT)?;
            key.ancestors(files, &[".editorconfig"])?;
        }
        Formatter::Gofmt => key.tool(&tools::golang::GOFMT)?,
        Formatter::Terraform => key.tool(&tools::terraform::TERRAFORM)?,
        Formatter::ClangFormat => {
            key.tool(&tools::cfamily::CLANG_FORMAT)?;
            key.ancestors(
                files,
                &[".clang-format", "_clang-format", ".clang-format-ignore"],
            )?;
        }
        Formatter::Buf => {
            key.tool(&tools::proto::BUF)?;
            key.ancestors(files, &["buf.yaml", "buf.work.yaml"])?;
        }
        Formatter::Mago => {
            key.tool(&tools::php::MAGO)?;
            key.ancestors(files, &["mago.toml", "composer.json"])?;
            key.file(root.join("mago.toml"));
            key.file(root.join("composer.json"));
            key.env(&["MAGO_"]);
        }
        Formatter::Ktlint => {
            key.tool(&tools::kotlin::KTLINT)?;
            key.binary(tools::kotlin::java()?)?;
            key.ancestors(files, &[".editorconfig"])?;
            key.env(&[
                "KTLINT_",
                "JAVA_TOOL_OPTIONS",
                "JDK_JAVA_OPTIONS",
                "_JAVA_OPTIONS",
            ]);
        }
        Formatter::GoogleJavaFormat => tools::java::format_identity(&mut key, &config.java)?,
        Formatter::Dart => {
            tools::dart::format_identity(&mut key)?;
            key.ancestors(
                files,
                &[
                    "analysis_options.yaml",
                    "pubspec.yaml",
                    "pubspec.lock",
                    ".dart_tool/package_config.json",
                ],
            )?;
            key.follow_yaml(&["include"])?;
            key.env(&["DART_", "FLUTTER_", "PUB_"]);
        }
        Formatter::Rustfmt => {
            tools::rust::format_identity(&mut key, files)?;
            key.ancestors(
                files,
                &[
                    "rustfmt.toml",
                    ".rustfmt.toml",
                    "Cargo.toml",
                    "rust-toolchain",
                    "rust-toolchain.toml",
                ],
            )?;
            key.home(&[
                "rustfmt.toml",
                ".rustfmt.toml",
                ".config/rustfmt/rustfmt.toml",
                ".config/rustfmt/.rustfmt.toml",
                "Library/Application Support/rustfmt/rustfmt.toml",
                "Library/Application Support/rustfmt/.rustfmt.toml",
            ]);
            if let Some(appdata) = std::env::var_os("APPDATA") {
                key.file(PathBuf::from(&appdata).join("rustfmt").join("rustfmt.toml"));
                key.file(
                    PathBuf::from(&appdata)
                        .join("rustfmt")
                        .join(".rustfmt.toml"),
                );
            }
            key.env(&["RUSTUP_", "RUSTFMT"]);
        }
        Formatter::SwiftFormat => {
            tools::swift::format_identity(&mut key, root)?;
            key.ancestors(files, &[".swift-format", ".swift-version"])?;
            key.env(&["TOOLCHAINS", "DEVELOPER_DIR", "SWIFTLY_", "SDKROOT"]);
        }
        Formatter::Rubocop => {
            tools::ruby::format_identity(&mut key, root)?;
            key.ancestors(
                files,
                &[
                    ".rubocop.yml",
                    ".rubocop_todo.yml",
                    ".ruby-version",
                    ".tool-versions",
                    "Gemfile",
                    "Gemfile.lock",
                    "gems.rb",
                    "gems.locked",
                ],
            )?;
            key.home(&[".rubocop.yml", ".config/rubocop/config.yml"]);
            key.follow_yaml(&["inherit_from", "require", "plugins"])?;
            key.env(&["RUBOCOP_", "BUNDLE_", "GEM_", "RUBY", "RBENV_", "ASDF_"]);
        }
        #[cfg(feature = "sql")]
        Formatter::Sqruff => return None,
    }
    key.finish(&name(formatter), |_, _| false)
}
