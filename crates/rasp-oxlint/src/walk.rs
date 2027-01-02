use std::{
    collections::HashSet,
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::Arc,
    sync::OnceLock,
    sync::mpsc,
};

use oxc_config::{all_paths_have_vcs_boundary, configure_walk_builder};
use oxc_linter::loader::lintable_extensions;
use rasp_grep::ignore::{DirEntry, ParallelVisitorBuilder as _, overrides::Override};
use rasp_write::ScriptKind;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::cli::IgnoreOptions;

pub type SkipFile = fn(&Path, u64) -> bool;

static SKIP_FILE: OnceLock<SkipFile> = OnceLock::new();

pub fn skip_files_with(skip: SkipFile) {
    _ = SKIP_FILE.set(skip);
}

pub fn drop_skipped_files(paths: Vec<Arc<OsStr>>) -> Vec<Arc<OsStr>> {
    let Some(skip) = SKIP_FILE.get() else { return paths };
    paths
        .into_par_iter()
        .filter(|path| {
            let path = Path::new(path);
            std::fs::metadata(path).map_or(true, |meta| !skip(path, meta.len()))
        })
        .collect()
}

pub type SkipFolder = fn(&Path) -> bool;

static SKIP_FOLDER: OnceLock<SkipFolder> = OnceLock::new();

pub fn skip_folders_with(skip: SkipFolder) {
    _ = SKIP_FOLDER.set(skip);
}

pub type SkipWalkedFile = fn(&Path) -> bool;

static SKIP_WALKED_FILE: OnceLock<SkipWalkedFile> = OnceLock::new();

pub fn skip_walked_files_with(skip: SkipWalkedFile) {
    _ = SKIP_WALKED_FILE.set(skip);
}

#[derive(Clone)]
struct SkipWalked {
    skip: SkipWalkedFile,
    real_starts: Arc<FxHashMap<PathBuf, PathBuf>>,
}

impl SkipWalked {
    fn new(skip: SkipWalkedFile, starts: &[PathBuf]) -> Self {
        let real_starts = starts
            .iter()
            .filter_map(|start| Some((start.clone(), start.canonicalize().ok()?)))
            .filter(|(start, real)| start != real)
            .collect();
        Self { skip, real_starts: Arc::new(real_starts) }
    }

    fn skips(&self, entry: &DirEntry) -> bool {
        let path = entry.path();
        (self.skip)(path)
            || self.real_name(path, entry.depth()).is_some_and(|real| (self.skip)(&real))
    }

    fn real_name(&self, path: &Path, depth: usize) -> Option<PathBuf> {
        if self.real_starts.is_empty() {
            return None;
        }
        let start = path.ancestors().nth(depth)?;
        Some(self.real_starts.get(start)?.join(path.strip_prefix(start).ok()?))
    }
}

#[derive(Debug, Clone)]
pub struct Extensions(pub Vec<&'static str>);

impl Default for Extensions {
    fn default() -> Self {
        Self(lintable_extensions())
    }
}

pub struct Walk {
    inner: rasp_grep::ignore::WalkBuilder,
    names_only_files: bool,
    /// The file extensions to include during the traversal.
    extensions: Extensions,
    skip_folder: Option<SkipFolder>,
    skip_file: Option<SkipWalked>,
}

type Refused = Vec<rasp_grep::ignore::Error>;

type Collected = (Vec<Arc<OsStr>>, Vec<PathBuf>, Refused);

fn drop_files_seen_before(paths: &mut Vec<Arc<OsStr>>, linked: &[PathBuf]) {
    if linked.is_empty() {
        return;
    }
    let real = |path: &OsStr| Path::new(path).canonicalize().ok();
    let is_linked = |path: &OsStr| {
        let mut above = Path::new(path).ancestors().skip(1);
        above.any(|folder| linked.iter().any(|link| link == folder))
    };
    let (mut behind, direct): (Vec<_>, Vec<_>) = paths.drain(..).partition(|path| is_linked(path));
    let mut seen: HashSet<PathBuf> = direct.iter().filter_map(|path| real(path)).collect();
    behind.sort_unstable();
    behind.retain(|path| real(path).is_none_or(|file| seen.insert(file)));
    paths.extend(direct.into_iter().chain(behind));
}

struct WalkBuilder {
    sender: mpsc::Sender<Collected>,
    extensions: Extensions,
    skip_folder: Option<SkipFolder>,
    skip_file: Option<SkipWalked>,
}

impl<'s> rasp_grep::ignore::ParallelVisitorBuilder<'s> for WalkBuilder {
    fn build(&mut self) -> Box<dyn rasp_grep::ignore::ParallelVisitor + 's> {
        Box::new(WalkCollector {
            paths: vec![],
            linked: vec![],
            refused: vec![],
            sender: self.sender.clone(),
            extensions: self.extensions.clone(),
            skip_folder: self.skip_folder,
            skip_file: self.skip_file.clone(),
        })
    }
}

struct WalkCollector {
    paths: Vec<Arc<OsStr>>,
    linked: Vec<PathBuf>,
    refused: Refused,
    sender: mpsc::Sender<Collected>,
    extensions: Extensions,
    skip_folder: Option<SkipFolder>,
    skip_file: Option<SkipWalked>,
}

impl Drop for WalkCollector {
    fn drop(&mut self) {
        let paths = std::mem::take(&mut self.paths);
        let linked = std::mem::take(&mut self.linked);
        self.sender.send((paths, linked, std::mem::take(&mut self.refused))).unwrap();
    }
}

impl rasp_grep::ignore::ParallelVisitor for WalkCollector {
    fn visit(
        &mut self,
        entry: Result<rasp_grep::ignore::DirEntry, rasp_grep::ignore::Error>,
    ) -> rasp_grep::ignore::WalkState {
        match entry {
            Ok(entry) => {
                if let Some(error) = entry.error().filter(|error| error.refusal().is_some()) {
                    self.refused.push(error.clone());
                }
                // Skip VCS metadata directories because they are not special cases for `.hidden(false)`.
                // <https://github.com/BurntSushi/ripgrep/issues/3099#issuecomment-3052460027>
                if entry.file_type().is_some_and(|ty| ty.is_dir())
                    && (entry.file_name() == ".git" || entry.file_name() == ".jj")
                {
                    return rasp_grep::ignore::WalkState::Skip;
                }
                if entry.depth() > 0
                    && entry.file_type().is_some_and(|ty| ty.is_dir())
                    && self.skip_folder.is_some_and(|skip| skip(entry.path()))
                {
                    return rasp_grep::ignore::WalkState::Skip;
                }
                if entry.path_is_symlink() && entry.file_type().is_some_and(|ty| ty.is_dir()) {
                    self.linked.push(entry.path().to_path_buf());
                }
                if Walk::is_wanted_entry(&entry, &self.extensions)
                    && !(entry.depth() > 0
                        && self.skip_file.as_ref().is_some_and(|skip| skip.skips(&entry)))
                {
                    self.paths.push(entry.path().as_os_str().into());
                }
                rasp_grep::ignore::WalkState::Continue
            }
            Err(error) => {
                if error.refusal().is_some() {
                    self.refused.push(error);
                } else if error
                    .io_error()
                    .is_some_and(|error| error.kind() != std::io::ErrorKind::PermissionDenied)
                {
                    error.name_unread(Path::new("."));
                }
                rasp_grep::ignore::WalkState::Skip
            }
        }
    }
}
impl Walk {
    pub fn named_files(paths: &[PathBuf]) -> Vec<Arc<OsStr>> {
        let extensions = Extensions::default();
        let wanted = paths.iter().filter(|path| Self::is_wanted_name(path, &extensions));
        wanted.map(|path| path.as_os_str().into()).collect()
    }

    /// Will not canonicalize paths.
    /// # Panics
    pub fn new(
        paths: &[PathBuf],
        cwd: &Path,
        options: &IgnoreOptions,
        override_builder: Option<Override>,
    ) -> Self {
        assert!(!paths.is_empty(), "At least one path must be provided to Walk::new");

        let mut inner = rasp_grep::ignore::WalkBuilder::new(
            paths
                .iter()
                .next()
                .expect("Expected paths parameter to Walk::new() to contain at least one path."),
        );

        if let Some(paths) = paths.get(1..) {
            for path in paths {
                inner.add(path);
            }
        }

        if !options.no_ignore.cli {
            inner.add_custom_ignore_filename(&options.ignore_path);
            inner.add_custom_ignore_filename(".raspignore");

            if let Some(override_builder) = override_builder {
                inner.overrides(override_builder);
            }
        }

        let respect_gitignore = !options.no_ignore.vcs;
        // `require_git` is inert once the git layer is off, so skip the boundary stats.
        let has_vcs_boundary = respect_gitignore && all_paths_have_vcs_boundary(paths, cwd);
        configure_walk_builder(&mut inner, has_vcs_boundary, respect_gitignore)
            .follow_links(true)
            .enter_links_in_links_once(true);
        let names_only_files = paths.iter().all(|path| path.is_file());
        let skip_folder = SKIP_FOLDER.get().copied().filter(|_| !options.no_ignore.cli);
        let skip_file = SKIP_WALKED_FILE
            .get()
            .filter(|_| !options.no_ignore.cli && !names_only_files)
            .map(|skip| SkipWalked::new(*skip, paths));
        Self { inner, names_only_files, extensions: Extensions::default(), skip_folder, skip_file }
    }

    pub fn paths(mut self) -> std::io::Result<Vec<Arc<OsStr>>> {
        // Use the same thread count as rayon (controlled by `--threads`)
        let mut threads = rayon::current_num_threads();
        if !self.names_only_files {
            rasp_write::can_start(threads)?;
        }
        let mut paths = Vec::new();
        let mut left_out = Vec::new();
        drop(rasp_write::once_a_file_is_free(|| {
            left_out = self.collect(threads, &mut paths);
            threads = 1;
            left_out.iter().find_map(rasp_grep::ignore::Error::refusal).map_or(Ok(()), Err)
        }));
        for error in &left_out {
            error.name_unread(Path::new("."));
        }
        Ok(paths)
    }

    fn collect(&mut self, threads: usize, paths: &mut Vec<Arc<OsStr>>) -> Refused {
        let (sender, receiver) = mpsc::channel::<Collected>();
        let extensions = self.extensions.clone();
        let mut builder = WalkBuilder {
            sender,
            extensions,
            skip_folder: self.skip_folder,
            skip_file: self.skip_file.clone(),
        };
        if self.names_only_files {
            let mut collector = builder.build();
            for entry in self.inner.build() {
                _ = collector.visit(entry);
            }
        } else {
            self.inner.threads(threads).build_parallel().visit(&mut builder);
        }
        drop(builder);
        paths.clear();
        let mut refused = Vec::new();
        let mut linked = Vec::new();
        for (found, links, errors) in receiver {
            paths.extend(found);
            linked.extend(links);
            refused.extend(errors);
        }
        drop_files_seen_before(paths, &linked);
        refused
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub fn with_extensions(mut self, extensions: Extensions) -> Self {
        self.extensions = extensions;
        self
    }

    fn is_wanted_entry(dir_entry: &DirEntry, extensions: &Extensions) -> bool {
        let Some(file_type) = dir_entry.file_type() else { return false };
        #[expect(
            clippy::filetype_is_file,
            reason = "non-regular files like named pipes can block indefinitely on open"
        )]
        if !file_type.is_file() {
            return false;
        }
        Self::is_wanted_name(dir_entry.path(), extensions)
    }

    fn is_wanted_name(path: &Path, extensions: &Extensions) -> bool {
        let Some(file_name) = path.file_name() else { return false };
        let file_name = file_name.to_string_lossy();
        let file_name = file_name.as_ref();
        if [".min.", "-min.", "_min."].iter().any(|e| file_name.contains(e)) {
            return false;
        }
        let Some(extension) = path.extension() else {
            return extensions.0.contains(&"js")
                && ScriptKind::of_file(path) == Some(ScriptKind::JavaScript);
        };
        let extension = extension.to_string_lossy();
        extensions.0.contains(&extension.as_ref())
    }
}

#[cfg(test)]
mod test {
    use std::{env, ffi::OsString, fs, path::Path, slice};

    use rasp_grep::ignore::overrides::OverrideBuilder;

    use super::{Extensions, Walk};
    use crate::cli::{IgnoreOptions, NoIgnoreKinds};

    fn collect_js_paths(root: &Path, ignore_options: &IgnoreOptions) -> Vec<String> {
        let override_builder = OverrideBuilder::new(root).build().unwrap();

        let mut paths = Walk::new(
            slice::from_ref(&root.to_path_buf()),
            root,
            ignore_options,
            Some(override_builder),
        )
        .with_extensions(Extensions(["js"].to_vec()))
        .paths()
        .unwrap()
        .into_iter()
        .map(|path| Path::new(&path).strip_prefix(root).unwrap().to_string_lossy().to_string())
        .collect::<Vec<_>>();

        paths.sort();
        paths
    }

    fn empty_ignore_options() -> IgnoreOptions {
        IgnoreOptions {
            no_ignore: NoIgnoreKinds::NONE,
            ignore_path: OsString::from(".eslintignore"),
            ignore_pattern: vec![],
        }
    }

    #[test]
    fn test_walk_with_extensions() {
        let fixture = env::current_dir().unwrap().join("fixtures/cli/walk_dir");
        let fixtures = vec![fixture.clone()];
        let ignore_options = IgnoreOptions {
            no_ignore: NoIgnoreKinds::NONE,
            ignore_path: OsString::from(".gitignore"),
            ignore_pattern: vec![],
        };

        let override_builder = OverrideBuilder::new("/").build().unwrap();

        let mut paths = Walk::new(&fixtures, &fixture, &ignore_options, Some(override_builder))
            .with_extensions(Extensions(["js", "vue"].to_vec()))
            .paths()
            .unwrap()
            .into_iter()
            .map(|path| {
                Path::new(&path).strip_prefix(&fixture).unwrap().to_string_lossy().to_string()
            })
            .collect::<Vec<_>>();
        paths.sort();

        assert_eq!(paths, vec!["bar.vue", "foo.js"]);
    }

    #[test]
    fn test_walk_skips_jj_directory() {
        let temp_dir = tempfile::tempdir().unwrap();
        let temp_path = temp_dir.path();

        fs::create_dir(temp_path.join(".jj")).unwrap();
        fs::write(temp_path.join("included.js"), "debugger;").unwrap();
        fs::write(temp_path.join(".jj").join("ignored.js"), "debugger;").unwrap();

        assert_eq!(collect_js_paths(temp_path, &empty_ignore_options()), vec!["included.js"]);
    }
}
