use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Lang, discover};
use crate::style::plural;

const MOST_NAMED: usize = 5;

#[derive(Debug, Default)]
pub(super) struct Elsewhere {
    pub(super) manifests: Vec<PathBuf>,
    pub(super) walked: Vec<PathBuf>,
    pub(super) looked_at: Vec<(Lang, PathBuf)>,
}

impl Elsewhere {
    pub(super) fn packages(self, base: &Path, langs: &[Lang]) -> Vec<PathBuf> {
        let mut manifests = self.manifests;
        let has_all_of = |lang: Lang| {
            lang == Lang::Python
                && self
                    .looked_at
                    .iter()
                    .any(|(known, place)| *known == lang && base.starts_with(place))
        };
        let open: Vec<Lang> = langs
            .iter()
            .copied()
            .filter(|lang| !has_all_of(*lang))
            .collect();
        if !open.is_empty() && !self.walked.iter().any(|folder| folder == base) {
            manifests.extend(discover::nested_beside(base, &open, self.walked).manifests);
        }
        let (ignored, _) =
            rasp_grep::ignore::gitignore::Gitignore::new(base.join(crate::engine::RASPIGNORE));
        let mut left: BTreeMap<Lang, Vec<PathBuf>> = BTreeMap::new();
        for manifest in manifests {
            let Some(folder) = manifest.parent().filter(|folder| *folder != base) else {
                continue;
            };
            let Some(lang) = lang_of(&manifest).filter(|lang| langs.contains(lang)) else {
                continue;
            };
            let Ok(inside) = folder.strip_prefix(base) else {
                continue;
            };
            let is_known = self.looked_at.iter().any(|(known, place)| {
                *known == lang
                    && (place == folder || lang == Lang::Python && folder.starts_with(place))
            });
            let is_pruned = folder
                .ancestors()
                .take_while(|above| *above != base)
                .any(|above| crate::engine::is_excluded_dir(base, above));
            let is_left = is_known
                || is_pruned
                || crate::keep::is_in_test_data(inside)
                || ignored
                    .matched_path_or_any_parents(inside, true)
                    .is_ignore()
                || lang == Lang::Js && !is_own_project(&manifest);
            if !is_left {
                left.entry(lang).or_default().push(folder.to_path_buf());
            }
        }
        let mut all: Vec<PathBuf> = left.into_values().flat_map(discover::shallowest).collect();
        all.sort();
        all.dedup();
        all
    }
}

#[cfg(feature = "js")]
fn is_own_project(manifest: &Path) -> bool {
    super::js::is_own_project(manifest)
}

#[cfg(not(feature = "js"))]
const fn is_own_project(_: &Path) -> bool {
    false
}

pub(super) fn lang_of(manifest: &Path) -> Option<Lang> {
    match manifest.file_name()?.to_str()? {
        "package.json" => Some(Lang::Js),
        "pyproject.toml" | "setup.py" => Some(Lang::Python),
        "Cargo.toml" => Some(Lang::Rust),
        _ => None,
    }
}

pub(super) fn say(err: &mut dyn Write, packages: &[String]) -> Result<()> {
    let Some(first) = packages.first() else {
        return Ok(());
    };
    let named: Vec<&str> = packages
        .iter()
        .take(MOST_NAMED)
        .map(String::as_str)
        .collect();
    let more = packages.len() - named.len();
    let more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    writeln!(
        err,
        "rasp deadcode: did not look at {} outside the workspace: {}{more}; name the folder to look at it, as in `rasp deadcode {}`",
        plural(packages.len(), "package"),
        named.join(", "),
        crate::hooks::run::quote(first)
    )?;
    Ok(())
}
