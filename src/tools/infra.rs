use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context as _, Result};

use crate::child::Limits;

static NOTES: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(crate) fn note(text: String) {
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(text);
}

pub(crate) fn take_notes() -> BTreeSet<String> {
    let notes = std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner));
    let shown = notes.iter().map(|note| crate::style::visible(note));
    shown.map(std::borrow::Cow::into_owned).collect()
}

pub(crate) struct Official {
    pub(crate) name: &'static str,
    pub(crate) env: &'static str,
}

impl Official {
    pub(crate) fn find(&self) -> Option<PathBuf> {
        self.named()
            .or_else(|| crate::child::on_path(self.name))
            .map(|path| std::path::absolute(&path).unwrap_or(path))
    }

    fn named(&self) -> Option<PathBuf> {
        std::env::var_os(self.env)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    }

    pub(crate) fn unused(&self, use_of_it: &str) {
        if self.named().is_some() {
            note(format!("{} is set but not used: {use_of_it}", self.env));
        }
    }

    pub(crate) fn run(
        &self,
        binary: &Path,
        args: &[String],
        settings: &[(&str, &Path)],
        dir: &Path,
        limits: Limits,
    ) -> Result<Output> {
        let mut command = Command::new(binary);
        _ = command
            .args(args)
            .envs(settings.iter().copied())
            .current_dir(dir);
        crate::child::output(&mut command, None, limits)
            .with_context(|| format!("cannot run {} for {}", binary.display(), self.name))
    }
}

pub(crate) struct Over {
    pub(crate) path: String,
    pub(crate) reason: String,
}

pub(crate) fn within<T>(
    tool: &'static str,
    limits: Limits,
    work: impl FnOnce() -> T,
) -> Result<T, Over> {
    rasp_infra::limit::within(limits.duration(), work).map_err(|over| Over {
        path: over.path,
        reason: limits.timed_out(Path::new(tool)).to_string(),
    })
}
