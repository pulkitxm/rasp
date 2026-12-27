use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use crate::turns::Turn;
use crate::{
    Found, Manner, Names, Put, deleted, held, join, look, now_in, resolve, stay_in_the_project,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Previewed {
    pub path: PathBuf,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(Default)]
struct Texts {
    before: Vec<u8>,
    after: Vec<u8>,
}

type Changes = BTreeMap<PathBuf, Texts>;

static CHANGES: OnceLock<Mutex<Changes>> = OnceLock::new();

fn lock(changes: &Mutex<Changes>) -> MutexGuard<'_, Changes> {
    changes.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn preview() {
    _ = CHANGES.get_or_init(Mutex::default);
}

pub fn preview_again(changed: Vec<Previewed>) {
    let texts = changed.into_iter().map(|change| {
        let Previewed {
            path,
            before,
            after,
        } = change;
        (path, Texts { before, after })
    });
    lock(CHANGES.get_or_init(Mutex::default)).extend(texts);
}

pub fn previewed_so_far() -> Vec<Previewed> {
    let changes = CHANGES.get().map(lock);
    let changed = |(path, texts): (&PathBuf, &Texts)| Previewed {
        path: path.clone(),
        before: texts.before.clone(),
        after: texts.after.clone(),
    };
    changes
        .iter()
        .flat_map(|all| all.iter())
        .map(changed)
        .collect()
}

pub fn is_previewing() -> bool {
    CHANGES.get().is_some()
}

pub fn previewed() -> Vec<Previewed> {
    let changes = CHANGES
        .get()
        .map(|changes| std::mem::take(&mut *lock(changes)));
    let changed = |(path, texts): (PathBuf, Texts)| {
        let Texts { before, after } = texts;
        (before != after).then_some(Previewed {
            path,
            before,
            after,
        })
    };
    changes.into_iter().flatten().filter_map(changed).collect()
}

pub(crate) fn text(path: &Path) -> Option<Vec<u8>> {
    let changes = CHANGES.get()?;
    let real = std::fs::canonicalize(path).ok()?;
    lock(changes).get(&real).map(|texts| texts.after.clone())
}

pub(crate) fn put(
    path: &Path,
    read: Option<&[u8]>,
    contents: &[u8],
    manner: Manner,
) -> io::Result<Option<Put>> {
    let Some(changes) = CHANGES.get() else {
        return Ok(None);
    };
    if read.is_some() {
        stay_in_the_project(path)?;
    }
    let Some(target) = resolve(path)? else {
        return Err(if read.is_some() {
            deleted()
        } else {
            held::refused()
        });
    };
    let turn = Turn::take(target);
    let Found::Plain(seen, _) = look(turn.path(), read.is_some())? else {
        return Err(held::refused());
    };
    if manner.names == Names::Leave && seen.has_other_names() {
        return Ok(Some(Put::Left));
    }
    let now = text(turn.path()).map_or_else(|| now_in(&turn), Ok)?;
    let new = match read {
        None => contents.to_vec(),
        Some(read) => match join(&turn, now.clone(), read, contents, manner.merges)? {
            Some((_, new)) => {
                turn.saved(read, &now, &new);
                new.into_owned()
            }
            None => return Ok(Some(Put::Done)),
        },
    };
    let mut changes = lock(changes);
    let texts = changes
        .entry(turn.path().to_path_buf())
        .or_insert_with(|| Texts {
            before: now,
            after: Vec::new(),
        });
    texts.after = new;
    drop(changes);
    Ok(Some(Put::Done))
}
