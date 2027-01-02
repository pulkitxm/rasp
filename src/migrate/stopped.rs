use std::path::PathBuf;

use anyhow::{Context as _, Result};

use super::Files;

#[cfg_attr(
    not(unix),
    expect(dead_code, reason = "only Unix puts files back when a run is stopped")
)]
struct Changed {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Option<String>,
}

pub(super) struct Unproven;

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
                after: after.clone(),
            })
        });
        guard(changed.collect::<Result<_>>()?);
        Ok(Self)
    }
}

#[cfg(unix)]
fn guard(changed: Vec<Changed>) {
    crate::child::before_stop(Box::new(move |blocked| {
        for file in &changed {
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
fn guard(_: Vec<Changed>) {}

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
        self.before.as_ref().map_or_else(
            || std::fs::remove_file(&self.path),
            |before| rasp_write::put_while_blocked(blocked, &self.path, now.as_deref(), before),
        )
    }

    fn is_ours(&self, now: Option<&[u8]>) -> bool {
        let text = |text: &[u8]| text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text).to_vec();
        now.map(text) == self.after.as_ref().map(|after| text(after.as_bytes()))
    }
}
