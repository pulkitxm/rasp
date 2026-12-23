use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use etcetera::BaseStrategy as _;

const CACHE_HOME: &str = if cfg!(windows) {
    "LOCALAPPDATA"
} else {
    "XDG_CACHE_HOME"
};

struct Found {
    dir: PathBuf,
    known: bool,
}

pub(crate) fn dir() -> Option<&'static Path> {
    found().map(|found| found.dir.as_path())
}

pub(crate) fn places() -> Vec<PathBuf> {
    let usual = etcetera::choose_base_strategy()
        .ok()
        .map(|base| base.cache_dir());
    usual
        .into_iter()
        .chain(named())
        .chain(Some(private_path()).filter(|dir| is_private(dir)))
        .collect()
}

fn named() -> impl Iterator<Item = PathBuf> {
    ["RASP_CACHE_DIR", "RASP_TOOLS_DIR"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|dir| PathBuf::from(dir).join("tool-caches"))
        .filter(|dir| dir.is_absolute())
}

pub(crate) fn give(command: &mut Command) {
    if let Some(Found { dir, known: false }) = found() {
        _ = command.env(CACHE_HOME, dir);
    }
}

fn found() -> Option<&'static Found> {
    static FOUND: OnceLock<Option<Found>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let usual = etcetera::choose_base_strategy()
                .ok()
                .map(|base| base.cache_dir())
                .filter(|dir| writable(dir));
            if let Some(dir) = usual {
                let known = [CACHE_HOME, "HOME"]
                    .iter()
                    .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
                return Some(Found { dir, known });
            }
            named()
                .find(|dir| writable(dir))
                .or_else(private)
                .map(|dir| Found { dir, known: false })
        })
        .as_ref()
}

fn writable(dir: &Path) -> bool {
    std::fs::create_dir_all(dir).is_ok() && tempfile::tempfile_in(dir).is_ok()
}

#[cfg(unix)]
fn private_path() -> PathBuf {
    let user = nix::unistd::geteuid().as_raw();
    std::env::temp_dir().join(format!("rasp-tool-caches-{user}"))
}

#[cfg(unix)]
fn is_private(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;

    let user = nix::unistd::geteuid().as_raw();
    std::fs::symlink_metadata(dir)
        .is_ok_and(|found| found.is_dir() && found.uid() == user && found.mode() & 0o777 == 0o700)
}

#[cfg(unix)]
fn private() -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt as _;

    let dir = private_path();
    drop(std::fs::DirBuilder::new().mode(0o700).create(&dir));
    (is_private(&dir) && writable(&dir)).then_some(dir)
}

#[cfg(not(unix))]
fn private_path() -> PathBuf {
    std::env::temp_dir().join("rasp-tool-caches")
}

#[cfg(not(unix))]
fn is_private(dir: &Path) -> bool {
    dir.is_dir()
}

#[cfg(not(unix))]
fn private() -> Option<PathBuf> {
    Some(private_path()).filter(|dir| writable(dir))
}
