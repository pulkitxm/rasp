use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::stable::Settled;
use crate::cache::{Lookup, Pending, ResultCache};
use crate::config::{FmtConfig, Home};
use crate::engine::read_bytes;
use crate::tools::tool_key::Key;
use crate::tools::{self, Formatter, project_formatter};

pub(super) struct Caches {
    open: Vec<ResultCache>,
    files: HashMap<(Formatter, PathBuf), usize>,
    settings: tools::SettingsKeys,
}

pub(super) enum Cached {
    Known(Settled),
    Miss(Option<Pending>),
}

pub(super) enum Found {
    Clean,
    Known(Settled, Vec<u8>),
    New(Option<Pending>, Option<Vec<u8>>),
}

impl Caches {
    pub(super) fn none() -> Self {
        Self {
            open: Vec::new(),
            files: HashMap::new(),
            settings: tools::SettingsKeys::default(),
        }
    }

    pub(super) fn open(root: &Path, files: Vec<(Formatter, PathBuf, Arc<Home>)>) -> Self {
        if crate::cache::disabled() {
            return Self::none();
        }
        let mut groups: Vec<(Formatter, Arc<Home>, Vec<PathBuf>)> = Vec::new();
        let mut known: HashMap<(Formatter, PathBuf), usize> = HashMap::new();
        for (formatter, path, home) in files {
            let at = *known
                .entry((formatter, home.key().to_path_buf()))
                .or_insert_with(|| {
                    groups.push((formatter, home, Vec::new()));
                    groups.len() - 1
                });
            if let Some((_, _, paths)) = groups.get_mut(at) {
                paths.push(path);
            }
        }
        let mut stores: HashMap<Formatter, ResultCache> = HashMap::new();
        let mut caches = Self::none();
        for (formatter, home, paths) in groups {
            let Some(namespace) = namespace(formatter, root, &paths, &home.config.fmt) else {
                continue;
            };
            let results = stores
                .entry(formatter)
                .or_insert_with(|| ResultCache::open(root, &name(formatter), 0))
                .fork(namespace);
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

    pub(super) fn lookup(&self, tool: Formatter, path: &Path, rel: &str) -> Found {
        let found = self
            .get(tool, path)
            .and_then(|results| {
                let settings = self.settings.of(path)?;
                Some(results.lookup_covering(path, (rel, settings), &Settled::covers))
            })
            .unwrap_or(Lookup::Miss(None));
        match found {
            Lookup::Hit((settled, content)) => match settled.known_for(content) {
                Settled::Clean => Found::Clean,
                settled => known(settled, content, read_bytes(path)),
            },
            Lookup::Miss(Some(mut pending)) => {
                let bytes = pending.take_bytes();
                Found::New(Some(pending), Some(bytes))
            }
            Lookup::Miss(None) => Found::New(None, read_bytes(path)),
        }
    }

    pub(super) fn lookup_text(
        &self,
        tool: Formatter,
        path: &Path,
        rel: &str,
        text: &str,
    ) -> Cached {
        self.get(tool, path).map_or(Cached::Miss(None), |results| {
            match results.lookup_text(rel, text, &Settled::covers) {
                Lookup::Hit((settled, content)) => Cached::Known(settled.known_for(content)),
                Lookup::Miss(pending) => Cached::Miss(pending),
            }
        })
    }

    pub(super) fn store(
        &self,
        tool: Formatter,
        path: &Path,
        pending: Option<Pending>,
        settled: &Settled,
    ) {
        if let (Some(results), Some(pending)) = (self.get(tool, path), pending)
            && !tools::asked_the_project(path)
            && self
                .settings
                .still_hold(&tools::SettingsKeys::default(), path)
        {
            results.store(pending, settled);
        }
    }
}

fn known(settled: Settled, content: u128, bytes: Option<Vec<u8>>) -> Found {
    match bytes {
        Some(bytes) if crate::cache::content(&bytes) == content => Found::Known(settled, bytes),
        bytes => Found::New(None, bytes),
    }
}

fn name(formatter: Formatter) -> String {
    format!("fmt-{formatter:?}").to_ascii_lowercase()
}

const RUBOCOP_FILES: &[&str] = &[
    ".rubocop",
    ".rubocop.yml",
    ".rubocop_todo.yml",
    ".config/.rubocop.yml",
    ".config/rubocop/config.yml",
    ".ruby-version",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
    "Gemfile",
    "Gemfile.lock",
    "gems.rb",
    "gems.locked",
];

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
        Formatter::Gofmt => {}
        #[cfg(feature = "sql")]
        Formatter::Sqruff => {}
        Formatter::Terraform | Formatter::Buf => return None,
        Formatter::ClangFormat => {
            const CONFIGS: [&str; 2] = [".clang-format", "_clang-format"];
            key.ancestors(files, &CONFIGS)?;
            key.ancestors(files, &[".clang-format-ignore"])?;
            key.follow_folders(&CONFIGS, rasp_cfamily::config::folders_inherited_by)?;
        }
        Formatter::Mago => {
            key.tool(&tools::php::MAGO)?;
            key.ancestors(files, &tools::php::CONFIG_NAMES)?;
            key.ancestors(files, &["composer.json"])?;
            key.part(Some(tools::php::format_identity(files)))?;
            key.file(root.join("mago.toml"));
            key.file(root.join("composer.json"));
            key.files(tools::php::user_configs());
            key.env(&["MAGO_"]);
        }
        Formatter::Ktlint => {
            key.tool(&tools::kotlin::KTLINT)?;
            key.binary(tools::kotlin::java()?)?;
            key.ancestors(files, &[".editorconfig"])?;
            key.part(Some(project_formatter::identity(files, |path| {
                format!("{:?}", project_formatter::kotlin_by_ktlint(path))
            })))?;
            key.env(&[
                "KTLINT_",
                "JAVA_TOOL_OPTIONS",
                "JDK_JAVA_OPTIONS",
                "_JAVA_OPTIONS",
            ]);
        }
        Formatter::GoogleJavaFormat => {
            tools::java::format_identity(&mut key, files, &config.java)?;
        }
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
            key.ancestors(files, &[".swift-format", ".swiftformat", ".swift-version"])?;
            key.env(&["TOOLCHAINS", "DEVELOPER_DIR", "SWIFTLY_", "SDKROOT"]);
        }
        Formatter::Rubocop => {
            tools::ruby::format_identity(&mut key, root)?;
            key.ancestors(files, RUBOCOP_FILES)?;
            key.files(tools::ruby::gemspecs_above(files));
            key.files(tools::ruby::files_named_by_options(files));
            key.home(&[".rubocop.yml", ".config/rubocop/config.yml"]);
            key.follow_yaml(&["inherit_from", "require", "plugins"])?;
            key.env(&["RUBOCOP_", "BUNDLE_", "GEM_", "RUBY", "RBENV_", "ASDF_"]);
        }
    }
    key.finish(&name(formatter), |path, text| {
        formatter == Formatter::Mago && tools::php::has_a_base(path, text)
    })
}

#[cfg(test)]
mod tests {
    use super::{Found, Settled, known};

    #[test]
    fn a_file_saved_after_its_lookup_is_formatted_as_it_is_now() {
        let settled = |seen: &[u8]| {
            let becomes = Settled::Becomes {
                text: "new".to_owned(),
                seen: vec![crate::cache::content(seen)],
            };
            let bytes = Some(b"old".to_vec());
            known(becomes, crate::cache::content(seen), bytes)
        };
        assert!(matches!(settled(b"old"), Found::Known(_, bytes) if bytes == b"old"));
        assert!(matches!(settled(b"other"), Found::New(None, Some(bytes)) if bytes == b"old"));
    }
}
