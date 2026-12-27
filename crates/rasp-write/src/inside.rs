use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::{parent, whole};

const LINKS: usize = 40;

static FOLLOWED: Mutex<Vec<WayOut>> = Mutex::new(Vec::new());

#[derive(Debug, Clone)]
struct WayOut {
    link: PathBuf,
    target: PathBuf,
}

pub fn note_followed(link: &Path) {
    let Some(out) = std::path::absolute(link)
        .ok()
        .and_then(|link| way_out(&link))
    else {
        return;
    };
    FOLLOWED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(out);
}

pub fn stay_in_the_project(path: &Path) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    let Some(WayOut { link, target }) = way_out(&path).or_else(|| followed_to(&path)) else {
        return Ok(());
    };
    Err(io::Error::other(format!(
        "the link {} leads out of the project to {}, where rasp changes nothing; to change it, run rasp in that folder",
        link.display(),
        target.display()
    )))
}

pub fn refuse_outside(root: &Path, named: &str, setting: &str) -> io::Result<()> {
    let Some(project) = left_by(root, named)? else {
        return Ok(());
    };
    Err(io::Error::other(format!(
        "{setting} = \"{}\" in the config leads out of the project at {}, where rasp writes nothing; name a path in the project, or give this path on the command line",
        named.escape_debug(),
        project.display()
    )))
}

pub fn refuse_to_read_outside(root: &Path, named: &str, setting: &str) -> io::Result<()> {
    let Some(project) = left_by(root, named)? else {
        return Ok(());
    };
    Err(io::Error::other(format!(
        "{setting} = \"{}\" in the config leads out of the project at {}, and rasp does not read it there; put the file in the project",
        named.escape_debug(),
        project.display()
    )))
}

fn left_by(root: &Path, named: &str) -> io::Result<Option<PathBuf>> {
    let root = std::fs::canonicalize(root)?;
    let place = place_of(&root.join(named));
    let project = project_of(&root)
        .filter(|project| root.starts_with(project))
        .unwrap_or(root);
    Ok((!place.starts_with(&project)).then_some(project))
}

fn place_of(path: &Path) -> PathBuf {
    let mut place = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            _ = place.pop();
            continue;
        }
        place.push(part);
        if is_link(&place) {
            place = end_of(&place);
        }
    }
    let real = place.ancestors().find_map(|dir| {
        let real = std::fs::canonicalize(dir).ok()?;
        Some(real.join(place.strip_prefix(dir).ok()?))
    });
    real.unwrap_or(place)
}

fn followed_to(path: &Path) -> Option<WayOut> {
    static NAMED: OnceLock<Vec<WayOut>> = OnceLock::new();
    let named = NAMED.get_or_init(|| {
        std::env::args_os()
            .skip(1)
            .filter_map(|arg| way_out(&std::path::absolute(arg).ok()?))
            .collect()
    });
    let followed = FOLLOWED.lock().unwrap_or_else(PoisonError::into_inner);
    if named.is_empty() && followed.is_empty() {
        return None;
    }
    let path = settled(path);
    let mut outs = named.iter().chain(followed.iter());
    outs.find(|out| path.starts_with(&out.target)).cloned()
}

fn settled(path: &Path) -> PathBuf {
    let found = path
        .ancestors()
        .find_map(|above| Some((above, std::fs::canonicalize(above).ok()?)));
    let Some((above, mut real)) = found else {
        return path.to_path_buf();
    };
    if let Ok(below) = path.strip_prefix(above) {
        real.extend(below);
    }
    real
}

fn way_out(path: &Path) -> Option<WayOut> {
    if std::fs::canonicalize(path).is_ok_and(|real| real == path) {
        return None;
    }
    let mut real = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            _ = real.pop();
            continue;
        }
        real.push(part);
        if !is_link(&real) {
            continue;
        }
        let target = end_of(&real);
        let project = project_of(parent(&real));
        if project.is_some_and(|project| !target.starts_with(project)) {
            return Some(WayOut { link: real, target });
        }
        real = target;
    }
    None
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|found| found.is_symlink())
}

fn end_of(link: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(link) {
        return real;
    }
    let mut end = link.to_path_buf();
    for _ in 0..LINKS {
        let Ok(next) = std::fs::read_link(&end) else {
            break;
        };
        end = whole(&parent(&end).join(next));
    }
    settled(&end)
}

fn project_of(folder: &Path) -> Option<PathBuf> {
    let folder = std::fs::canonicalize(folder).ok()?;
    let repository = folder.ancestors().find(|dir| dir.join(".git").exists());
    if let Some(repository) = repository {
        let above = repository.ancestors().skip(1);
        let owner = owner_of(repository).and_then(|settings| {
            above
                .into_iter()
                .find(|dir| settings.starts_with(dir.join(".git")))
        });
        return Some(owner.unwrap_or(repository).to_path_buf());
    }
    let named = std::env::args_os().skip(1).filter_map(|arg| {
        let path = std::fs::canonicalize(PathBuf::from(arg)).ok()?;
        if path.is_dir() {
            return Some(path);
        }
        path.parent().map(Path::to_path_buf)
    });
    std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .into_iter()
        .chain(named)
        .filter(|dir| folder.starts_with(dir))
        .min_by_key(|dir| dir.components().count())
}

fn owner_of(repository: &Path) -> Option<PathBuf> {
    let file = repository.join(".git");
    if !file.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let settings = text.strip_prefix("gitdir:")?.trim();
    std::fs::canonicalize(repository.join(settings)).ok()
}
