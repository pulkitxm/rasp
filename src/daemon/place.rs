use std::ffi::OsStr;
use std::fs::{File, TryLockError};
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use etcetera::BaseStrategy as _;
use twox_hash::XxHash3_64;

const MAX_SOCKET_PATH: usize = 100;
const NAME_LENGTH: usize = 40;

pub(super) fn build() -> &'static str {
    static BUILD: LazyLock<String> = LazyLock::new(|| {
        let running = if cfg!(target_os = "linux") {
            PathBuf::from("/proc/self/exe")
        } else {
            std::env::current_exe().unwrap_or_default()
        };
        fingerprint(&running)
    });
    &BUILD
}

pub(super) fn installed_build() -> String {
    fingerprint(&std::env::current_exe().unwrap_or_default())
}

fn fingerprint(image: &Path) -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    let image = std::fs::metadata(image).ok().map(|meta| {
        (
            meta.dev(),
            meta.ino(),
            meta.size(),
            meta.mtime(),
            meta.mtime_nsec(),
        )
    });
    let text = format!("{:?}", (env!("CARGO_PKG_VERSION"), exe, image));
    format!("{:016x}", XxHash3_64::oneshot(text.as_bytes()))
}

pub(super) fn top(root: &Path) -> Option<&Path> {
    root.ancestors()
        .find(|dir| dir.join(".git").exists())
        .filter(|dir| std::env::home_dir().is_none_or(|home| home != *dir))
}

#[derive(Debug, Clone)]
pub(super) struct Place {
    pub(super) socket: PathBuf,
    pub(super) lock: PathBuf,
}

fn project(top: &Path) -> String {
    format!(
        "{:016x}-",
        XxHash3_64::oneshot(top.as_os_str().as_encoded_bytes())
    )
}

#[cfg(target_os = "linux")]
fn view() -> Option<impl std::fmt::Debug> {
    const RIGHTS: [&str; 5] = ["Uid:", "Gid:", "Groups:", "CapEff:", "Seccomp:"];
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let mut lines = status.lines();
    if lines.any(|line| line.strip_prefix("NoNewPrivs:").map(str::trim) == Some("1")) {
        return None;
    }
    let rights: Vec<String> = status
        .lines()
        .filter(|line| RIGHTS.iter().any(|name| line.starts_with(name)))
        .map(str::to_owned)
        .collect();
    let spaces = ["mnt", "user"].map(|name| std::fs::read_link(format!("/proc/self/ns/{name}")));
    let [Ok(mounts), Ok(users)] = spaces else {
        return None;
    };
    Some((rights, mounts, users))
}

#[cfg(not(target_os = "linux"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the Linux lookup, which can fail"
)]
fn view() -> Option<impl std::fmt::Debug> {
    Some((nix::unistd::getuid(), nix::unistd::getegid()))
}

impl Place {
    pub(super) fn of(top: &Path) -> Option<Self> {
        let text = format!("{:?}", (view()?, build()));
        let dir = private_dir()?;
        let name = format!(
            "{}{:016x}",
            project(top),
            XxHash3_64::oneshot(text.as_bytes())
        );
        Some(Self {
            socket: dir.join(format!("{name}.sock")),
            lock: dir.join(format!("{name}.lock")),
        })
    }

    pub(super) fn sweep(&self, top: &Path) -> usize {
        let project = project(top);
        let mut alive = 0;
        for lock in entries("lock").filter(|path| *path != self.lock) {
            let Ok(file) = File::options().write(true).open(&lock) else {
                continue;
            };
            match file.try_lock() {
                Ok(()) if same(&lock, &file) => {
                    drop(std::fs::remove_file(lock.with_extension("sock")));
                    drop(std::fs::remove_file(&lock));
                }
                Err(TryLockError::WouldBlock) if belongs(&lock, &project) => alive += 1,
                Ok(()) | Err(_) => {}
            }
        }
        alive
    }

    pub(super) fn every(top: &Path) -> Vec<PathBuf> {
        let project = project(top);
        entries("sock")
            .filter(|path| belongs(path, &project))
            .collect()
    }
}

fn entries(extension: &'static str) -> impl Iterator<Item = PathBuf> {
    private_dir()
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(move |path| path.extension() == Some(OsStr::new(extension)))
}

pub(super) fn same(path: &Path, file: &File) -> bool {
    let named = std::fs::symlink_metadata(path);
    file.metadata().is_ok_and(|held| {
        named.is_ok_and(|named| (named.dev(), named.ino()) == (held.dev(), held.ino()))
    })
}

fn belongs(path: &Path, project: &str) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(project))
}

fn private_dir() -> Option<PathBuf> {
    let user = nix::unistd::geteuid();
    let cached = etcetera::choose_base_strategy()
        .ok()
        .map(|base| base.cache_dir().join("rasp").join("daemon"));
    let shared = tempfile::env::temp_dir().join(format!("rasp-{user}"));
    cached
        .into_iter()
        .chain([shared])
        .filter(|dir| dir.as_os_str().len() + NAME_LENGTH <= MAX_SOCKET_PATH)
        .find(|dir| {
            drop(
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(dir),
            );
            std::fs::symlink_metadata(dir).is_ok_and(|meta| {
                meta.is_dir() && meta.uid() == user.as_raw() && meta.mode().trailing_zeros() >= 6
            })
        })
}
