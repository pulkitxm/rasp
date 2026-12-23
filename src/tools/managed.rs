use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use etcetera::BaseStrategy as _;
use sha2::{Digest as _, Sha256};

use crate::output::hex;
use crate::process_tree::ProcessTree;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Archive {
    Raw,
    TarGz,
    Zip,
    ZipTree(&'static [&'static str]),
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

fn libc(root: &Path, arch: &str) -> &'static str {
    let glibc = [
        format!("lib64/ld-linux-{}.so.2", arch.replace('_', "-")),
        format!("lib/ld-linux-{arch}.so.1"),
    ]
    .iter()
    .any(|loader| is_glibc_loader(&root.join(loader)));
    if glibc { "gnu" } else { "musl" }
}

fn is_glibc_loader(loader: &Path) -> bool {
    let library = |path: &Path| {
        let path = std::fs::canonicalize(path).ok()?;
        let name = path.to_string_lossy();
        (!name.contains("musl") && !name.contains("compat")).then_some(path)
    };
    library(loader).is_some_and(|loader| {
        if loader.to_string_lossy().contains("nix-ld") {
            return true;
        }
        let folder = loader.parent().unwrap_or(&loader);
        [folder.to_path_buf(), folder.with_file_name("lib64")]
            .iter()
            .any(|folder| library(&folder.join("libc.so.6")).is_some())
    })
}

fn tools_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("RASP_TOOLS_DIR") {
        return Ok(PathBuf::from(dir));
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

impl Tool {
    pub(crate) fn installed_path(&self) -> Result<PathBuf> {
        let dir = tools_dir()?.join(self.directory());
        if let Some(asset) = self.tree_asset() {
            return Ok(dir.join(asset.member));
        }
        Ok(dir.join(executable(self.name)))
    }

    fn directory(&self) -> String {
        let musl = self.asset().is_ok_and(|asset| {
            asset.url.contains("-linux-musl") || asset.url.contains("musllinux")
        });
        let build = if musl { "-musl" } else { "" };
        format!("{}-{}{build}", self.name, self.version)
    }

    pub(crate) fn native(&self) -> bool {
        std::env::var_os(self.env).is_some() || self.asset().is_ok()
    }

    fn tree_asset(&self) -> Option<&'static Asset> {
        self.asset()
            .ok()
            .filter(|asset| matches!(asset.archive, Archive::ZipTree(_)))
    }

    fn asset(&self) -> Result<&'static Asset> {
        let target = target();
        let any_libc = target.replace("-gnu-", "-").replace("-musl-", "-");
        self.assets
            .iter()
            .find(|asset| asset.target == target || asset.target == any_libc)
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
        static INSTALL: Mutex<()> = Mutex::new(());
        if let Some(path) = std::env::var_os(self.env) {
            return Ok(PathBuf::from(path));
        }
        let not_installed = || NotInstalled {
            tool: self.name,
            version: self.version,
        };
        let path = self.installed_path().with_context(not_installed)?;
        if path.is_file() {
            return Ok(path);
        }
        let guard = INSTALL.lock().unwrap_or_else(PoisonError::into_inner);
        if !path.is_file() {
            self.install(&path).with_context(not_installed)?;
        }
        drop(guard);
        Ok(path)
    }

    fn install(&self, path: &Path) -> Result<()> {
        if std::env::var_os("RASP_OFFLINE").is_some() {
            bail!(
                "{} {} is not installed and RASP_OFFLINE is set",
                self.name,
                self.version
            );
        }
        let asset = self.asset()?;
        let root = tools_dir()?;
        std::fs::create_dir_all(&root)
            .and_then(|()| tempfile::tempfile_in(&root).map(drop))
            .with_context(|| format!("cannot write to {}; {TOOLS_DIR_HINT}", root.display()))?;
        let bytes = download(&format!("{} {}", self.name, self.version), asset.url)?;
        let digest = hex(&Sha256::digest(&bytes));
        if digest != asset.sha256 {
            bail!(
                "checksum mismatch for {}: expected {}, got {digest}",
                asset.url,
                asset.sha256
            );
        }
        if let Archive::ZipTree(keep) = asset.archive {
            return self.install_tree(&bytes, keep, path, asset);
        }
        let binary = extract(&bytes, asset)?;
        let dir = path.parent().context("tool path has no parent")?;
        std::fs::create_dir_all(dir)
            .with_context(|| format!("cannot create {}; {TOOLS_DIR_HINT}", dir.display()))?;
        let staging = dir.join(format!(".{}.{}.tmp", self.name, std::process::id()));
        std::fs::write(&staging, binary)
            .with_context(|| format!("cannot write {}; {TOOLS_DIR_HINT}", staging.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755))?;
        }
        let installed = std::fs::hard_link(&staging, path).or_else(|error| {
            if path.is_file() {
                Ok(())
            } else {
                std::fs::rename(&staging, path).map_err(|_| error)
            }
        });
        drop(std::fs::remove_file(&staging));
        installed.with_context(|| format!("cannot install {}", path.display()))
    }
}

impl Tool {
    fn install_tree(&self, bytes: &[u8], keep: &[&str], path: &Path, asset: &Asset) -> Result<()> {
        let dir = tools_dir()?.join(self.directory());
        let parent = dir.parent().context("tool directory has no parent")?;
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}; {TOOLS_DIR_HINT}", parent.display()))?;
        let staging = parent.join(format!(".{}.{}.tmp", self.name, std::process::id()));
        drop(std::fs::remove_dir_all(&staging));
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let Some(relative) = entry.enclosed_name() else {
                continue;
            };
            let name = relative.to_string_lossy().replace('\\', "/");
            if entry.is_dir() || !keep.iter().any(|prefix| name.starts_with(prefix)) {
                continue;
            }
            let target = staging.join(&relative);
            if let Some(folder) = target.parent() {
                std::fs::create_dir_all(folder)?;
            }
            let mut out = Vec::new();
            _ = entry.read_to_end(&mut out)?;
            std::fs::write(&target, out)
                .with_context(|| format!("cannot write {}", target.display()))?;
            #[cfg(unix)]
            if name == asset.member || entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0) {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        if !staging.join(asset.member).is_file() {
            drop(std::fs::remove_dir_all(&staging));
            bail!("{} is missing from {}", asset.member, asset.url);
        }
        let installed = std::fs::rename(&staging, &dir);
        drop(std::fs::remove_dir_all(&staging));
        if path.is_file() {
            return Ok(());
        }
        installed.with_context(|| format!("cannot install {}", dir.display()))
    }
}

fn download(what: &str, url: &str) -> Result<Vec<u8>> {
    crate::schema::fetch::download(what, url, 512 * 1024 * 1024)
}

fn extract(bytes: &[u8], asset: &Asset) -> Result<Vec<u8>> {
    match asset.archive {
        Archive::Raw => Ok(bytes.to_vec()),
        Archive::TarGz => {
            let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
            for entry in archive.entries()? {
                let mut entry = entry?;
                if entry.path()?.to_string_lossy() == asset.member {
                    let mut out = Vec::new();
                    _ = entry.read_to_end(&mut out)?;
                    return Ok(out);
                }
            }
            bail!("{} is missing from {}", asset.member, asset.url)
        }
        Archive::Zip => {
            let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
            let mut file = archive
                .by_name(asset.member)
                .with_context(|| format!("{} is missing from {}", asset.member, asset.url))?;
            let mut out = Vec::new();
            _ = file.read_to_end(&mut out)?;
            Ok(out)
        }
        Archive::ZipTree(_) => bail!("{} unpacks as a tree", asset.url),
    }
}

const BUSY_RETRIES: u32 = 6;

pub(crate) fn spawn(command: &mut Command) -> std::io::Result<ProcessTree> {
    retry_while_busy(Duration::from_millis(10), || ProcessTree::spawn(command))
}

fn retry_while_busy<T>(
    first_wait: Duration,
    mut attempt: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut wait = first_wait;
    for _ in 0..BUSY_RETRIES {
        match attempt() {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy => {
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
    use std::io::{Error, ErrorKind};
    use std::time::Duration;

    #[cfg(unix)]
    use super::libc;
    use super::{BUSY_RETRIES, retry_while_busy};

    fn counted<T>(
        attempts: &Cell<u32>,
        outcome: impl Fn(u32) -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        retry_while_busy(Duration::ZERO, || {
            attempts.set(attempts.get() + 1);
            outcome(attempts.get())
        })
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
        let closer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            drop(writer);
        });
        let mut child = super::spawn(&mut Command::new(&tool)).unwrap();
        assert!(
            child.wait().unwrap().success(),
            "the retried spawn ran the tool"
        );
        closer.join().unwrap();
    }
}
