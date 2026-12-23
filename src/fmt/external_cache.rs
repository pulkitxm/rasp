use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::stable::Settled;
use crate::cache::{Lookup, Pending, ResultCache};
use crate::config::FmtConfig;
use crate::engine::read_bytes;
use crate::tools::settings_keys::{Nearest, OfFolder, SettingsKeys, Sources};
use crate::tools::tool_key::{Key, Namespace};
use crate::tools::{self, Formatter, project_formatter};

pub(super) struct Caches {
    open: Vec<(Formatter, ResultCache, SettingsKeys)>,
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
    pub(super) const fn none() -> Self {
        Self { open: Vec::new() }
    }

    pub(super) fn open(root: &Path, files: Vec<(Formatter, PathBuf)>, config: &FmtConfig) -> Self {
        if crate::cache::disabled() {
            return Self::none();
        }
        let mut groups: Vec<(Formatter, Vec<PathBuf>)> = Vec::new();
        for (formatter, path) in files {
            match groups.iter_mut().find(|(known, _)| *known == formatter) {
                Some((_, paths)) => paths.push(path),
                None => groups.push((formatter, vec![path])),
            }
        }
        let open = groups
            .into_iter()
            .filter_map(|(formatter, paths)| {
                let namespace = namespace(formatter, root, &paths, config)?;
                let results = ResultCache::of_tools(root, &name(formatter), namespace);
                let settings = SettingsKeys::from(sources(formatter, config));
                results.enabled().then_some((formatter, results, settings))
            })
            .collect();
        Self { open }
    }

    fn get(&self, formatter: Formatter) -> Option<(&ResultCache, &SettingsKeys)> {
        self.open
            .iter()
            .find(|(known, ..)| *known == formatter)
            .map(|(_, results, settings)| (results, settings))
    }

    pub(super) fn lookup(&self, tool: Formatter, path: &Path, rel: &str) -> Found {
        let found = self
            .get(tool)
            .and_then(|(results, settings)| {
                let settings = settings.of(path)?;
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
        let found = self.get(tool).and_then(|(results, settings)| {
            let settings = settings.of(path)?;
            Some(results.lookup_text((rel, settings), text, &Settled::covers))
        });
        match found.unwrap_or(Lookup::Miss(None)) {
            Lookup::Hit((settled, content)) => Cached::Known(settled.known_for(content)),
            Lookup::Miss(pending) => Cached::Miss(pending),
        }
    }

    pub(super) fn store(
        &self,
        tool: Formatter,
        path: &Path,
        pending: Option<Pending>,
        settled: &Settled,
    ) {
        if let (Some((results, settings)), Some(pending)) = (self.get(tool), pending)
            && settings.still_hold(path)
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

fn sources(formatter: Formatter, config: &FmtConfig) -> Sources {
    let files: &[&str] = match formatter {
        Formatter::Shfmt | Formatter::Ktlint => &[".editorconfig"],
        Formatter::ClangFormat => &[".clang-format", "_clang-format", ".clang-format-ignore"],
        Formatter::Buf => &["buf.yaml", "buf.work.yaml"],
        Formatter::Rustfmt => &[
            "rustfmt.toml",
            ".rustfmt.toml",
            "rust-toolchain",
            "rust-toolchain.toml",
        ],
        Formatter::SwiftFormat => &[
            ".swift-format",
            ".swift-format-ignore",
            ".swiftformat",
            ".swift-version",
        ],
        _ => &[],
    };
    let folder: Option<OfFolder> = match formatter {
        Formatter::Rustfmt => Some(Arc::new(tools::rust::toolchain)),
        Formatter::Ktlint => Some(Arc::new(|path| {
            Some(project_formatter::formats_kotlin(path).to_string())
        })),
        Formatter::SwiftFormat => Some(Arc::new(|path| {
            Some(tools::swift::left_alone(path).to_string())
        })),
        Formatter::GoogleJavaFormat => {
            let style = config.java.style;
            Some(Arc::new(move |path| {
                Some(format!("{:?}", project_formatter::java_style(path, style)))
            }))
        }
        _ => None,
    };
    Sources {
        files,
        nearest: (formatter == Formatter::Rustfmt).then_some(Nearest {
            name: "Cargo.toml",
            read: tools::rust::edition_in,
        }),
        folder,
    }
}

const RUBOCOP_FILES: &[&str] = &[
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
) -> Option<Namespace> {
    let mut key = Key::new(format!("{formatter:?}\n{config:?}"));
    match formatter {
        Formatter::Shfmt => {
            key.tool(&tools::shell::SHFMT)?;
            key.home(&[
                ".config/shfmt/editorconfig",
                "Library/Application Support/shfmt/editorconfig",
            ]);
            key.app_data(&["shfmt/editorconfig"]);
        }
        Formatter::Gofmt => {}
        #[cfg(feature = "sql")]
        Formatter::Sqruff => {}
        Formatter::Terraform => key.tool(&tools::terraform::TERRAFORM)?,
        Formatter::ClangFormat => {
            key.tool(&tools::cfamily::CLANG_FORMAT)?;
        }
        Formatter::Buf => {
            key.tool(&tools::proto::BUF)?;
        }
        Formatter::Mago => {
            key.tool(&tools::php::MAGO)?;
            key.ancestors(files, &tools::php::CONFIG_NAMES)?;
            key.ancestors(files, &["composer.json"])?;
            key.file(root.join("mago.toml"));
            key.file(root.join("composer.json"));
            key.env(&["MAGO_"]);
        }
        Formatter::Ktlint => {
            key.tool(&tools::kotlin::KTLINT)?;
            key.binary(tools::kotlin::java()?)?;
            key.env(&[
                "KTLINT_",
                "JAVA_TOOL_OPTIONS",
                "JDK_JAVA_OPTIONS",
                "_JAVA_OPTIONS",
            ]);
        }
        Formatter::GoogleJavaFormat => {
            tools::java::format_identity(&mut key, &config.java)?;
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
            tools::rust::format_identity(&mut key, files);
            key.home(&[
                "rustfmt.toml",
                ".rustfmt.toml",
                ".config/rustfmt/rustfmt.toml",
                ".config/rustfmt/.rustfmt.toml",
                "Library/Application Support/rustfmt/rustfmt.toml",
                "Library/Application Support/rustfmt/.rustfmt.toml",
            ]);
            key.app_data(&["rustfmt/rustfmt.toml", "rustfmt/.rustfmt.toml"]);
            key.env(&["RUSTUP_", "RUSTFMT"]);
        }
        Formatter::SwiftFormat => {
            tools::swift::format_identity(&mut key, root)?;
            key.home(&[
                ".config/swift-format/config.json",
                "Library/Application Support/swift-format/config.json",
            ]);
            key.env(&["TOOLCHAINS", "DEVELOPER_DIR", "SWIFTLY_", "SDKROOT"]);
        }
        Formatter::Rubocop => {
            tools::ruby::format_identity(&mut key, root)?;
            key.ancestors(files, RUBOCOP_FILES)?;
            key.files(tools::ruby::gemspecs_above(files));
            key.home(&[".rubocop.yml", ".config/rubocop/config.yml"]);
            key.follow_yaml(&["inherit_from", "require", "plugins"])?;
            key.env(&["RUBOCOP_", "BUNDLE_", "GEM_", "RUBY", "RBENV_", "ASDF_"]);
        }
    }
    key.finish(&name(formatter), |_, _| false)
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
