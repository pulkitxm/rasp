use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context as _, Result};

use super::Files;

#[cfg_attr(
    not(unix),
    expect(dead_code, reason = "only Unix puts files back when a run is stopped")
)]
struct Changed {
    path: PathBuf,
    before: Option<Vec<u8>>,
    target: Option<PathBuf>,
    after: Vec<Option<String>>,
}

type Shared = Arc<Mutex<Vec<Changed>>>;

fn held(changed: &Shared) -> MutexGuard<'_, Vec<Changed>> {
    changed.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) struct Unproven {
    #[cfg_attr(
        not(feature = "js"),
        expect(dead_code, reason = "only the move from Biome writes a file twice")
    )]
    changed: Shared,
}

impl Unproven {
    pub(super) fn of(files: &Files) -> Result<Self> {
        let changed = files.changed.iter().map(|(path, after)| {
            let before = match rasp_write::read_disk(path) {
                Ok(text) => Some(text),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    return Err(error).with_context(|| format!("cannot read {}", path.display()));
                }
            };
            Ok(Changed {
                path: path.clone(),
                before,
                target: std::fs::read_link(path).ok(),
                after: vec![after.clone()],
            })
        });
        let changed = Arc::new(Mutex::new(changed.collect::<Result<_>>()?));
        guard(Arc::clone(&changed));
        Ok(Self { changed })
    }

    #[cfg(feature = "js")]
    pub(super) fn will_be(&self, path: &Path, text: &str) {
        for file in held(&self.changed)
            .iter_mut()
            .filter(|file| file.path == *path)
        {
            file.after.push(Some(text.to_owned()));
        }
    }
}

#[cfg(unix)]
fn guard(changed: Shared) {
    crate::child::before_stop(Box::new(move |blocked| {
        for file in held(&changed).iter() {
            if let Err(error) = file.put_back(blocked) {
                crate::write::say_at_the_end(&format!(
                    "rasp: stopped before the move was proven, and {} could not be put back: {error}\n",
                    file.path.display()
                ));
            }
        }
    }));
}

#[cfg(not(unix))]
fn guard(_: Shared) {}

#[cfg(unix)]
impl Drop for Unproven {
    fn drop(&mut self) {
        crate::child::finish(|| {}, None);
    }
}

#[cfg(unix)]
impl Changed {
    fn put_back(&self, blocked: &crate::child::Blocked) -> std::io::Result<()> {
        let now = match rasp_write::read_disk(&self.path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        if now == self.before {
            return Ok(());
        }
        if !self.is_ours(now.as_deref()) {
            return Err(rasp_write::changed());
        }
        if let (Some(target), None) = (&self.target, &now) {
            return super::link(target, &self.path);
        }
        self.before.as_ref().map_or_else(
            || std::fs::remove_file(&self.path),
            |before| rasp_write::put_while_blocked(blocked, &self.path, now.as_deref(), before),
        )
    }

    fn is_ours(&self, now: Option<&[u8]>) -> bool {
        let now = now.map(|now| super::plain(&String::from_utf8_lossy(now)));
        self.after
            .iter()
            .any(|after| now == after.as_deref().map(super::plain))
    }
}
