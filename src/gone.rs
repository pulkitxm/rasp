use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::selection;

const CARGO: &str = "Cargo.toml";
const GO: &str = "go.mod";

enum Part {
    Crate,
    Workspace,
    Module,
}

fn part_of(path: &Path, is_gone: bool) -> Option<Part> {
    Some(match path.file_name()?.to_str()? {
        CARGO | "Cargo.lock" => Part::Workspace,
        "go.sum" => Part::Module,
        GO if is_gone => Part::Module,
        _ => match path.extension()?.to_str()? {
            "rs" if is_gone => Part::Crate,
            "go" | "s" | "S" => Part::Module,
            _ => return None,
        },
    })
}

fn nearest(top: &Path, path: &Path, name: &str) -> Option<PathBuf> {
    let folders = path.ancestors().skip(1);
    let mut files = folders
        .take_while(|folder| folder.starts_with(top))
        .map(|folder| folder.join(name));
    files.find(|file| file.is_file())
}

fn is_a_workspace(manifest: &Path) -> bool {
    let text = rasp_write::own_text(manifest).unwrap_or_default();
    toml::from_str::<toml::Table>(&text).is_ok_and(|table| table.contains_key("workspace"))
}

struct Kept<'a> {
    top: &'a Path,
    files: Vec<PathBuf>,
}

impl Kept<'_> {
    fn below(&self, above: &Path, name: &str) -> Vec<PathBuf> {
        let folder = above.parent().unwrap_or(above);
        let files = self.files.iter();
        let named = files.filter(|file| file.file_name() == Some(OsStr::new(name)));
        named
            .filter(|file| file.starts_with(folder) && file.is_file())
            .cloned()
            .collect()
    }

    fn source_of(&self, manifest: &Path) -> Option<PathBuf> {
        let folder = manifest.parent()?;
        let roots = ["src/lib.rs", "src/main.rs"].map(|name| folder.join(name));
        let first = || {
            let sources = self.files.iter().filter(|file| {
                file.extension() == Some(OsStr::new("rs")) && file.starts_with(folder)
            });
            let mut own = sources.filter(|file| {
                nearest(self.top, file, CARGO).is_some_and(|nearest| nearest == manifest)
            });
            own.find(|file| file.is_file()).cloned()
        };
        roots.into_iter().find(|root| root.is_file()).or_else(first)
    }
}

pub(crate) fn files_beside(
    top: &Path,
    (staged, base): (bool, Option<&str>),
    checked: &[PathBuf],
) -> Result<BTreeSet<PathBuf>> {
    let gone = selection::deleted(top, staged, base)?.into_iter();
    let mut touched: Vec<(PathBuf, bool)> = gone.map(|path| (path, true)).collect();
    if staged {
        touched.extend(
            selection::staged(top)?
                .into_iter()
                .map(|path| (path, false)),
        );
    }
    if let Some(base) = base {
        let changed = selection::changed(top, base)?.into_iter();
        touched.extend(changed.map(|path| (path, false)));
    }
    touched.retain(|(path, is_gone)| part_of(path, *is_gone).is_some());
    if touched.is_empty() {
        return Ok(BTreeSet::new());
    }
    let kept = Kept {
        top,
        files: selection::kept(top)?,
    };
    let manifests_of = |name: &str, end: &str| -> BTreeSet<PathBuf> {
        let files = checked.iter();
        let sources = files.filter(|file| file.extension() == Some(OsStr::new(end)));
        sources
            .filter_map(|file| nearest(top, file, name))
            .collect()
    };
    let (crates, modules) = (manifests_of(CARGO, "rs"), manifests_of(GO, "go"));
    let mut found = BTreeSet::new();
    for (path, is_gone) in touched {
        let part = part_of(&path, is_gone);
        if matches!(part, Some(Part::Module)) {
            let module = nearest(top, &path, GO);
            let workspace = nearest(top, &path, "go.work");
            let others = workspace.map(|workspace| kept.below(&workspace, GO));
            let all = module.into_iter().chain(others.into_iter().flatten());
            found.extend(all.filter(|module| !modules.contains(module)));
            continue;
        }
        let Some(manifest) = nearest(top, &path, CARGO) else {
            continue;
        };
        let manifests = if matches!(part, Some(Part::Workspace)) && is_a_workspace(&manifest) {
            kept.below(&manifest, CARGO)
        } else {
            vec![manifest]
        };
        let others = manifests.iter();
        let others = others.filter(|manifest| !crates.contains(*manifest));
        found.extend(others.filter_map(|manifest| kept.source_of(manifest)));
    }
    Ok(found)
}
