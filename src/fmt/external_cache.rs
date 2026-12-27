use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use rayon::prelude::*;

use super::stable::Settled;
use crate::cache::{Later, Lookup, Pending, Quiet, ResultCache};
use crate::config::{FmtConfig, Home};
use crate::tools::tool_key::Key;
use crate::tools::{self, Formatter, project_formatter};

pub(super) struct Caches {
    open: Vec<Group>,
    files: HashMap<(Formatter, PathBuf), usize>,
}

struct Group {
    formatter: Formatter,
    root: PathBuf,
    home: Arc<Home>,
    paths: Vec<PathBuf>,
    inputs: Inputs,
    results: ResultCache,
    opened: Later,
    quiet: OnceLock<Mutex<Quiet>>,
    waiting: Mutex<Vec<(Pending, Settled)>>,
}

struct Inputs {
    key: Key,
    gems: Option<Key>,
    rust: Option<tools::rustfmt::Read>,
    namespace: u128,
}

pub(super) enum Cached {
    Known(Known),
    Miss(Option<Pending>),
}

pub(super) struct Known {
    settled: Settled,
    content: u128,
}

impl Known {
    pub(super) const fn is_clean(&self) -> bool {
        matches!(self.settled, Settled::Clean)
    }

    pub(super) fn of(self, text: &str) -> Option<Settled> {
        (crate::cache::content(text.as_bytes()) == self.content).then_some(self.settled)
    }
}

impl Group {
    fn found(&self, found: Lookup<(Settled, u128)>) -> Cached {
        match found {
            Lookup::Hit((settled, content)) => Cached::Known(Known {
                settled: settled.known_for(content),
                content,
            }),
            Lookup::Miss(pending) => Cached::Miss(pending.map(|mut pending| {
                self.begin();
                pending.release_bytes();
                pending
            })),
        }
    }

    fn begin(&self) {
        _ = self.quiet.get_or_init(|| {
            let beside = beside(self.formatter, &self.paths, &self.inputs);
            Mutex::new(self.inputs.key.quiet(&beside))
        });
    }

    fn is_unchanged(&self) -> bool {
        let quiet = self.quiet.get();
        quiet.is_none_or(|quiet| quiet.lock().is_ok_and(|mut quiet| quiet.held()))
            && self.inputs.key.has_the_same_tools()
            && (self.reads_the_same() || self.has_the_same_inputs())
    }

    fn reads_the_same(&self) -> bool {
        self.inputs.rust.is_some()
            && self.quiet.get().is_some_and(|quiet| {
                let mut since = self.opened.clone();
                quiet.lock().is_ok_and(|quiet| quiet.held_since(&mut since))
            })
    }

    fn has_the_same_inputs(&self) -> bool {
        inputs(
            self.formatter,
            &self.root,
            &self.paths,
            &self.home.config.fmt,
            self.inputs.gems.clone(),
        )
        .is_some_and(|now| now.namespace == self.inputs.namespace)
    }
}

impl Group {
    fn keep(&self) {
        let waiting = {
            let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *waiting)
        };
        if waiting.is_empty() || !self.is_unchanged() {
            return;
        }
        for (pending, settled) in waiting {
            self.results.store(pending, &settled);
        }
    }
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
        Self::kept_in(root, files, |name| ResultCache::open(root, name, 0))
    }

    fn kept_in(
        root: &Path,
        files: Vec<(Formatter, PathBuf, Arc<Home>)>,
        open: impl Fn(&str) -> ResultCache,
    ) -> Self {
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
        let opened = Later::from_now();
        let mut stores: HashMap<Formatter, ResultCache> = HashMap::new();
        let mut caches = Self::none();
        for (formatter, home, paths) in groups {
            let Some(inputs) = inputs(formatter, root, &paths, &home.config.fmt, None) else {
                continue;
            };
            let results = stores
                .entry(formatter)
                .or_insert_with(|| open(&name(formatter)))
                .fork(inputs.namespace);
            if !results.enabled() {
                continue;
            }
            let index = caches.open.len();
            for path in &paths {
                _ = caches.files.insert((formatter, path.clone()), index);
            }
            caches.open.push(Group {
                formatter,
                root: root.to_path_buf(),
                home,
                paths,
                inputs,
                results,
                opened: opened.clone(),
                quiet: OnceLock::new(),
                waiting: Mutex::default(),
            });
        }
        caches
    }

    fn get(&self, formatter: Formatter, path: &Path) -> Option<&Group> {
        self.files
            .get(&(formatter, path.to_path_buf()))
            .and_then(|index| self.open.get(*index))
    }

    pub(super) fn lookup(&self, tool: Formatter, path: &Path, rel: &str) -> Cached {
        let Some((group, key)) = self.get(tool, path).zip(entry(tool, path, rel)) else {
            return Cached::Miss(None);
        };
        group.found(group.results.lookup_covering(path, &key, &Settled::covers))
    }

    pub(super) fn lookup_text(
        &self,
        tool: Formatter,
        path: &Path,
        rel: &str,
        text: &str,
    ) -> Cached {
        let Some((group, key)) = self.get(tool, path).zip(entry(tool, path, rel)) else {
            return Cached::Miss(None);
        };
        group.found(group.results.lookup_text(&key, text, &Settled::covers))
    }

    pub(super) fn keep(&self) {
        if rayon::current_thread_index().is_some() {
            self.open.par_iter().for_each(Group::keep);
        } else {
            self.open.iter().for_each(Group::keep);
        }
    }

    pub(super) fn begin(&self, tool: Formatter, path: &Path) {
        if let Some(group) = self.get(tool, path) {
            group.begin();
        }
    }

    pub(super) fn were_quiet(&self, tool: Formatter, path: &Path, mut since: Later) -> bool {
        self.get(tool, path)
            .and_then(|group| group.quiet.get()?.lock().ok())
            .is_some_and(|quiet| quiet.held_since(&mut since))
    }

    pub(super) fn store(
        &self,
        tool: Formatter,
        path: &Path,
        pending: Option<Pending>,
        text: &str,
        settled: &Settled,
    ) {
        if tool == Formatter::Rubocop && !tools::ruby::is_from_rubocop(path) {
            return;
        }
        if let (Some(group), Some(pending)) = (self.get(tool, path), pending)
            && pending.is_of(text)
        {
            group
                .waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((pending, settled.clone()));
        }
    }
}

pub(super) const fn takes_longer_than_its_key(tool: Formatter) -> bool {
    matches!(
        tool,
        Formatter::Shfmt | Formatter::Ktlint | Formatter::GoogleJavaFormat
    )
}

fn beside(formatter: Formatter, files: &[PathBuf], inputs: &Inputs) -> Vec<PathBuf> {
    match formatter {
        Formatter::Rustfmt => inputs.rust.as_ref().map_or_default(tools::rustfmt::places),
        #[cfg(feature = "php")]
        Formatter::Mago => tools::php_format::places(files),
        Formatter::Rubocop => tools::rubocop::gemspec_places(files),
        _ => Vec::new(),
    }
}

fn entry<'a>(tool: Formatter, path: &Path, rel: &'a str) -> Option<Cow<'a, str>> {
    if tool != Formatter::Dart {
        return Some(Cow::Borrowed(rel));
    }
    let settings = tools::dart::format_identity(path)?;
    Some(Cow::Owned(format!("{rel}\n{settings:032x}")))
}

fn name(formatter: Formatter) -> String {
    format!("fmt-{formatter:?}").to_ascii_lowercase()
}

const RUBOCOP_FILES: &[&str] = &[
    ".rubocop",
    ".rubocop.yml",
    ".rubocop_todo.yml",
    ".standard.yml",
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

fn inputs(
    formatter: Formatter,
    root: &Path,
    files: &[PathBuf],
    config: &FmtConfig,
    known: Option<Key>,
) -> Option<Inputs> {
    let mut gems = None;
    let mut rust = None;
    let mut key = Key::new(format!("{formatter:?}\n{config:?}"));
    match formatter {
        Formatter::Shfmt => {
            key.tool(&tools::shell::SHFMT)?;
            key.ancestors(files, &[".editorconfig"])?;
            key.home(&[
                ".config/shfmt/editorconfig",
                "Library/Application Support/shfmt/editorconfig",
            ]);
        }
        Formatter::Gofmt | Formatter::Terraform | Formatter::Buf => return None,
        Formatter::ClangFormat => {
            const CONFIGS: [&str; 2] = [".clang-format", "_clang-format"];
            key.ancestors(files, &CONFIGS)?;
            key.ancestors(files, &[".clang-format-ignore"])?;
            key.follow_folders(&CONFIGS, rasp_cfamily::config::folders_inherited_by)?;
        }
        #[cfg(feature = "php")]
        Formatter::Mago => {
            tools::php_format::format_identity(&mut key, files)?;
            key.ancestors(files, &["composer.json"])?;
        }
        Formatter::Ktlint => {
            key.tool(&tools::kotlin::KTLINT)?;
            key.java()?;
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
        Formatter::Rustfmt => {
            let (identity, read) = tools::rustfmt::identity(files)?;
            key.part(Some(identity))?;
            rust = Some(read);
        }
        Formatter::SwiftFormat => {
            key.ancestors(
                files,
                &[".swift-format", ".swiftformat", ".swift-format-ignore"],
            )?;
        }
        Formatter::Rubocop => {
            if !tools::ruby::needs_rubocop(files, config.ruby)
                || tools::ruby::has_result_options(files)
            {
                return None;
            }
            if let Some(known) = known {
                key = known;
            } else {
                tools::rubocop::format_identity(&mut key, root, files)?;
            }
            gems = Some(key.clone());
            key.ancestors(files, RUBOCOP_FILES)?;
            key.files(tools::rubocop::gemspecs_above(files));
            key.home(&[".rubocop.yml", ".config/rubocop/config.yml"]);
            key.follow_yaml(&["inherit_from", "require", "plugins"])?;
            if key.mentions(&["<%", "inherit_gem"]) {
                return None;
            }
            key.env(&["RUBOCOP_", "BUNDLE_", "GEM_", "RUBY", "RBENV_", "ASDF_"]);
            let namespace = key.finish(&name(formatter), tools::rubocop::options_load_more)?;
            return Some(Inputs {
                key,
                gems,
                rust: None,
                namespace,
            });
        }
        Formatter::Dart => {
            return Some(Inputs {
                key,
                gems,
                rust: None,
                namespace: crate::cache::namespace(&name(formatter), &[]),
            });
        }
        #[cfg(feature = "sql")]
        Formatter::Sqruff => return None,
    }
    let namespace = key.finish(&name(formatter), |_, _| false)?;
    Some(Inputs {
        key,
        gems,
        rust,
        namespace,
    })
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::{Cached, Caches, Settled};
    use crate::cache::ResultCache;
    use crate::config::{Config, Home};
    use crate::tools::Formatter;

    const TEXT: &str = "text\n";

    fn is_stored(formatter: Formatter, file: &str, during: &dyn Fn(&Path)) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("above/project");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join(file);
        std::fs::write(&path, TEXT).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(40));
        let home = Arc::new(Home::of(dir.path(), Config::default()).unwrap());
        let open = || {
            let files = vec![(formatter, path.clone(), Arc::clone(&home))];
            Caches::kept_in(&root, files, |name| {
                ResultCache::at(dir.path().join("cache").join(name), 0)
            })
        };
        let caches = open();
        let Cached::Miss(pending) = caches.lookup(formatter, &path, file) else {
            panic!("{file} is known");
        };
        assert!(pending.is_some());
        during(&root);
        let text = std::fs::read_to_string(&path).unwrap();
        caches.store(formatter, &path, pending, &text, &Settled::Clean);
        caches.keep();
        drop(caches);
        std::fs::write(&path, TEXT).unwrap();
        matches!(open().lookup(formatter, &path, file), Cached::Known(_))
    }

    #[test]
    fn a_config_that_came_and_went_is_noticed() {
        let mut cases = vec![(
            Formatter::Rustfmt,
            "a.rs",
            [
                "rustfmt.toml",
                "../.rustfmt.toml",
                "Cargo.toml",
                "rust-toolchain",
            ],
        )];
        cases.push((
            Formatter::ClangFormat,
            "a.c",
            [
                ".clang-format",
                "../_clang-format",
                "../.clang-format",
                ".clang-format-ignore",
            ],
        ));
        #[cfg(feature = "php")]
        cases.push((
            Formatter::Mago,
            "a.php",
            [
                "mago.toml",
                "../mago.toml",
                "composer.json",
                "../composer.json",
            ],
        ));
        for (formatter, file, configs) in cases {
            assert!(is_stored(formatter, file, &|_| {}), "{file}");
            assert!(is_stored(formatter, file, &|root| {
                std::fs::write(root.join("other"), "").unwrap();
            }));
            for config in configs {
                let came_and_went = |root: &Path| {
                    std::fs::write(root.join(config), "").unwrap();
                    std::fs::remove_file(root.join(config)).unwrap();
                };
                assert!(!is_stored(formatter, file, &came_and_went), "{config}");
            }
        }
    }

    #[test]
    fn an_answer_for_another_text_is_not_stored() {
        let another = |root: &Path| std::fs::write(root.join("a.rs"), "TEXT\n").unwrap();
        assert!(!is_stored(Formatter::Rustfmt, "a.rs", &another));
    }
}
