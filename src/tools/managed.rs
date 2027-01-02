use std::collections::BTreeMap;
use std::fs::File;
use std::io::{ErrorKind, Seek as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use etcetera::BaseStrategy as _;

use super::install;
use crate::process_tree::ProcessTree;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Archive {
    Raw,
    TarGz,
    Zip,
    ZipTree(&'static [&'static str]),
    ZipSpans(&'static [(u64, u64)], &'static [&'static str]),
}

impl Archive {
    const fn folders(&self) -> &'static [&'static str] {
        match self {
            Self::ZipTree(folders) | Self::ZipSpans(_, folders) => folders,
            Self::Raw | Self::TarGz | Self::Zip => &[],
        }
    }
}

#[derive(Debug)]
pub(crate) struct Asset {
    pub(crate) target: &'static str,
    pub(crate) url: &'static str,
    pub(crate) sha256: &'static str,
    pub(crate) archive: Archive,
    pub(crate) member: &'static str,
}

#[derive(Debug)]
pub(crate) struct NotInstalled {
    pub(crate) tool: &'static str,
    pub(crate) version: &'static str,
}

impl std::fmt::Display for NotInstalled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} could not be installed", self.tool, self.version)
    }
}

const TOOLS_DIR_HINT: &str = "set RASP_TOOLS_DIR to a writable directory";

#[derive(Debug)]
pub(crate) struct Tool {
    pub(crate) name: &'static str,
    pub(crate) version: &'static str,
    pub(crate) env: &'static str,
    pub(crate) assets: &'static [Asset],
}

pub(crate) fn target() -> String {
    static LIBC: OnceLock<&str> = OnceLock::new();
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    if os == "linux" {
        let libc = LIBC.get_or_init(|| libc(Path::new("/"), arch));
        return format!("linux-{libc}-{arch}");
    }
    format!("{os}-{arch}")
}

fn loaders(root: &Path, arch: &str) -> [PathBuf; 2] {
    [
        root.join(format!("lib64/ld-linux-{}.so.2", arch.replace('_', "-"))),
        root.join(format!("lib/ld-linux-{arch}.so.1")),
    ]
}

fn libc(root: &Path, arch: &str) -> &'static str {
    let glibc = loaders(root, arch)
        .iter()
        .any(|loader| is_glibc_loader(loader));
    if glibc { "gnu" } else { "musl" }
}

fn glibc_library(path: &Path) -> Option<PathBuf> {
    let path = std::fs::canonicalize(path).ok()?;
    let name = path.to_string_lossy();
    (!name.contains("musl") && !name.contains("compat")).then_some(path)
}

fn is_glibc_loader(loader: &Path) -> bool {
    glibc_library(loader).is_some_and(|loader| {
        loader.to_string_lossy().contains("nix-ld") || beside_loader(&loader).is_some()
    })
}

fn beside_loader(loader: &Path) -> Option<PathBuf> {
    let folder = loader.parent().unwrap_or(loader);
    [folder.to_path_buf(), folder.with_file_name("lib64")]
        .iter()
        .find_map(|folder| glibc_library(&folder.join("libc.so.6")))
}

fn has_glibc(version: &'static str) -> bool {
    static FOUND: Mutex<BTreeMap<&str, bool>> = Mutex::new(BTreeMap::new());
    *FOUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(version)
        .or_insert_with(|| has_glibc_in(Path::new("/"), std::env::consts::ARCH, version))
}

fn has_glibc_in(root: &Path, arch: &str, version: &str) -> bool {
    loaders(root, arch)
        .iter()
        .filter_map(|loader| beside_loader(&glibc_library(loader)?))
        .find_map(|library| std::fs::read(library).ok())
        .is_none_or(|library| {
            memchr::memmem::find(&library, format!("GLIBC_{version}\0").as_bytes()).is_some()
        })
}

fn chosen_dir() -> Option<std::ffi::OsString> {
    std::env::var_os("RASP_TOOLS_DIR").filter(|dir| !dir.is_empty())
}

fn tools_dir() -> Result<PathBuf> {
    if let Some(dir) = chosen_dir() {
        return Ok(std::path::absolute(dir)?);
    }
    let base = etcetera::choose_base_strategy()
        .with_context(|| format!("cannot find the user cache directory; {TOOLS_DIR_HINT}"))?;
    Ok(base.cache_dir().join("rasp").join("tools"))
}

fn executable(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

fn writable(home: PathBuf) -> Result<PathBuf> {
    std::fs::create_dir_all(&home)
        .and_then(|()| tempfile::tempfile_in(&home).map(drop))
        .with_context(|| format!("cannot write to {}; {TOOLS_DIR_HINT}", home.display()))?;
    if !runs_programs(&home) {
        bail!(
            "{} is on a file system that runs no programs; set RASP_TOOLS_DIR to another directory",
            home.display()
        );
    }
    Ok(home)
}

#[cfg(target_os = "linux")]
fn runs_programs(path: &Path) -> bool {
    use nix::sys::statvfs::{FsFlags, statvfs};
    !statvfs(path).is_ok_and(|system| system.flags().contains(FsFlags::ST_NOEXEC))
}

#[cfg(not(target_os = "linux"))]
const fn runs_programs(_: &Path) -> bool {
    true
}

fn spare(create: bool) -> Option<PathBuf> {
    if chosen_dir().is_some() {
        return None;
    }
    install::spare_dir(create)
}

pub(super) fn spare_cache() -> Option<&'static Path> {
    static SPARE: OnceLock<Option<PathBuf>> = OnceLock::new();
    SPARE
        .get_or_init(|| {
            let cache = etcetera::choose_base_strategy().map(|base| base.cache_dir());
            let usable = cache.is_ok_and(|cache| {
                std::fs::create_dir_all(&cache)
                    .and_then(|()| tempfile::tempfile_in(&cache))
                    .is_ok()
            });
            if usable {
                return None;
            }
            let folder = install::spare_dir(true)?.join("cache");
            std::fs::create_dir_all(&folder).ok()?;
            Some(folder)
        })
        .as_deref()
}

fn homes() -> impl Iterator<Item = PathBuf> {
    tools_dir()
        .ok()
        .into_iter()
        .chain(std::iter::once_with(|| spare(false)).flatten())
}

type Failed = Option<(Instant, String)>;

fn installing(tool: &'static str) -> Arc<Mutex<Failed>> {
    static INSTALLING: Mutex<BTreeMap<&str, Arc<Mutex<Failed>>>> = Mutex::new(BTreeMap::new());
    let mut installing = INSTALLING.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(installing.entry(tool).or_default())
}

fn client() -> &'static install::Client {
    static CLIENT: OnceLock<install::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        install::Client::new(
            crate::schema::fetch::download_agent(&crate::schema::fetch::DOWNLOAD),
            &crate::schema::fetch::DOWNLOAD,
        )
    })
}

fn mirrored(url: &str, mirror: Option<&str>) -> Result<String> {
    let mirror = mirror.map(|mirror| mirror.trim().trim_end_matches('/'));
    match (mirror, url.split_once("://")) {
        (Some(mirror), Some((_, rest))) if !mirror.is_empty() => {
            if !mirror.starts_with("https://") && !mirror.starts_with("http://") {
                bail!(
                    "RASP_TOOLS_MIRROR is `{mirror}`, but it must start with https:// or http://"
                );
            }
            Ok(format!("{mirror}/{rest}"))
        }
        _ => Ok(url.to_owned()),
    }
}

pub(crate) fn prefetch(tools: impl IntoIterator<Item = &'static Tool>) {
    if crate::variables::is_offline() {
        return;
    }
    for tool in tools {
        if tool.native() && !tool.is_installed() {
            drop(std::thread::Builder::new().spawn(|| drop(tool.binary())));
        }
    }
}

impl Tool {
    fn path_in(&self, home: &Path) -> PathBuf {
        let dir = home.join(self.directory());
        self.tree_asset().map_or_else(
            || dir.join(executable(self.name)),
            |asset| dir.join(asset.member),
        )
    }

    pub(crate) fn is_installed(&self) -> bool {
        crate::variables::given(self.env).is_some() || self.installed().is_some()
    }

    fn installed(&self) -> Option<PathBuf> {
        homes()
            .map(|home| self.path_in(&home))
            .find(|path| path.is_file() && runs_programs(path))
    }

    pub(crate) fn installed_path(&self) -> Result<PathBuf> {
        match self.installed() {
            Some(path) => Ok(path),
            None => Ok(self.path_in(&tools_dir()?)),
        }
    }

    fn directory(&self) -> String {
        let musl = self.asset().is_ok_and(|asset| {
            asset.url.contains("-linux-musl") || asset.url.contains("musllinux")
        });
        let part = self
            .tree_asset()
            .is_some_and(|asset| matches!(asset.archive, Archive::ZipSpans(..)));
        let build = match (musl, part) {
            (true, _) => "-musl",
            (false, true) => "-part",
            (false, false) => "",
        };
        format!("{}-{}{build}", self.name, self.version)
    }

    pub(crate) fn native(&self) -> bool {
        crate::variables::given(self.env).is_some() || self.asset().is_ok()
    }

    fn tree_asset(&self) -> Option<&'static Asset> {
        self.asset()
            .ok()
            .filter(|asset| !asset.archive.folders().is_empty())
    }

    fn asset(&self) -> Result<&'static Asset> {
        let target = target();
        let any_libc = target.replace("-gnu-", "-").replace("-musl-", "-");
        let recent = |needed: &'static str| {
            let (before, rest) = needed.split_once("-gnu")?;
            let (version, arch) = rest.split_once('-')?;
            (format!("{before}-gnu-{arch}") == target).then(|| has_glibc(version))
        };
        self.assets
            .iter()
            .find(|asset| {
                asset.target == target
                    || asset.target == any_libc
                    || recent(asset.target) == Some(true)
            })
            .or_else(|| {
                let emulated = target == "windows-aarch64";
                let mut assets = self.assets.iter();
                assets.find(|asset| emulated && asset.target == "windows-x86_64")
            })
            .with_context(|| {
                format!(
                    "{} {} has no official build for {target}; set {} to a local binary",
                    self.name, self.version, self.env
                )
            })
    }

    pub(crate) fn binary(&self) -> Result<PathBuf> {
        if let Some(path) = crate::variables::path(self.env) {
            return Ok(path);
        }
        if let Some(path) = self.installed() {
            return Ok(path);
        }
        let not_installed = || NotInstalled {
            tool: self.name,
            version: self.version,
        };
        self.starts_on(Path::new("/")).with_context(not_installed)?;
        let installing = installing(self.env);
        let mut failed = installing.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(path) = self.installed() {
            return Ok(path);
        }
        if let Some((_, reason)) = failed
            .as_ref()
            .filter(|(since, _)| since.elapsed() < FAILED_FOR)
        {
            return Err(anyhow!(reason.clone())).with_context(not_installed);
        }
        let installed = self.install();
        if let Err(error) = &installed {
            *failed = Some((Instant::now(), format!("{error:#}")));
        }
        drop(failed);
        installed.with_context(not_installed)
    }

    pub(super) fn without_loader(&self, binary: &Path, error: anyhow::Error) -> anyhow::Error {
        let cannot_start = error.chain().any(|cause| {
            cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.to_string() == CANNOT_START)
        });
        if !cfg!(target_os = "linux")
            || !cannot_start
            || crate::variables::given(self.env).is_some()
        {
            return error;
        }
        let Some(loader) = interpreter(binary).filter(|loader| !Path::new(loader).exists()) else {
            return error;
        };
        error.context(self.lacks(&loader)).context(NotInstalled {
            tool: self.name,
            version: self.version,
        })
    }

    fn lacks(&self, needed: &str) -> String {
        format!(
            "this system does not have {needed}, which {} needs; install it or set {} to a build for this system",
            self.name, self.env
        )
    }

    pub(super) fn started(&self, output: Output) -> Result<Output> {
        const NEVER_STARTED: i32 = 127;
        if !cfg!(target_os = "linux")
            || output.status.code() != Some(NEVER_STARTED)
            || std::env::var_os(self.env).is_some()
        {
            return Ok(output);
        }
        unmet(&String::from_utf8_lossy(&output.stderr))
            .map(|needed| self.lacks(needed))
            .map_or(Ok(output), |lacks| {
                Err(anyhow!(lacks).context(NotInstalled {
                    tool: self.name,
                    version: self.version,
                }))
            })
    }

    pub(crate) fn why_missing(&self, error: &anyhow::Error) -> String {
        let reason = format!("{error:#}");
        let Ok(asset) = self.asset() else {
            return reason;
        };
        let host = asset.url.split('/').nth(2).unwrap_or(asset.url);
        reason.replace(asset.url, host)
    }

    fn starts_on(&self, root: &Path) -> Result<()> {
        let needs_glibc = ["linux-gnu", "manylinux"]
            .iter()
            .any(|build| self.asset().is_ok_and(|asset| asset.url.contains(build)));
        if needs_glibc && libc(root, std::env::consts::ARCH) != "gnu" {
            bail!(
                "it has no build that runs without glibc, which this system does not have; set {} to a local binary",
                self.env
            );
        }
        Ok(())
    }

    fn install(&self) -> Result<PathBuf> {
        if crate::variables::is_offline() {
            bail!(
                "{} {} is not installed and RASP_OFFLINE is set",
                self.name,
                self.version
            );
        }
        let asset = self.asset()?;
        let home = tools_dir().and_then(writable);
        let homeless = home.is_err();
        let error = match home.and_then(|home| self.install_in(&home, asset)) {
            Ok(path) => return Ok(path),
            Err(error) => error,
        };
        let spare = (homeless || install::has_no_room(&error))
            .then(|| spare(true).and_then(|spare| writable(spare).ok()))
            .flatten();
        let Some(spare) = spare else {
            return Err(error);
        };
        install::say_once(&format!("{error:#}; tools go to {}", spare.display()));
        self.install_in(&spare, asset)
    }

    fn install_in(&self, home: &Path, asset: &Asset) -> Result<PathBuf> {
        let path = self.path_in(home);
        let what = format!("{} {}", self.name, self.version);
        let directory = self.directory();
        let lock = home.join(format!(".{directory}.lock"));
        let part = home.join(format!(".{directory}.part"));
        let hold = install::hold(&lock, &part, &what, PATIENCE)?;
        if path.is_file() {
            return Ok(path);
        }
        let own = if hold.is_alone() {
            install::remove_leftovers(home, Duration::from_hours(24));
            None
        } else {
            Some(install::private_folder(home)?)
        };
        let part = own
            .as_ref()
            .map_or(home, tempfile::TempDir::path)
            .join(format!(".{directory}.part"));
        let url = mirrored(
            asset.url,
            std::env::var("RASP_TOOLS_MIRROR").ok().as_deref(),
        )?;
        let spans = match asset.archive {
            Archive::ZipSpans(spans, _) => spans,
            _ => &[],
        };
        let source = install::Source {
            what: &what,
            url: &url,
            sha256: asset.sha256,
            spans,
        };
        let installed = client()
            .fetch(&source, &part)
            .and_then(|download| place(download, &path, asset))
            .with_context(|| format!("cannot install {what} in {}", home.display()));
        let blocks = part.with_extension("blocks");
        let full = installed.as_ref().err().is_some_and(install::has_no_room);
        if full || !hold.is_alone() {
            drop(std::fs::remove_file(&blocks));
        }
        if !blocks.is_file() {
            drop(std::fs::remove_file(&part));
        }
        if let Some(error) = installed.as_ref().err().filter(|_| !full) {
            hold.fail(&format!("{error:#}"));
        }
        drop(hold);
        if path.is_file() {
            return Ok(path);
        }
        installed.map(|()| path)
    }
}

fn interpreter(binary: &Path) -> Option<String> {
    let bytes = rasp_write::read(binary).ok()?;
    let number = |at: usize, length: usize| {
        let bytes = bytes.get(at..at.checked_add(length)?)?;
        bytes.iter().rev().try_fold(0_usize, |number, byte| {
            number.checked_mul(256)?.checked_add(usize::from(*byte))
        })
    };
    let found = if let Some(line) = bytes.strip_prefix(b"#!") {
        line.split(|byte| *byte == b'\n')
            .next()?
            .split(|byte| *byte == b' ')
            .find(|word| !word.is_empty())?
    } else {
        let table = number(32, 8).filter(|_| bytes.starts_with(b"\x7fELF\x02\x01"))?;
        let entry = (0..number(56, 2)?)
            .filter_map(|index| table.checked_add(index * 56))
            .find(|entry| number(*entry, 4) == Some(3))?;
        let start = number(entry.checked_add(8)?, 8)?;
        let length = number(entry.checked_add(32)?, 8)?.checked_sub(1)?;
        bytes.get(start..start.checked_add(length)?)?
    };
    Some(String::from_utf8_lossy(found).into_owned())
}

fn unmet(stderr: &str) -> Option<&str> {
    [
        ("error while loading shared libraries: ", ':'),
        ("Error loading shared library ", ':'),
        (": version `", '\''),
    ]
    .iter()
    .find_map(|(before, after)| Some(stderr.split_once(before)?.1.split_once(*after)?.0))
}

const FAILED_FOR: Duration = Duration::from_mins(1);

const PATIENCE: Duration = Duration::from_mins(1);

fn place(download: install::Download, path: &Path, asset: &Asset) -> Result<()> {
    let part = download.path();
    let staging = &download.folder.path().join("tool");
    let mut file = download.file;
    std::fs::create_dir_all(staging)?;
    let name = path.file_name().context("the tool path has no file name")?;
    let binary = staging.join(name);
    match asset.archive {
        Archive::Raw => {
            drop(file);
            rename(&part, &binary)?;
        }
        Archive::TarGz => {
            let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
            let mut entry = archive
                .entries()?
                .find(|entry| {
                    entry.as_ref().map_or(true, |entry| {
                        entry
                            .path()
                            .is_ok_and(|path| path.to_string_lossy() == asset.member)
                    })
                })
                .with_context(|| format!("{} is missing from {}", asset.member, asset.url))??;
            _ = std::io::copy(&mut entry, &mut File::create(&binary)?)?;
        }
        Archive::Zip => {
            let mut archive = zip::ZipArchive::new(file)?;
            let mut entry = archive
                .by_name(asset.member)
                .with_context(|| format!("{} is missing from {}", asset.member, asset.url))?;
            _ = std::io::copy(&mut entry, &mut File::create(&binary)?)?;
        }
        Archive::ZipSpans(_, folders) => {
            file.rewind()?;
            while let Some(mut entry) = next_entry(&mut file)? {
                if !folders.is_empty() {
                    unpack(&mut entry, folders, staging)?;
                } else if entry.name().is_ok_and(|name| name == asset.member) {
                    _ = std::io::copy(&mut entry, &mut File::create(&binary)?)?;
                }
            }
        }
        Archive::ZipTree(folders) => {
            let mut archive = zip::ZipArchive::new(file)?;
            for index in 0..archive.len() {
                unpack(&mut archive.by_index(index)?, folders, staging)?;
            }
        }
    }
    let dir = path
        .ancestors()
        .nth(if asset.archive.folders().is_empty() {
            1
        } else {
            Path::new(asset.member).components().count()
        })
        .context("the tool path has no folder")?;
    let program = staging.join(path.strip_prefix(dir)?);
    if !program.is_file() {
        bail!("{} is missing from {}", asset.member, asset.url);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
    }
    let moved = std::fs::rename(staging, dir);
    if moved.is_ok() || path.is_file() {
        return Ok(());
    }
    drop(std::fs::remove_dir_all(dir));
    rename(staging, dir)?;
    Ok(())
}

pub(super) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let first_wait = Duration::from_millis(20);
    retry_when(first_wait, is_held, || std::fs::rename(from, to))
}

fn is_held(error: &std::io::Error) -> bool {
    error.kind() == ErrorKind::PermissionDenied || rasp_write::may_pass(error).is_some()
}

fn next_entry(file: &mut File) -> Result<Option<zip::read::ZipFile<'_, File>>> {
    if file.stream_position()? == file.metadata()?.len() {
        return Ok(None);
    }
    Ok(zip::read::read_zipfile_from_stream(file)?)
}

fn unpack<R: std::io::Read>(
    entry: &mut zip::read::ZipFile<'_, R>,
    folders: &[&str],
    staging: &Path,
) -> Result<()> {
    let Some(relative) = entry.enclosed_name() else {
        return Ok(());
    };
    let name = relative.to_string_lossy().replace('\\', "/");
    if entry.is_dir() || !folders.iter().any(|prefix| name.starts_with(prefix)) {
        return Ok(());
    }
    let target = staging.join(&relative);
    if let Some(folder) = target.parent() {
        std::fs::create_dir_all(folder)?;
    }
    _ = std::io::copy(entry, &mut File::create(&target)?)
        .with_context(|| format!("cannot write {}", target.display()))?;
    #[cfg(unix)]
    if entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0) {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

const BUSY_RETRIES: u32 = 6;
const CANNOT_START: &str = "it cannot start here, because it was built for another system or the program in its first line is missing";

pub(crate) fn spawn_now(command: &mut Command) -> std::io::Result<ProcessTree> {
    let spawned = retry(
        Duration::from_millis(10),
        ErrorKind::ExecutableFileBusy,
        || ProcessTree::spawn(command),
    );
    spawned.map_err(|error| {
        let there = Path::new(command.get_program()).is_file()
            && command.get_current_dir().is_none_or(Path::is_dir);
        if error.kind() == ErrorKind::NotFound && there {
            return std::io::Error::other(CANNOT_START);
        }
        match command.get_current_dir().filter(|dir| is_too_deep(dir)) {
            Some(_) => std::io::Error::other(format!("{TOO_DEEP} ({error})")),
            None => error,
        }
    })
}

const TOO_DEEP: &str = "Windows starts no program in a folder whose path is longer than 258 characters, so move the project to a shorter path";

fn is_too_deep(folder: &Path) -> bool {
    const LONGEST: usize = 258;
    cfg!(windows) && folder.to_string_lossy().encode_utf16().count() > LONGEST
}

fn retry<T>(
    first_wait: Duration,
    reason: ErrorKind,
    attempt: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    retry_when(first_wait, |error| error.kind() == reason, attempt)
}

fn retry_when<T>(
    first_wait: Duration,
    may_pass: impl Fn(&std::io::Error) -> bool,
    mut attempt: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut wait = first_wait;
    for _ in 0..BUSY_RETRIES {
        match attempt() {
            Err(error) if may_pass(&error) => {
                std::thread::sleep(wait);
                wait = wait.saturating_mul(2);
            }
            result => return result,
        }
    }
    attempt()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{Error, ErrorKind, Write as _};
    use std::time::Duration;

    #[cfg(unix)]
    use super::libc;
    use super::{
        Archive, Asset, BUSY_RETRIES, Tool, has_glibc_in, mirrored, place, retry, target, unmet,
    };

    fn counted<T>(
        attempts: &Cell<u32>,
        outcome: impl Fn(u32) -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        retry(Duration::ZERO, ErrorKind::ExecutableFileBusy, || {
            attempts.set(attempts.get() + 1);
            outcome(attempts.get())
        })
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    fn a_build_for_glibc_needs_the_loader_of_glibc() {
        let system = tempfile::tempdir().unwrap();
        let build = |url| Asset {
            target: target().leak(),
            url,
            sha256: "",
            archive: Archive::Raw,
            member: "",
        };
        let tool = |url| Tool {
            name: "mago",
            version: "1.0",
            env: "RASP_MAGO",
            assets: Box::leak(Box::new([build(url)])),
        };
        let glibc = tool("https://example.com/mago-unknown-linux-gnu.tar.gz");
        assert_eq!(
            glibc.starts_on(system.path()).unwrap_err().to_string(),
            "it has no build that runs without glibc, which this system does not have; set RASP_MAGO to a local binary"
        );
        tool("https://example.com/buf-Linux")
            .starts_on(system.path())
            .unwrap();
        for loader in ["lib64/ld-linux-x86-64.so.2", "lib/ld-linux-aarch64.so.1"] {
            let loader = system.path().join(loader);
            std::fs::create_dir_all(loader.parent().unwrap()).unwrap();
            std::fs::write(loader.with_file_name("libc.so.6"), "").unwrap();
            std::fs::write(loader, "").unwrap();
        }
        glibc.starts_on(system.path()).unwrap();
        for (library, is_recent) in [
            ("GLIBC_2.17\0GLIBC_2.31\0", false),
            ("GLIBC_2.17\0GLIBC_2.34\0GLIBC_2.39\0", true),
        ] {
            for folder in ["lib64", "lib"] {
                std::fs::write(system.path().join(folder).join("libc.so.6"), library).unwrap();
            }
            assert_eq!(
                has_glibc_in(system.path(), std::env::consts::ARCH, "2.34"),
                is_recent
            );
        }
    }

    #[test]
    fn a_loader_names_what_the_system_lacks() {
        for (said, needed) in [
            (
                "/t/clang-tidy: error while loading shared libraries: libstdc++.so.6: cannot open shared object file: No such file or directory",
                Some("libstdc++.so.6"),
            ),
            (
                "Error loading shared library libz.so.1: No such file or directory (needed by /t/clang-tidy)",
                Some("libz.so.1"),
            ),
            (
                "/t/java: /lib64/libc.so.6: version `GLIBC_2.34' not found (required by /t/java)",
                Some("GLIBC_2.34"),
            ),
            ("sh: line 1: make: command not found", None),
        ] {
            assert_eq!(unmet(said), needed);
        }
    }

    #[test]
    fn parts_of_a_zip_are_unpacked_like_the_whole() {
        const FOLDERS: &[&str] = &["tool/bin/", "tool/lib/"];
        let mut whole = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in ["tool/bin/run", "tool/other/big", "tool/lib/a", "../out"] {
            whole
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            whole.write_all(name.repeat(50).as_bytes()).unwrap();
        }
        let whole = whole.finish().unwrap().into_inner();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&whole)).unwrap();
        let mut parts = Vec::new();
        for name in ["tool/bin/run", "tool/lib/a"] {
            let entry = archive.by_name(name).unwrap();
            let start = usize::try_from(entry.header_start()).unwrap();
            let end = entry.data_start().unwrap() + entry.compressed_size();
            parts.extend_from_slice(&whole[start..usize::try_from(end).unwrap()]);
        }
        let mut trees = Vec::new();
        for (bytes, archive) in [
            (&whole, Archive::ZipTree(FOLDERS)),
            (&parts, Archive::ZipSpans(&[], FOLDERS)),
        ] {
            let home = tempfile::tempdir().unwrap();
            let folder = super::install::private_folder(home.path()).unwrap();
            let part = folder.path().join("download");
            std::fs::write(&part, bytes).unwrap();
            let asset = Asset {
                target: "any",
                url: "https://example.com/tool.zip",
                sha256: "",
                archive,
                member: "tool/bin/run",
            };
            place(
                super::install::Download {
                    file: std::fs::File::open(&part).unwrap(),
                    folder,
                },
                &home.path().join("tool-1.0/tool/bin/run"),
                &asset,
            )
            .unwrap();
            let read = |rel: &str| std::fs::read(home.path().join("tool-1.0").join(rel)).unwrap();
            assert!(!home.path().join("tool-1.0/tool/other").exists());
            trees.push((read("tool/bin/run"), read("tool/lib/a")));
        }
        assert_eq!(trees[0], trees[1]);
        assert_eq!(trees[0].1, "tool/lib/a".repeat(50).as_bytes());
    }

    #[test]
    fn a_mirror_takes_the_host_and_path_of_the_official_download() {
        let url = "https://github.com/a/b.zip";
        let from = |mirror| mirrored(url, mirror).map_err(|error| error.to_string());
        assert_eq!(from(None).as_deref(), Ok(url));
        assert_eq!(from(Some(" ")).as_deref(), Ok(url));
        assert_eq!(
            from(Some("https://m.example.com/t/ ")).as_deref(),
            Ok("https://m.example.com/t/github.com/a/b.zip")
        );
        assert!(
            from(Some("m.example.com"))
                .unwrap_err()
                .contains("RASP_TOOLS_MIRROR")
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_libc_is_read_from_the_installed_loaders() {
        let x86 = "usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2";
        let debian = [x86, "usr/lib/x86_64-linux-gnu/libc.so.6"];
        let to_debian = ("lib64/ld-linux-x86-64.so.2", x86);
        let musl = "lib/ld-musl-x86_64.so.1";
        let alpine = ("lib/libc.musl-x86_64.so.1", musl);
        for (system, arch, files, links, expected) in [
            ("Debian", "x86_64", &debian[..], &[to_debian][..], "gnu"),
            (
                "Debian with a link for musl programs",
                "x86_64",
                &[debian[0], debian[1], musl],
                &[to_debian, alpine],
                "gnu",
            ),
            (
                "Fedora",
                "x86_64",
                &["lib64/ld-linux-x86-64.so.2", "lib64/libc.so.6"],
                &[],
                "gnu",
            ),
            (
                "Debian on arm64",
                "aarch64",
                &[
                    "usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1",
                    "usr/lib/aarch64-linux-gnu/libc.so.6",
                ],
                &[(
                    "lib/ld-linux-aarch64.so.1",
                    "usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1",
                )],
                "gnu",
            ),
            (
                "Fedora on arm64",
                "aarch64",
                &["usr/lib/ld-linux-aarch64.so.1", "usr/lib64/libc.so.6"],
                &[("lib/ld-linux-aarch64.so.1", "usr/lib/ld-linux-aarch64.so.1")],
                "gnu",
            ),
            ("Alpine", "x86_64", &[musl], &[alpine], "musl"),
            (
                "Alpine with gcompat",
                "x86_64",
                &[musl, "lib/ld-linux-x86-64.so.2"],
                &[
                    alpine,
                    ("lib64/ld-linux-x86-64.so.2", "lib/ld-linux-x86-64.so.2"),
                ],
                "musl",
            ),
            (
                "Alpine with the old libc6-compat",
                "x86_64",
                &[musl],
                &[
                    alpine,
                    ("lib64/ld-linux-x86-64.so.2", musl),
                    ("lib/libc.so.6", musl),
                ],
                "musl",
            ),
            (
                "Alpine with a foreign glibc package",
                "x86_64",
                &[
                    musl,
                    "usr/glibc-compat/lib/ld-linux-x86-64.so.2",
                    "usr/glibc-compat/lib/libc.so.6",
                ],
                &[
                    alpine,
                    (
                        "lib64/ld-linux-x86-64.so.2",
                        "usr/glibc-compat/lib/ld-linux-x86-64.so.2",
                    ),
                ],
                "musl",
            ),
            (
                "NixOS with the loader that only prints an error",
                "x86_64",
                &["nix/store/stub-ld/libexec/stub-ld"],
                &[(
                    "lib64/ld-linux-x86-64.so.2",
                    "nix/store/stub-ld/libexec/stub-ld",
                )],
                "musl",
            ),
            (
                "NixOS with nix-ld",
                "x86_64",
                &["nix/store/nix-ld-2.0.4/libexec/nix-ld"],
                &[(
                    "lib64/ld-linux-x86-64.so.2",
                    "nix/store/nix-ld-2.0.4/libexec/nix-ld",
                )],
                "gnu",
            ),
            ("an image with no loader", "x86_64", &[], &[], "musl"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let at = |file: &str| {
                let path = root.path().join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                path
            };
            for file in files {
                std::fs::write(at(file), "").unwrap();
            }
            for (link, target) in links {
                std::os::unix::fs::symlink(root.path().join(target), at(link)).unwrap();
            }
            assert_eq!(libc(root.path(), arch), expected, "{system}");
        }
    }

    #[test]
    fn a_busy_executable_is_spawned_again_until_it_runs() {
        let attempts = Cell::new(0);
        let result = counted(&attempts, |attempt| {
            if attempt < 3 {
                Err(Error::from(ErrorKind::ExecutableFileBusy))
            } else {
                Ok(attempt)
            }
        });
        assert_eq!(result.ok(), Some(3), "the third attempt runs the tool");
    }

    #[cfg(windows)]
    #[test]
    fn a_tool_that_a_scanner_looks_at_is_moved_once_it_is_let_go() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("new"), folder.path().join("tool"));
        std::fs::write(&from, "tool").unwrap();
        let mut look = std::fs::File::options();
        let scanner = look.read(true).share_mode(1).open(&from).unwrap();
        let refused = std::fs::rename(&from, &to).unwrap_err();
        assert!(super::is_held(&refused), "{refused:?}");
        std::thread::scope(|scope| {
            let moved = scope.spawn(|| super::rename(&from, &to));
            std::thread::sleep(Duration::from_millis(50));
            drop(scanner);
            moved.join().unwrap().unwrap();
        });
        assert_eq!(std::fs::read(&to).unwrap(), b"tool");
    }

    #[test]
    fn an_executable_that_stays_busy_fails_after_the_last_retry() {
        let attempts = Cell::new(0);
        let result = counted(&attempts, |_| {
            Err::<(), _>(Error::from(ErrorKind::ExecutableFileBusy))
        });
        assert_eq!(
            result.err().map(|error| error.kind()),
            Some(ErrorKind::ExecutableFileBusy),
            "the busy error is reported"
        );
        assert_eq!(attempts.get(), BUSY_RETRIES + 1, "every retry was used");
    }

    #[test]
    fn other_spawn_errors_are_not_retried() {
        let attempts = Cell::new(0);
        let result = counted(&attempts, |_| {
            Err::<(), _>(Error::from(ErrorKind::NotFound))
        });
        assert_eq!(
            result.err().map(|error| error.kind()),
            Some(ErrorKind::NotFound),
            "the error is reported as it is"
        );
        assert_eq!(attempts.get(), 1, "a missing tool is tried once");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_tool_still_open_for_writing_runs_once_the_writer_closes_it() {
        use std::os::unix::fs::PermissionsExt as _;
        use std::process::Command;

        use crate::process_tree::ProcessTree;

        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("tool");
        std::fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let writer = std::fs::OpenOptions::new().write(true).open(&tool).unwrap();
        assert_eq!(
            Command::new(&tool).status().err().map(|error| error.kind()),
            Some(ErrorKind::ExecutableFileBusy),
            "a plain spawn fails while the file is open for writing"
        );
        let mut writer = Some(writer);
        let mut attempts = 0;
        let first_wait = Duration::from_millis(10);
        let mut child = retry(first_wait, ErrorKind::ExecutableFileBusy, || {
            attempts += 1;
            if attempts == 3 {
                drop(writer.take());
            }
            ProcessTree::spawn(&mut Command::new(&tool))
        })
        .unwrap();
        assert!(attempts >= 3, "{attempts} attempts");
        assert!(
            child.wait().unwrap().success(),
            "the retried spawn ran the tool"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_tool_that_stays_open_for_writing_is_waited_for_then_reported() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("tool");
        std::fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let writer = std::fs::OpenOptions::new().write(true).open(&tool).unwrap();
        let started = std::time::Instant::now();
        let spawned = super::spawn_now(&mut std::process::Command::new(&tool));
        assert_eq!(
            spawned.err().map(|error| error.kind()),
            Some(ErrorKind::ExecutableFileBusy)
        );
        assert!(started.elapsed() >= Duration::from_millis(630));
        drop(writer);
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_that_is_too_deep_for_windows_is_named_as_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let mut deep = dir.path().canonicalize().unwrap();
        for _ in 0..4 {
            deep.push("a".repeat(80));
        }
        std::fs::create_dir_all(&deep).unwrap();
        let mut command = std::process::Command::new("cmd");
        let error = super::spawn_now(command.args(["/c", "ver"]).current_dir(&deep)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("move the project to a shorter path"),
            "{error}"
        );
    }
}
