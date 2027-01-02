use std::collections::BTreeSet;
use std::fmt::Debug;
use std::fs;
use std::hash::Hasher;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use filetime::FileTime;
use itertools::Itertools;
use log::{debug, error};
use rayon::iter::ParallelIterator;
use rayon::iter::{IntoParallelIterator, ParallelBridge};
use rkyv::ser::writer::IoWriter;
use rustc_hash::FxHashMap;
use tempfile::NamedTempFile;

use ruff_cache::{CacheKey, CacheKeyHasher};
use ruff_linter::package::PackageRoot;
use ruff_linter::settings::types::PreviewMode;
use ruff_linter::{warn_user, warn_user_once};
use ruff_macros::CacheKey;
use ruff_python_ast::SourceType;
use ruff_workspace::Settings;
use ruff_workspace::script::{Script, should_read_script_metadata};

use twox_hash::XxHash3_64;

use crate::args::ConfigArguments;
use crate::discover::Resolver;
use crate::recall::{Recalled, SettingsKey, Surroundings};

const OWN_CACHE: &str = concat!("rasp-", env!("CARGO_PKG_VERSION"), "-4");

/// [`Path`] that is relative to the package root in [`PackageCache`].
pub(crate) type RelativePath = Path;
/// [`PathBuf`] that is relative to the package root in [`PackageCache`].
pub(crate) type RelativePathBuf = PathBuf;

/// Part of the file key because an explicit Python target can override a script's
/// requirement while leaving the project's target and package cache key unchanged.
#[derive(Clone, Copy, CacheKey)]
pub(crate) enum ScriptCacheMode {
    /// Script metadata is disabled for this file.
    MetadataDisabled,
    /// Cache only scripts with no Ruff settings or Python requirement.
    ProjectOnly,
    /// A Python requirement is cacheable because it changes with the source.
    AllowRequirements,
}

impl ScriptCacheMode {
    pub(crate) fn new(
        preview: PreviewMode,
        source_type: SourceType,
        overrides: &ConfigArguments,
    ) -> Self {
        if !should_read_script_metadata(preview, source_type) {
            Self::MetadataDisabled
        } else if overrides.overrides_script_target() {
            Self::ProjectOnly
        } else {
            Self::AllowRequirements
        }
    }

    pub(crate) fn allows(self, script: Option<&Script>) -> bool {
        match (self, script) {
            (Self::MetadataDisabled, _) | (_, None) => true,
            (Self::ProjectOnly, Some(script)) => !script.declares_settings(),
            (Self::AllowRequirements, Some(script)) => !script.has_ruff_table(),
        }
    }
}

#[derive(CacheKey)]
pub(crate) struct FileCacheKey {
    /// Timestamp when the file was last modified before the (cached) check.
    file_last_modified: FileTime,
    /// Permissions of the file before the (cached) check.
    file_permissions_mode: u32,
    /// Files with nested configurations can share a package cache with a different preview mode.
    script_mode: ScriptCacheMode,
    settings: u64,
    len: u64,
    changed: (i64, i64),
    file: (u64, u64),
    #[cache_key(ignore)]
    settled: bool,
}

const RACY_WINDOW: Duration = Duration::from_secs(2);

fn is_settled(modified: SystemTime, changed: i64) -> bool {
    let now = SystemTime::now();
    let changed = u64::try_from(changed)
        .ok()
        .and_then(|seconds| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds)));
    [Some(modified), changed].into_iter().all(|at| {
        at.and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age > RACY_WINDOW)
    })
}

impl FileCacheKey {
    pub(crate) fn with_rules(mut self, key: u64) -> Self {
        self.settings ^= key;
        self
    }

    pub(crate) fn of_text(
        path: &Path,
        text: &[u8],
        script_mode: ScriptCacheMode,
        settings: &Settings,
        cache: &Cache,
    ) -> Option<FileCacheKey> {
        let key = Self::from_path(path, script_mode, settings, cache).ok()?;
        (rasp_write::read_disk(path).ok()? == text).then_some(key)
    }

    pub(crate) fn from_path(
        path: &Path,
        script_mode: ScriptCacheMode,
        settings: &Settings,
        cache: &Cache,
    ) -> io::Result<FileCacheKey> {
        // Construct a cache key for the file
        #[cfg(not(windows))]
        let metadata = path.metadata()?;
        #[cfg(windows)]
        let metadata = rasp_write::once_let_go(path, || fs::File::open(path))?.metadata()?;

        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::PermissionsExt;
            metadata.permissions().mode()
        };
        #[cfg(windows)]
        let permissions: u32 = metadata.permissions().readonly().into();
        #[cfg(unix)]
        let changed = {
            use std::os::unix::fs::MetadataExt;
            (metadata.ctime(), metadata.ctime_nsec())
        };
        #[cfg(unix)]
        let file = {
            use std::os::unix::fs::MetadataExt;
            (metadata.dev(), metadata.ino())
        };
        #[cfg(windows)]
        let changed = {
            use std::os::windows::fs::MetadataExt;
            let created = metadata.creation_time().cast_signed();
            (created / 10_000_000 - 11_644_473_600, created % 10_000_000)
        };
        #[cfg(windows)]
        let file = (0, 0);
        let modified = metadata.modified()?;

        Ok(FileCacheKey {
            file_last_modified: modified.into(),
            file_permissions_mode: permissions,
            script_mode,
            settings: cache.surroundings(settings).settings,
            len: metadata.len(),
            changed,
            file,
            settled: is_settled(modified, changed.0),
        })
    }
}

/// Cache.
///
/// `Cache` holds everything required to display the diagnostics for a single
/// package. The on-disk representation is represented in [`PackageCache`] (and
/// related) types.
///
/// This type manages the cache file, reading it from disk and writing it back
/// to disk (if required).
#[derive(Debug)]
pub(crate) struct Cache {
    /// Location of the cache.
    path: PathBuf,
    /// Package cache read from disk.
    package: PackageCache,
    /// Changes made compared to the (current) `package`.
    ///
    /// Files that are linted, but are not in `package.files` or are in
    /// `package.files` but are outdated. This gets merged with `package.files`
    /// when the cache is written back to disk in [`Cache::store`].
    changes: Mutex<Vec<Change>>,
    /// The "current" timestamp used as cache for the updates of
    /// [`FileCache::last_seen`]
    #[expect(clippy::struct_field_names)]
    last_seen_cache: u64,
    surroundings: AllSurroundings,
}

type AllSurroundings = Arc<FxHashMap<usize, Surroundings>>;

const CHECKSUM: usize = 16;

fn joined(hash: u64, length: u64) -> [u8; CHECKSUM] {
    let mut sum = [0; CHECKSUM];
    sum[..8].copy_from_slice(&hash.to_le_bytes());
    sum[8..].copy_from_slice(&length.to_le_bytes());
    sum
}

fn checksum(bytes: &[u8]) -> [u8; CHECKSUM] {
    joined(XxHash3_64::oneshot(bytes), bytes.len() as u64)
}

struct Summed<W> {
    inner: W,
    hasher: XxHash3_64,
    length: u64,
}

impl<W: Write> Summed<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            hasher: XxHash3_64::new(),
            length: 0,
        }
    }

    fn finish(mut self) -> io::Result<()> {
        let sum = joined(self.hasher.finish(), self.length);
        self.inner.write_all(&sum)?;
        self.inner.flush()
    }
}

impl<W: Write> Write for Summed<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(bytes)?;
        self.hasher.write(&bytes[..written]);
        self.length += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn intact(stored: &[u8]) -> Option<&[u8]> {
    let (bytes, sum) = stored.split_last_chunk::<CHECKSUM>()?;
    (checksum(bytes) == *sum).then_some(bytes)
}

fn address(settings: &Settings) -> usize {
    std::ptr::from_ref(settings).addr()
}

impl Cache {
    /// Open or create a new cache.
    ///
    /// `package_root` is the path to root of the package that is contained
    /// within this cache and must be canonicalized (to avoid considering `./`
    /// and `../project` being different).
    ///
    /// Finally `settings` is used to ensure we don't open a cache for different
    /// settings. It also defines the directory where to store the cache.
    fn open(package_root: PathBuf, settings: &Settings, surroundings: AllSurroundings) -> Self {
        debug_assert!(package_root.is_absolute(), "package root not canonicalized");

        let key = format!(
            "{}",
            cache_key(&package_root, surroundings[&address(settings)].settings)
        );
        let path = PathBuf::from_iter([&settings.cache_dir, Path::new(OWN_CACHE), Path::new(&key)]);

        let serialized = match fs::read(&path) {
            Ok(serialized) => serialized,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                // No cache exist yet, return an empty cache.
                return Cache::empty(path, package_root, surroundings);
            }
            Err(err) => {
                warn_user!("Failed to open cache file `{}`: {err}", path.display());
                return Cache::empty(path, package_root, surroundings);
            }
        };

        let Some(serialized) = intact(&serialized) else {
            warn_user!("Damaged cache file `{}`", path.display());
            return Cache::empty(path, package_root, surroundings);
        };
        let package = match rkyv::access::<ArchivedPackageCache, rkyv::rancor::Error>(serialized)
            .and_then(rkyv::deserialize::<PackageCache, rkyv::rancor::Error>)
        {
            Ok(package) => package,
            Err(err) => {
                warn_user!("Failed parse cache file `{}`: {err}", path.display());
                return Cache::empty(path, package_root, surroundings);
            }
        };

        // Sanity check.
        if package.package_root != package_root {
            warn_user!(
                "Different package root in cache: expected `{}`, got `{}`",
                package_root.display(),
                package.package_root.display(),
            );
            return Cache::empty(path, package_root, surroundings);
        }
        Cache::new(path, package, surroundings)
    }

    /// Create an empty `Cache`.
    fn empty(path: PathBuf, package_root: PathBuf, surroundings: AllSurroundings) -> Self {
        let package = PackageCache {
            package_root,
            files: FxHashMap::default(),
        };
        Cache::new(path, package, surroundings)
    }

    fn new(path: PathBuf, package: PackageCache, surroundings: AllSurroundings) -> Self {
        Cache {
            path,
            package,
            changes: Mutex::new(Vec::new()),
            last_seen_cache: milliseconds_since_1970(SystemTime::now()),
            surroundings,
        }
    }

    fn forget_linted(&mut self) {
        self.changes
            .get_mut()
            .unwrap()
            .retain(|change| !matches!(change.new_data, ChangeData::Linted(_)));
    }

    pub(crate) fn surroundings(&self, settings: &Settings) -> &Surroundings {
        &self.surroundings[&address(settings)]
    }

    /// Applies the pending changes and persists the cache to disk, if it has been changed.
    fn persist(mut self) -> Result<()> {
        if !self.save() {
            // No changes made, no need to write the same cache file back to
            // disk.
            return Ok(());
        }

        self.package.files.retain(|path, _| path.to_str().is_some());
        if self.package.package_root.to_str().is_none() {
            return Ok(());
        }

        // Write the cache to a temporary file first and then rename it for an "atomic" write.
        // Protects against data loss if the process is killed during the write and races between different ruff
        // processes, resulting in a corrupted cache file. https://github.com/astral-sh/ruff/issues/8147#issuecomment-1943345964
        let folder = self.path.parent().expect("Write path must have a parent");
        let mut temp_file = match tempfile_in(folder) {
            Err(err) if was_cleaned(&err, folder) => return Ok(()),
            created => created.context("Failed to create temporary file")?,
        };

        let writer = IoWriter::new(Summed::new(BufWriter::new(&mut temp_file)));
        rkyv::api::high::to_bytes_in::<_, rkyv::rancor::Error>(&self.package, writer)
            .context("Failed to serialize cache data")?
            .into_inner()
            .finish()
            .context("Failed to write serialized cache to temporary file.")?;

        if let Err(err) = temp_file.persist(&self.path) {
            if was_cleaned(&err.error, folder) {
                return Ok(());
            }
            // On Windows, writing to the cache file can fail if the file is still open (e.g., if
            // the user is running Ruff from multiple processes over the same directory).
            if cfg!(windows) && err.error.kind() == io::ErrorKind::PermissionDenied {
                warn_user!(
                    "Failed to write cache file `{}`: {}",
                    self.path.display(),
                    err.error
                );
            } else {
                return Err(err).with_context(|| {
                    format!(
                        "Failed to rename temporary cache file to {}",
                        self.path.display()
                    )
                });
            }
        }

        Ok(())
    }

    /// Applies the pending changes without storing the cache to disk.
    #[expect(clippy::cast_possible_truncation)]
    fn save(&mut self) -> bool {
        /// Maximum duration for which we keep a file in cache that hasn't been seen.
        const MAX_LAST_SEEN: Duration = Duration::from_hours(720); // 30 days.

        let changes = std::mem::take(self.changes.get_mut().unwrap());
        if changes.is_empty() {
            return false;
        }

        // Remove cached files that we haven't seen in a while.
        let now = self.last_seen_cache;
        self.package.files.retain(|_, file| {
            // SAFETY: this will be truncated to the year ~2554.
            now.saturating_sub(*file.last_seen.get_mut()) <= MAX_LAST_SEEN.as_millis() as u64
        });

        // Apply any changes made and keep track of when we last saw files.
        for change in changes {
            let entry = self
                .package
                .files
                .entry(change.path)
                .and_modify(|existing| {
                    if existing.key != change.new_key {
                        // Reset the data if the key change.
                        existing.data = FileCacheData::default();
                    }

                    existing.key = change.new_key;
                    existing
                        .last_seen
                        .store(self.last_seen_cache, Ordering::Relaxed);
                })
                .or_insert_with(|| FileCache {
                    key: change.new_key,
                    last_seen: AtomicU64::new(self.last_seen_cache),
                    data: FileCacheData::default(),
                });

            change.new_data.apply(&mut entry.data);
        }

        true
    }

    /// Returns the relative path based on `path` and the package root.
    ///
    /// Returns `None` if `path` is not within the package.
    pub(crate) fn relative_path<'a>(&self, path: &'a Path) -> Option<&'a RelativePath> {
        path.strip_prefix(&self.package.package_root).ok()
    }

    /// Get the cached results for a single file at relative `path`. This
    /// uses `key` to determine if the results are still accurate.
    /// (i.e. if the file hasn't been modified since the cached run).
    ///
    /// This returns `None` if `key` differs from the cached key or if the
    /// cache doesn't contain results for the file.
    pub(crate) fn get(&self, path: &RelativePath, key: &FileCacheKey) -> Option<&FileCache> {
        let file = self.package.files.get(path)?;

        let mut hasher = CacheKeyHasher::new();
        key.cache_key(&mut hasher);

        // Make sure the file hasn't changed since the cached run.
        if file.key != hasher.finish() {
            return None;
        }

        file.last_seen.store(self.last_seen_cache, Ordering::SeqCst);

        Some(file)
    }

    pub(crate) fn is_formatted(&self, path: &RelativePath, key: &FileCacheKey) -> bool {
        match self.get(path, key).map(|entry| entry.data.formatted) {
            None | Some(KnownFormatted::No) => false,
            Some(KnownFormatted::ByStamp) => true,
            Some(KnownFormatted::ByContent(written)) => {
                let same = rasp_write::read_disk(self.package.package_root.join(path))
                    .is_ok_and(|bytes| XxHash3_64::oneshot(&bytes) == written);
                if same {
                    self.set_formatted(path.to_path_buf(), key);
                }
                same
            }
        }
    }

    /// Add or update a file cache at `path` relative to the package root.
    fn update(&self, path: RelativePathBuf, key: &FileCacheKey, data: ChangeData) {
        let mut hasher = CacheKeyHasher::new();
        key.cache_key(&mut hasher);

        self.changes.lock().unwrap().push(Change {
            path,
            new_key: hasher.finish(),
            new_data: data,
        });
    }

    pub(crate) fn set_linted(
        &self,
        path: RelativePathBuf,
        key: &FileCacheKey,
        recalled: Option<Recalled>,
    ) {
        let recalled = recalled.filter(|_| key.settled);
        self.update(path, key, ChangeData::Linted(recalled));
    }

    pub(crate) fn set_formatted(&self, path: RelativePathBuf, key: &FileCacheKey) {
        if key.settled {
            self.update(path, key, ChangeData::Formatted(KnownFormatted::ByStamp));
        }
    }

    pub(crate) fn set_written(&self, path: RelativePathBuf, key: &FileCacheKey, text: &[u8]) {
        let known = KnownFormatted::ByContent(XxHash3_64::oneshot(text));
        self.update(path, key, ChangeData::Formatted(known));
    }
}

const INIT_RETRIES: usize = 9;

fn was_cleaned(err: &io::Error, folder: &Path) -> bool {
    err.kind() == io::ErrorKind::NotFound
        || fs::symlink_metadata(folder).is_err_and(|err| err.kind() == io::ErrorKind::NotFound)
}

/// Return a [`NamedTempFile`] in the specified directory.
///
/// Sets the permissions of the temporary file to `0o666`, to match the non-temporary file
/// default. ([`NamedTempFile`] defaults to `0o600`.)
#[cfg(unix)]
fn tempfile_in(path: &Path) -> io::Result<NamedTempFile> {
    use std::os::unix::fs::PermissionsExt;

    tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o666))
        .tempfile_in(path)
}

/// Return a [`NamedTempFile`] in the specified directory.
#[cfg(not(unix))]
fn tempfile_in(path: &Path) -> io::Result<NamedTempFile> {
    tempfile::Builder::new().tempfile_in(path)
}

/// On disk representation of a cache of a package.
#[derive(rkyv::Archive, Debug, rkyv::Deserialize, rkyv::Serialize)]
struct PackageCache {
    /// Path to the root of the package.
    ///
    /// Usually this is a directory, but it can also be a single file in case of
    /// single file "packages", e.g. scripts.
    #[rkyv(with = rkyv::with::AsString)]
    package_root: PathBuf,
    /// Mapping of source file path to it's cached data.
    #[rkyv(with = rkyv::with::MapKV<rkyv::with::AsString, rkyv::with::Identity>)]
    files: FxHashMap<RelativePathBuf, FileCache>,
}

/// On disk representation of the cache per source file.
#[derive(rkyv::Deserialize, rkyv::Serialize, Debug, rkyv::Archive)]
pub(crate) struct FileCache {
    /// Key that determines if the cached item is still valid.
    key: u64,
    /// Timestamp when we last linted this file.
    ///
    /// Represented as the number of milliseconds since Unix epoch. This will
    /// break in 1970 + ~584 years (~2554).
    #[rkyv(with = rkyv::with::AtomicLoad<rkyv::with::Relaxed>)]
    last_seen: AtomicU64,

    data: FileCacheData,
}

impl FileCache {
    pub(crate) fn linted(&self) -> Option<&Recalled> {
        self.data.linted.as_ref()
    }
}

#[derive(Debug, Default, rkyv::Deserialize, rkyv::Serialize, rkyv::Archive)]
struct FileCacheData {
    linted: Option<Recalled>,
    formatted: KnownFormatted,
}

#[derive(Debug, Default, Clone, Copy, rkyv::Deserialize, rkyv::Serialize, rkyv::Archive)]
enum KnownFormatted {
    #[default]
    No,
    ByStamp,
    ByContent(u64),
}

/// Returns a hash key based on the `package_root`, `settings` and the crate
/// version.
fn cache_key(package_root: &Path, settings: u64) -> u64 {
    let mut hasher = CacheKeyHasher::new();
    package_root.cache_key(&mut hasher);
    settings.cache_key(&mut hasher);

    hasher.finish()
}

/// Initialize the cache at the specified `Path`.
fn init(path: &Path) -> Result<()> {
    // Create the cache directories.
    rasp_write::create_folders(&path.join(OWN_CACHE))?;

    // Add the CACHEDIR.TAG.
    cachedir::ensure_tag(path)?;

    // Add the .gitignore.
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.join(".gitignore"))
    {
        Ok(mut file) => file.write_all(b"# Automatically created by ruff.\n*\n")?,
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => (),
        Err(err) => return Err(err.into()),
    }

    Ok(())
}

pub(crate) trait PackageCaches {
    fn get(&self, package_root: &Path) -> Option<&Cache>;

    fn persist(self);
}

impl<T> PackageCaches for Option<T>
where
    T: PackageCaches,
{
    fn get(&self, package_root: &Path) -> Option<&Cache> {
        match self {
            None => None,
            Some(caches) => caches.get(package_root),
        }
    }

    fn persist(self) {
        if let Some(caches) = self {
            caches.persist();
        }
    }
}

pub(crate) struct PackageCacheMap<'a> {
    caches: FxHashMap<&'a Path, Cache>,
    surroundings: AllSurroundings,
}

impl<'a> PackageCacheMap<'a> {
    pub(crate) fn modules(&self) -> Option<BTreeSet<PathBuf>> {
        let known: Option<Vec<_>> = self
            .surroundings
            .values()
            .map(Surroundings::modules)
            .collect();
        Some(known?.into_iter().flatten().collect())
    }

    pub(crate) fn links(&self) -> BTreeSet<PathBuf> {
        let surroundings = self.surroundings.values();
        surroundings.flat_map(Surroundings::links).collect()
    }

    pub(crate) fn init(
        package_roots: &FxHashMap<&'a Path, Option<PackageRoot<'a>>>,
        resolver: &Resolver,
        key: SettingsKey,
        preview: PreviewMode,
    ) -> Self {
        fn init_cache(path: &Path) {
            let mut outcome = init(path);
            for _ in 0..INIT_RETRIES {
                let cleaned = outcome.as_ref().is_err_and(|err| {
                    err.downcast_ref::<io::Error>().is_some_and(|err| {
                        was_cleaned(err, path)
                            || matches!(
                                err.kind(),
                                io::ErrorKind::AlreadyExists | io::ErrorKind::InvalidInput
                            )
                    })
                });
                if !cleaned {
                    break;
                }
                outcome = init(path);
            }
            if let Err(e) = outcome {
                error!("Failed to initialize cache at {}: {e:?}", path.display());
            }
        }

        for settings in resolver.settings() {
            init_cache(&settings.cache_dir);
        }

        let directory = std::env::current_dir().ok();
        let surroundings: AllSurroundings = Arc::new(
            resolver
                .settings()
                .map(|settings| {
                    (
                        address(settings),
                        Surroundings::new(settings, key, preview, directory.as_ref()),
                    )
                })
                .collect(),
        );

        let caches = package_roots
            .iter()
            .map(|(package, package_root)| package_root.map(PackageRoot::path).unwrap_or(package))
            .unique()
            .par_bridge()
            .map(|cache_root| {
                let settings = resolver.resolve(cache_root);
                let cache = Cache::open(
                    cache_root.to_path_buf(),
                    settings,
                    Arc::clone(&surroundings),
                );
                (cache_root, cache)
            })
            .collect();
        Self {
            caches,
            surroundings,
        }
    }
}

impl PackageCaches for PackageCacheMap<'_> {
    fn get(&self, package_root: &Path) -> Option<&Cache> {
        let cache = self.caches.get(package_root);

        if cache.is_none() {
            debug!("No cache found for {}", package_root.display());
        }

        cache
    }

    fn persist(self) {
        rasp_write::pause_at("persisting");
        let is_in_doubt = !self.surroundings.values().all(Surroundings::held);
        self.caches.into_par_iter().for_each(|(_, mut cache)| {
            if is_in_doubt {
                cache.forget_linted();
            }
            if let Err(err) = cache.persist() {
                warn_user_once!("Failed to write the cache: {err:#}");
            }
        });
    }
}

#[derive(Debug)]
struct Change {
    path: PathBuf,
    new_key: u64,
    new_data: ChangeData,
}

#[derive(Debug)]
enum ChangeData {
    Linted(Option<Recalled>),
    Formatted(KnownFormatted),
}

impl ChangeData {
    fn apply(self, data: &mut FileCacheData) {
        match self {
            ChangeData::Linted(recalled) => {
                data.linted = recalled;
            }
            ChangeData::Formatted(known) => {
                data.formatted = known;
            }
        }
    }
}

fn milliseconds_since_1970(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod keys {
    use std::sync::Arc;

    use ruff_workspace::Settings;

    use super::{Cache, FileCacheKey, ScriptCacheMode, Surroundings, address};

    #[test]
    fn a_file_that_holds_another_text_by_now_has_no_key() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.py");
        std::fs::write(&path, "x = 1\n").unwrap();
        let settings = Settings::default();
        let surroundings = Surroundings::new(&settings, |_| 0, settings.linter.preview, None);
        let cache = Cache::empty(
            folder.path().join("cache"),
            folder.path().to_path_buf(),
            Arc::new([(address(&settings), surroundings)].into_iter().collect()),
        );
        let mode = ScriptCacheMode::MetadataDisabled;
        let key = |text: &[u8]| FileCacheKey::of_text(&path, text, mode, &settings, &cache);
        assert!(key(b"x = 1\n").is_some());
        assert!(key(b"x = 2\n").is_none());
    }
}

#[cfg(test)]
mod clock {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::time::{Duration, SystemTime};

    use super::{
        Cache, Change, ChangeData, FileCache, FileCacheData, KnownFormatted,
        milliseconds_since_1970,
    };

    #[test]
    fn a_clock_before_1970_is_read_as_1970() {
        let second = Duration::from_secs(1);
        let start = SystemTime::UNIX_EPOCH;
        assert_eq!(milliseconds_since_1970(start + second), 1000);
        assert_eq!(milliseconds_since_1970(start - second), 0);
    }

    #[test]
    fn a_clock_that_went_back_keeps_what_was_cached() {
        let root = PathBuf::from("/a");
        let mut cache = Cache::empty(root.join("cache"), root, Arc::default());
        let seen_tomorrow = cache.last_seen_cache + 86_400_000;
        let known = FileCache {
            key: 1,
            last_seen: AtomicU64::new(seen_tomorrow),
            data: FileCacheData::default(),
        };
        cache.package.files.insert("old.py".into(), known);
        cache.changes.get_mut().unwrap().push(Change {
            path: "new.py".into(),
            new_key: 2,
            new_data: ChangeData::Formatted(KnownFormatted::No),
        });
        assert!(cache.save());
        assert!(cache.package.files.contains_key(Path::new("old.py")));
    }
}
