use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use anyhow::Result;
use rayon::prelude::*;

use super::cache::{self, Content, LOCKS};
use super::scene::{Look, changed, looks};
use super::{Hashed, Read};
use crate::cache::{Mark, mark};

const IGNORES: &str = ".gitignore";

fn beside(wanted: &Hashed, content: &Content) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = content
        .folders
        .iter()
        .map(|(folder, _)| wanted.dir.join(folder).join(IGNORES))
        .collect();
    for above in wanted.dir.ancestors() {
        let git = above.join(".git");
        paths.push(above.join(IGNORES));
        if git.exists() {
            paths.push(git.join("info/exclude"));
            break;
        }
        paths.push(git);
    }
    let named = wanted.inputs.iter().filter(|input| !input.starts_with('!'));
    paths.extend(named.map(|input| wanted.dir.join(cache::plain(input))));
    for file in &content.files {
        let path = wanted.dir.join(file);
        let locks = LOCKS
            .iter()
            .filter(|(manifest, _)| path.file_name().is_some_and(|name| name == *manifest))
            .flat_map(|(_, locks)| *locks)
            .filter(|lock| lock.contains('/'));
        paths.extend(locks.map(|lock| path.with_file_name(lock)));
    }
    paths
}

fn read(wanted: &Hashed) -> Result<Content> {
    cache::hash_inputs(&wanted.dir, &wanted.inputs, &wanted.outputs)
}

#[derive(Debug)]
struct Kept {
    content: Arc<Content>,
    folders: Vec<(PathBuf, Mark)>,
    files: Vec<(PathBuf, Look)>,
}

impl Kept {
    fn new(wanted: &Hashed, content: &Arc<Content>, since: SystemTime) -> Option<Self> {
        if cfg!(not(unix)) || !content.apart.is_empty() {
            return None;
        }
        let at = |name: &String| wanted.dir.join(name);
        let is_older = |mark: &Mark| mark.is_from_before(since);
        let folders = content.folders.iter();
        let folders: Vec<_> = folders.map(|(name, mark)| (at(name), *mark)).collect();
        let files = content.files.iter().map(at);
        let mut files: Vec<_> = files.zip(content.looks.iter().copied()).collect();
        let is_known = |(mark, behind): &Look| is_older(mark) && behind.iter().all(is_older);
        if !folders.iter().all(|(_, mark)| is_older(mark))
            || !files.iter().all(|(_, look)| is_known(look))
        {
            return None;
        }
        let beside = looks(beside(wanted, content));
        let is_settled = |(path, look): &(PathBuf, Look)| is_known(look) || !path.exists();
        if !beside.iter().all(is_settled) {
            return None;
        }
        files.extend(beside);
        Some(Self {
            content: Arc::clone(content),
            folders,
            files,
        })
    }

    fn is_as_before(&self) -> bool {
        self.folders
            .iter()
            .all(|(path, before)| mark(path) == *before)
            && changed(&self.files).is_none()
    }
}

#[derive(Debug)]
struct Package {
    round: usize,
    content: Arc<Content>,
    kept: Option<Arc<Kept>>,
}

impl Package {
    fn now(wanted: &Hashed, known: Option<&Self>, round: usize) -> Result<Self> {
        let kept = known.and_then(|known| known.kept.as_ref());
        if let Some(kept) = kept.filter(|kept| kept.is_as_before()) {
            return Ok(Self {
                round,
                content: Arc::clone(&kept.content),
                kept: Some(Arc::clone(kept)),
            });
        }
        let since = SystemTime::now();
        let content = Arc::new(read(wanted)?);
        Ok(Self {
            round,
            kept: Kept::new(wanted, &content, since).map(Arc::new),
            content,
        })
    }
}

#[derive(Debug, Default)]
pub(super) struct Hashes {
    fresh: HashMap<Arc<Hashed>, Arc<Content>>,
    packages: HashMap<Arc<Hashed>, Package>,
    upstream: HashMap<usize, Arc<[Arc<Hashed>]>>,
    round: usize,
}

impl Hashes {
    pub(super) fn is_empty(&self) -> bool {
        self.fresh.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.fresh.clear();
        self.round += 1;
    }

    pub(super) fn fresh(&self, wanted: &Hashed) -> Option<&Arc<Content>> {
        self.fresh.get(wanted)
    }

    pub(super) fn get(&self, wanted: &Hashed) -> Option<&Arc<Content>> {
        self.fresh(wanted).or_else(|| {
            let known = self.packages.get(wanted)?;
            (known.round == self.round).then_some(&known.content)
        })
    }

    pub(super) fn insert(&mut self, wanted: Hashed, content: Arc<Content>) {
        drop(self.fresh.insert(Arc::new(wanted), content));
    }

    pub(super) fn of(&mut self, wanted: Hashed) -> Result<Arc<Content>> {
        if let Some(known) = self.fresh(&wanted) {
            return Ok(Arc::clone(known));
        }
        let content = Arc::new(read(&wanted)?);
        self.insert(wanted, Arc::clone(&content));
        Ok(content)
    }

    pub(super) fn upstream(
        &mut self,
        index: usize,
        of: impl FnOnce() -> Vec<Hashed>,
    ) -> Result<Vec<Read>> {
        let named = || of().into_iter().map(Arc::new).collect();
        let wanted = Arc::clone(self.upstream.entry(index).or_insert_with(named));
        let unchecked = wanted.iter().filter(|wanted| self.get(wanted).is_none());
        let unchecked: Vec<&Arc<Hashed>> = unchecked.collect();
        let check = |wanted: &Arc<Hashed>| -> Result<(Arc<Hashed>, Package)> {
            let package = Package::now(wanted, self.packages.get(wanted), self.round)?;
            Ok((Arc::clone(wanted), package))
        };
        let checked: Result<Vec<_>> = if rasp_write::has_workers() {
            unchecked.into_par_iter().map(check).collect()
        } else {
            unchecked.into_iter().map(check).collect()
        };
        self.packages.extend(checked?);
        let contents = wanted.iter().filter_map(|wanted| {
            let content = self.get(wanted)?;
            Some((Arc::clone(wanted), Arc::clone(content)))
        });
        Ok(contents.collect())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use super::super::Hashed;
    use super::{Content, Hashes, cache};

    fn write(top: &Path, name: &str, text: &str) {
        fs::create_dir_all(top.join(name).parent().unwrap()).unwrap();
        fs::write(top.join(name), text).unwrap();
    }

    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            (".git/HEAD", "ref: refs/heads/main\n"),
            (".git/info/exclude", "*.log\n"),
            (".gitignore", "made\nnode_modules\n"),
            ("ui/package.json", "{}"),
            ("ui/src/a.js", "let a = 1;\n"),
            ("old.js", "let a = 0;\n"),
            ("ui/src/b.log", "b\n"),
            ("ui/src/made/c.js", "let c = 1;\n"),
            ("ui/node_modules/x/index.js", "x\n"),
            ("ui/made/api.json", "{}"),
        ] {
            write(dir.path(), name, text);
        }
        std::thread::sleep(Duration::from_millis(100));
        dir
    }

    fn wanted(top: &Path, inputs: &[&str]) -> Hashed {
        Hashed {
            dir: top.join("ui"),
            inputs: inputs.iter().map(|input| (*input).to_owned()).collect(),
            outputs: Vec::new(),
        }
    }

    type Change = (&'static str, fn(&Path));

    fn next(hashes: &mut Hashes, wanted: &Hashed) -> Arc<Content> {
        hashes.clear();
        let mut found = hashes.upstream(0, || vec![wanted.clone()]).unwrap();
        found.pop().unwrap().1
    }

    fn real(wanted: &Hashed) -> String {
        cache::hash_inputs(&wanted.dir, &wanted.inputs, &wanted.outputs)
            .unwrap()
            .hash
    }

    #[cfg(unix)]
    #[test]
    fn a_package_without_a_change_is_read_once() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**", "made/api.json"]);
        let mut hashes = Hashes::default();
        let first = next(&mut hashes, &wanted);
        assert!(Arc::ptr_eq(&first, &next(&mut hashes, &wanted)));
        write(dir.path(), "docs/a.md", "a\n");
        assert!(Arc::ptr_eq(&first, &next(&mut hashes, &wanted)));
    }

    #[test]
    fn a_package_is_read_again_after_every_kind_of_change() {
        let changes: [Change; 12] = [
            ("same size", |top| write(top, "ui/src/a.js", "let a = 2;\n")),
            ("new", |top| write(top, "ui/src/d.js", "d\n")),
            ("new folder", |top| write(top, "ui/lib/d.js", "d\n")),
            ("gone", |top| {
                fs::remove_file(top.join("ui/src/a.js")).unwrap();
            }),
            ("renamed", |top| {
                fs::rename(top.join("ui/src/a.js"), top.join("ui/src/z.js")).unwrap();
            }),
            ("folder renamed", |top| {
                fs::rename(top.join("ui/src"), top.join("ui/lib")).unwrap();
            }),
            ("older file of the same size put in place", |top| {
                fs::rename(top.join("old.js"), top.join("ui/src/a.js")).unwrap();
            }),
            ("ignored above", |top| {
                write(top, ".gitignore", "made\nnode_modules\na.js\n");
            }),
            ("ignored inside", |top| {
                write(top, "ui/.gitignore", "a.js\n");
            }),
            ("excluded", |top| write(top, ".git/info/exclude", "*.txt\n")),
            ("named and ignored", |top| {
                write(top, "ui/made/api.json", "[]");
            }),
            ("ignored lock file", |top| {
                write(top, "ui/node_modules/.package-lock.json", "{}");
            }),
        ];
        for (name, change) in changes {
            let dir = repository();
            let wanted = wanted(dir.path(), &["**", "made/api.json"]);
            let mut hashes = Hashes::default();
            let before = next(&mut hashes, &wanted);
            change(dir.path());
            let after = next(&mut hashes, &wanted);
            assert_ne!(before.hash, after.hash, "{name}");
            assert_eq!(real(&wanted), after.hash, "{name}");
        }
    }

    #[test]
    fn a_named_file_that_was_missing_counts_when_it_comes() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["src/**", "made/new.json"]);
        let mut hashes = Hashes::default();
        let before = next(&mut hashes, &wanted);
        write(dir.path(), "ui/made/new.json", "{}");
        assert_ne!(before.hash, next(&mut hashes, &wanted).hash);
    }

    #[test]
    fn a_change_of_the_same_size_within_one_tick_of_the_clock_counts() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**"]);
        let mut hashes = Hashes::default();
        for round in 0..300 {
            let text = format!("let a = {};\n", round % 10);
            write(dir.path(), "ui/src/a.js", &text);
            assert_eq!(next(&mut hashes, &wanted).hash, real(&wanted), "{round}");
        }
    }

    #[test]
    fn a_change_that_keeps_the_time_of_the_file_counts() {
        let dir = repository();
        let wanted = wanted(dir.path(), &["**"]);
        let path = dir.path().join("ui/src/a.js");
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        let mut hashes = Hashes::default();
        let before = next(&mut hashes, &wanted);
        write(dir.path(), "ui/src/a.js", "let a = 2;\n");
        let file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.set_modified(time).unwrap();
        drop(file);
        let after = next(&mut hashes, &wanted);
        assert_ne!(before.hash, after.hash);
        assert_eq!(real(&wanted), after.hash);
    }
}
