use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use super::{Alias, Sources, every_file};
use crate::cache::{Mark, mark};
use crate::workspaces::detect;

const SCRIPTS: [&str; 12] = [
    "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "vue", "svelte", "astro", "mdx",
];

const LONGEST: usize = 200;

const SETTLED: Duration = Duration::from_millis(20);

#[derive(Debug, Default)]
pub(super) struct Names {
    files: Vec<(PathBuf, Mark)>,
    scripts: BTreeSet<String>,
    go: BTreeSet<String>,
    modules: BTreeSet<String>,
}

fn end_of(path: &Path) -> &str {
    path.extension().and_then(OsStr::to_str).unwrap_or_default()
}

fn after_quotes(text: &[u8], found: &mut BTreeSet<String>) {
    for at in memchr::memchr3_iter(b'"', b'\'', b'`', text) {
        let rest = text.get(at + 1..).unwrap_or_default();
        let name = rest
            .iter()
            .take(LONGEST)
            .take_while(|byte| !matches!(byte, b'"' | b'\'' | b'`') && !byte.is_ascii_whitespace())
            .count();
        let name = String::from_utf8_lossy(rest.get(..name).unwrap_or_default());
        if !name.is_empty() && !name.starts_with([',', ';', ')', ']', '}', ':', '>', '.']) {
            _ = found.insert(name.into_owned());
        }
    }
}

fn starts_one(names: &BTreeSet<String>, start: &str) -> bool {
    let from = (Bound::Included(start), Bound::Unbounded);
    names
        .range::<str, _>(from)
        .next()
        .is_some_and(|name| name.starts_with(start))
}

impl Names {
    pub(super) fn of(folder: &Path, before: Option<Arc<Self>>) -> (Arc<Self>, bool) {
        let since = SystemTime::now().checked_sub(SETTLED);
        let files: Vec<(PathBuf, Mark)> = every_file(folder, &BTreeSet::new())
            .into_iter()
            .filter(|path| {
                let end = end_of(path);
                SCRIPTS.contains(&end) || end == "go" || end == "mod"
            })
            .filter(|path| path.is_file())
            .map(|path| {
                let mark = mark(&path);
                (path, mark)
            })
            .collect();
        if let Some(before) = before.filter(|before| before.files == files) {
            return (before, false);
        }
        let may_be_kept = since.is_some_and(|since| {
            let mut times = files.iter().map(|(_, mark)| mark.modified());
            times.all(|time| time.is_some_and(|time| time < since))
        });
        let mut found = Self::default();
        for (path, _) in &files {
            let Ok(text) = rasp_write::read(path) else {
                continue;
            };
            match end_of(path) {
                "mod" => {
                    let text = String::from_utf8_lossy(&text);
                    found
                        .modules
                        .extend(detect::go_directives(&text, "require"));
                }
                "go" => after_quotes(&text, &mut found.go),
                _ => after_quotes(&text, &mut found.scripts),
            }
        }
        found.files = files;
        (Arc::new(found), may_be_kept)
    }

    pub(super) fn after<'a>(&'a self, start: &'a str) -> impl Iterator<Item = &'a str> {
        let names = self.scripts.range(start.to_owned()..);
        names.map_while(move |name| name.strip_prefix(start))
    }

    pub(super) fn has(&self, alias: &Alias) -> bool {
        let needle = alias.needle.as_str();
        match alias.sources {
            Sources::Scripts => starts_one(&self.scripts, needle),
            Sources::Go => {
                self.modules.contains(needle)
                    || self.go.contains(needle)
                    || starts_one(&self.go, &format!("{needle}/"))
            }
        }
    }
}
