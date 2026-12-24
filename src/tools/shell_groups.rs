use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rayon::prelude::*;

use super::batches::{ARGS_BYTES, within_args};

const MOST_SOURCED: usize = 256;
const FEW: usize = 8;
const LONGEST_PATH: usize = 4096;

pub(super) struct Scripts {
    names: Vec<String>,
    sizes: Vec<usize>,
    sourced: Option<Vec<BTreeSet<usize>>>,
    root: PathBuf,
    real: OnceLock<HashMap<PathBuf, usize>>,
}

const fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+' | b'@')
}

fn file_name(path: &str) -> Vec<u8> {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.to_ascii_lowercase().into_bytes()
}

fn longest_plain_part(name: &[u8]) -> &[u8] {
    name.split(|byte| !is_plain(*byte))
        .max_by_key(|part| part.len())
        .unwrap_or_default()
}

fn has_a_source_command(line: &[u8]) -> bool {
    memchr::memmem::find(line, b"source").is_some()
        || line.iter().enumerate().any(|(at, byte)| {
            let before = at.checked_sub(1).and_then(|at| line.get(at));
            let after = line.get(at + 1);
            *byte == b'.'
                && before.is_none_or(|byte| !is_plain(*byte) && !matches!(byte, b'/' | b'*' | b'?'))
                && after.is_none_or(u8::is_ascii_whitespace)
        })
}

fn sourcing_lines(text: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    for part in text.split(|byte| *byte == b'\n') {
        let part = part.strip_suffix(b"\r").unwrap_or(part);
        let is_comment = part.trim_ascii_start().starts_with(b"#");
        let names_a_file = if is_comment {
            memchr::memmem::find(part, b"shellcheck").is_some()
        } else {
            !line.is_empty() && has_a_source_command(part)
        };
        if names_a_file {
            lines.push(String::from_utf8_lossy(part).into_owned());
        }
        if is_comment && line.is_empty() {
            continue;
        }
        if let Some(begun) = part.strip_suffix(b"\\") {
            line.extend_from_slice(begun);
            continue;
        }
        line.extend_from_slice(part);
        if has_a_source_command(&line) {
            lines.push(String::from_utf8_lossy(&line).into_owned());
        }
        line.clear();
    }
    if has_a_source_command(&line) {
        lines.push(String::from_utf8_lossy(&line).into_owned());
    }
    lines
}

fn words(line: &str) -> Vec<String> {
    line.split(|c: char| c.is_whitespace() || "`;()|&=<>".contains(c))
        .map(|word| word.replace(['"', '\'', '\\'], ""))
        .filter(|word| !word.is_empty())
        .collect()
}

fn folders<'a>(root: &'a Path, script: &'a Path) -> impl Iterator<Item = &'a Path> {
    script
        .ancestors()
        .skip(1)
        .take_while(move |folder| folder.starts_with(root))
}

fn target_through_links(folder: &Path, parts: &[&str]) -> Option<PathBuf> {
    let mut path = folder.to_path_buf();
    let mut is_linked = false;
    for part in parts {
        path.push(part);
        is_linked |= path.symlink_metadata().ok()?.is_symlink();
    }
    is_linked.then(|| path.canonicalize().ok()).flatten()
}

fn targets_of_links(root: &Path, script: &Path, words: &[String]) -> Vec<Vec<u8>> {
    let mut targets = Vec::new();
    for word in words.iter().filter(|word| word.len() <= LONGEST_PATH) {
        let parts: Vec<&str> = word.split('/').filter(|part| !part.is_empty()).collect();
        for folder in folders(root, script) {
            for start in 0..parts.len() {
                if let Some(target) = parts
                    .get(start..)
                    .and_then(|parts| target_through_links(folder, parts))
                    && let Some(name) = target.file_name()
                {
                    targets.push(file_name(&name.to_string_lossy()));
                }
            }
        }
    }
    targets
}

fn has_source_paths(root: &Path, names: &[String]) -> bool {
    let option = |path: &Path| {
        std::fs::read(path).is_ok_and(|text| memchr::memmem::find(&text, b"source-path").is_some())
    };
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let folders = names.iter().flat_map(|name| {
        let path = root.join(name);
        path.ancestors()
            .skip(1)
            .map(Path::to_path_buf)
            .collect::<Vec<_>>()
    });
    let folders: Vec<PathBuf> = folders
        .chain(std::env::home_dir())
        .chain(std::env::home_dir().map(|home| home.join(".config")))
        .chain(std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .filter(|folder| seen.insert(folder.clone()))
        .collect();
    folders
        .par_iter()
        .any(|folder| option(&folder.join(".shellcheckrc")) || option(&folder.join("shellcheckrc")))
        || std::env::var("SHELLCHECK_OPTS")
            .is_ok_and(|options| options.contains("-P") || options.contains("source-path"))
        || names.par_iter().any(|name| option(&root.join(name)))
}

struct Known<'a> {
    root: &'a Path,
    names: &'a [String],
    by_name: HashMap<Vec<u8>, Vec<usize>>,
    of_many_words: HashMap<Vec<u8>, Vec<usize>>,
    by_path: HashMap<String, usize>,
    has_source_paths: bool,
}

impl<'a> Known<'a> {
    fn new(root: &'a Path, names: &'a [String]) -> Self {
        let mut by_name: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
        let mut of_many_words: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
        let mut by_path = HashMap::new();
        for (index, name) in names.iter().enumerate() {
            let own = file_name(name);
            let part = longest_plain_part(&own).to_vec();
            if words(&String::from_utf8_lossy(&own)).len() != 1 {
                of_many_words.entry(part.clone()).or_default().push(index);
            }
            by_name.entry(part).or_default().push(index);
            _ = by_path.insert(name.to_ascii_lowercase(), index);
        }
        Self {
            root,
            names,
            by_name,
            of_many_words,
            by_path,
            has_source_paths: has_source_paths(root, names),
        }
    }

    fn sourced_by(&self, script: usize) -> (usize, Option<BTreeSet<usize>>) {
        let Some(name) = self.names.get(script) else {
            return (0, None);
        };
        let path = self.root.join(name);
        let text = std::fs::read(&path).unwrap_or_default();
        let mut sourced = BTreeSet::new();
        for line in sourcing_lines(&text) {
            if line.contains("$'") {
                sourced.extend(0..self.names.len());
            }
            let words = words(&line);
            for word in words.iter().filter(|word| word.len() <= LONGEST_PATH) {
                let word = word.to_ascii_lowercase();
                for part in word.as_bytes().split(|byte| !is_plain(*byte)) {
                    if let Some(files) = self.by_name.get(part) {
                        sourced.extend(self.closest(name, &word, files));
                    }
                }
            }
            let lower = line.to_ascii_lowercase();
            for part in lower.as_bytes().split(|byte| !is_plain(*byte)) {
                sourced.extend(self.of_many_words.get(part).into_iter().flatten());
            }
            for target in targets_of_links(self.root, &path, &words) {
                let files = self.by_name.get(longest_plain_part(&target));
                sourced.extend(files.into_iter().flatten());
            }
            if sourced.len() > MOST_SOURCED {
                return (text.len(), None);
            }
        }
        _ = sourced.remove(&script);
        (text.len(), Some(sourced))
    }

    fn closest(&self, script: &str, word: &str, files: &[usize]) -> Vec<usize> {
        if files.len() <= FEW || self.has_source_paths {
            return files.to_vec();
        }
        let parts: Vec<&str> = word
            .split('/')
            .filter(|part| !matches!(*part, "" | "." | ".."))
            .collect();
        let script = script.to_ascii_lowercase();
        let near: Vec<usize> = folders(Path::new(""), Path::new(&script))
            .flat_map(|folder| (0..parts.len()).map(move |start| (folder.to_string_lossy(), start)))
            .filter_map(|(folder, start)| {
                let name = parts.get(start..)?.join("/");
                let path = if folder.is_empty() {
                    name
                } else {
                    format!("{folder}/{name}")
                };
                self.by_path.get(&path).copied()
            })
            .collect();
        if near.is_empty() {
            files.to_vec()
        } else {
            near
        }
    }
}

impl Scripts {
    pub(super) fn read(root: &Path, names: Vec<String>) -> Self {
        let known = Known::new(root, &names);
        let (sizes, links): (Vec<usize>, Vec<Option<BTreeSet<usize>>>) = (0..names.len())
            .into_par_iter()
            .map(|script| known.sourced_by(script))
            .unzip();
        let sourced = links
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .and_then(|links| {
                (0..names.len())
                    .into_par_iter()
                    .map(|at| reachable(at, &links))
                    .collect()
            });
        Self {
            names,
            sizes,
            sourced,
            root: root.to_path_buf(),
            real: OnceLock::new(),
        }
    }

    pub(super) fn named(&self, path: &str) -> Option<&String> {
        let real = self.real.get_or_init(|| {
            self.names
                .par_iter()
                .enumerate()
                .filter_map(|(index, name)| {
                    Some((self.root.join(name).canonicalize().ok()?, index))
                })
                .collect()
        });
        let path = self.root.join(path).canonicalize().ok()?;
        self.names.get(*real.get(&path)?)
    }

    fn size(&self, index: usize) -> usize {
        self.sizes.get(index).copied().unwrap_or(0) + 1
    }

    fn sourced(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        self.sourced
            .as_ref()
            .and_then(|sourced| sourced.get(index))
            .into_iter()
            .flatten()
            .copied()
    }

    fn weight(&self, index: usize) -> usize {
        self.size(index) + self.sourced(index).map(|at| self.size(at)).sum::<usize>()
    }

    pub(super) fn groups(&mut self, cores: usize) -> Vec<Vec<String>> {
        if self.sourced.is_some()
            && let Some(groups) = self.balanced(cores)
        {
            return groups;
        }
        self.sourced = None;
        within_args(self.names.clone(), self.names.len())
    }

    fn balanced(&self, cores: usize) -> Option<Vec<Vec<String>>> {
        let files: Vec<Vec<usize>> = (0..self.names.len()).map(|index| vec![index]).collect();
        let connected = self.connected();
        let bytes: usize = self.names.iter().map(|name| name.len() + 1).sum();
        let runs = bytes.div_ceil(ARGS_BYTES);
        let named = |group: Vec<usize>| -> Vec<String> {
            let names = group.into_iter().filter_map(|index| self.names.get(index));
            names.cloned().collect()
        };
        (1..=cores.max((runs * 2).saturating_sub(1)))
            .flat_map(|count| [(&connected, count), (&files, count)])
            .map(|(units, count)| self.share_out(units, count))
            .filter(|(_, groups)| groups.iter().all(|group| self.fits(group)))
            .min_by_key(|(load, _)| *load)
            .map(|(_, groups)| {
                let groups = groups.into_iter().filter(|group| !group.is_empty());
                groups.map(named).collect()
            })
    }

    fn fits(&self, group: &[usize]) -> bool {
        let sourced = self.others(group);
        let passed = group.iter().chain(&sourced);
        let names = passed.filter_map(|index| self.names.get(*index));
        names.map(|name| name.len() + 1).sum::<usize>() <= ARGS_BYTES
    }

    fn connected(&self) -> Vec<Vec<usize>> {
        let mut parents: Vec<usize> = (0..self.names.len()).collect();
        for index in 0..self.names.len() {
            for other in self.sourced(index) {
                let (one, two) = (top(&mut parents, index), top(&mut parents, other));
                if let Some(parent) = parents.get_mut(one.max(two)) {
                    *parent = one.min(two);
                }
            }
        }
        let mut units: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for index in 0..self.names.len() {
            let unit = top(&mut parents, index);
            units.entry(unit).or_default().push(index);
        }
        units.into_values().collect()
    }

    fn share_out(&self, units: &[Vec<usize>], count: usize) -> (usize, Vec<Vec<usize>>) {
        let mut ordered: Vec<(usize, &Vec<usize>)> = units
            .iter()
            .map(|unit| (unit.iter().map(|index| self.weight(*index)).sum(), unit))
            .collect();
        ordered.sort_by_key(|(weight, _)| Reverse(*weight));
        let mut groups: Vec<(usize, Vec<usize>)> = vec![(0, Vec::new()); count];
        for (weight, unit) in ordered {
            if let Some((load, group)) = groups.iter_mut().min_by_key(|(load, _)| *load) {
                *load += weight;
                group.extend(unit);
            }
        }
        let heaviest = groups
            .iter()
            .map(|(load, group)| {
                let repeated = self.others(group).into_iter();
                load + repeated.map(|at| self.weight(at)).sum::<usize>()
            })
            .max()
            .unwrap_or(0);
        let mut groups: Vec<Vec<usize>> = groups.into_iter().map(|(_, group)| group).collect();
        for group in &mut groups {
            group.sort_unstable();
        }
        (heaviest, groups)
    }

    fn others(&self, group: &[usize]) -> BTreeSet<usize> {
        let own: HashSet<usize> = group.iter().copied().collect();
        group
            .iter()
            .flat_map(|index| self.sourced(*index))
            .filter(|index| !own.contains(index))
            .collect()
    }

    pub(super) fn sourced_by(&self, group: &[String]) -> Vec<String> {
        let own: HashSet<&String> = group.iter().collect();
        let indexes: Vec<usize> = (0..self.names.len())
            .filter(|index| {
                self.names
                    .get(*index)
                    .is_some_and(|name| own.contains(name))
            })
            .collect();
        self.others(&indexes)
            .into_iter()
            .filter_map(|at| self.names.get(at).cloned())
            .collect()
    }
}

fn top(parents: &mut [usize], mut index: usize) -> usize {
    while let Some(parent) = parents
        .get(index)
        .copied()
        .filter(|parent| *parent != index)
    {
        let above = parents.get(parent).copied().unwrap_or(parent);
        if let Some(slot) = parents.get_mut(index) {
            *slot = above;
        }
        index = parent;
    }
    index
}

fn reachable(from: usize, named: &[BTreeSet<usize>]) -> Option<BTreeSet<usize>> {
    let mut found = BTreeSet::new();
    let mut next = vec![from];
    while let Some(at) = next.pop() {
        for other in named.get(at).into_iter().flatten() {
            if *other != from && found.insert(*other) {
                next.push(*other);
            }
        }
        if found.len() > MOST_SOURCED {
            return None;
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::Scripts;

    fn scripts(files: &[(&str, &str)]) -> (tempfile::TempDir, Scripts) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let names = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let scripts = Scripts::read(dir.path(), names);
        (dir, scripts)
    }

    fn passed(scripts: &Scripts, name: &str) -> BTreeSet<String> {
        let mut passed: BTreeSet<String> =
            scripts.sourced_by(&[name.to_owned()]).into_iter().collect();
        _ = passed.insert(name.to_owned());
        passed
    }

    #[test]
    fn a_script_goes_with_every_file_it_can_source() {
        let (_dir, scripts) = scripts(&[
            ("a.sh", ". \"$DIR/lib.sh\"\n"),
            ("lib/lib.sh", "source ${X%/*}/Deep.sh\n"),
            ("lib/deep.sh", "echo a # a. b\n. a.sh\n"),
            ("b.sh", "echo lib.sh\n# Usage: ./a.sh x. source lib.sh\n"),
            ("d.sh", "if x; then .\\\n lib.sh; fi\n"),
            ("e.sh", ". 'li'\"b.s\"h\n"),
            ("h.sh", "echo a # b\\\n. ./lib/lib.sh\n"),
            (
                "g.sh",
                "[ -s x ] && \\. ./lib/lib.sh\ncase $1 in x). ./b.sh;; esac\n",
            ),
            ("f.sh", "# a \\\nsource l\\ib.sh\n"),
            ("c.sh", "# shellcheck source=lib/my lib.sh\n. \"$x\"\n"),
            ("lib/my lib.sh", "echo a\n"),
        ]);
        let set = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        };
        assert_eq!(
            passed(&scripts, "a.sh"),
            set(&["a.sh", "lib/lib.sh", "lib/deep.sh", "lib/my lib.sh"])
        );
        assert_eq!(passed(&scripts, "b.sh"), set(&["b.sh"]));
        for name in ["d.sh", "e.sh", "f.sh", "g.sh", "h.sh"] {
            assert!(passed(&scripts, name).contains("lib/lib.sh"), "{name}");
        }
        assert!(passed(&scripts, "g.sh").contains("b.sh"));
        assert!(passed(&scripts, "c.sh").contains("lib/my lib.sh"));
    }

    #[test]
    fn every_script_is_in_one_group() {
        let names: Vec<(String, String)> = (0..600)
            .map(|n| (format!("{n}.sh"), "echo a\n".repeat(n)))
            .collect();
        let files: Vec<(&str, &str)> = names
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect();
        let (_dir, mut scripts) = scripts(&files);
        for cores in [1, 4, 16] {
            let groups = scripts.groups(cores);
            assert_eq!(groups.len(), cores);
            let all: BTreeSet<&String> = groups.iter().flatten().collect();
            assert_eq!(all.len(), 600);
            assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), 600);
        }
        let mut none = Scripts::read(std::path::Path::new("."), Vec::new());
        assert_eq!(none.groups(4).len(), 0);
    }

    #[test]
    fn scripts_that_all_source_one_heavy_file_stay_together() {
        let heavy = "echo a\n".repeat(10_000);
        let (_dir, mut scripts) = scripts(&[("a.sh", ". ./heavy.sh\n"), ("heavy.sh", &heavy)]);
        assert_eq!(scripts.groups(4).len(), 1);
    }

    #[test]
    fn a_very_long_word_beside_a_source_command_costs_no_time() {
        let line = format!("echo {} > x; . ./lib.sh\n", "aB/".repeat(400_000));
        let started = std::time::Instant::now();
        let (_dir, scripts) = scripts(&[("a.sh", &line), ("lib.sh", "x=1\n")]);
        assert!(passed(&scripts, "a.sh").contains("lib.sh"));
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn a_source_path_can_name_a_file_out_of_reach() {
        let names: Vec<String> = (0..10)
            .flat_map(|n| {
                [
                    format!("{n}/bin/sub/common.sh"),
                    format!("{n}/lib/sub/common.sh"),
                ]
            })
            .collect();
        let mut files: Vec<(&str, &str)> =
            names.iter().map(|name| (name.as_str(), "x=1\n")).collect();
        files.push(("0/bin/run.sh", ". sub/common.sh\n"));
        let (dir, near) = scripts(&files);
        assert!(!passed(&near, "0/bin/run.sh").contains("0/lib/sub/common.sh"));
        std::fs::write(
            dir.path().join(".shellcheckrc"),
            "source-path=SCRIPTDIR/../lib\n",
        )
        .unwrap();
        let all = Scripts::read(dir.path(), near.names);
        assert!(passed(&all, "0/bin/run.sh").contains("0/lib/sub/common.sh"));
    }

    #[test]
    fn of_many_files_with_one_name_the_ones_in_reach_are_taken() {
        let names: Vec<String> = (0..300)
            .flat_map(|n| [format!("{n}/run.sh"), format!("{n}/lib.sh")])
            .collect();
        let files: Vec<(&str, &str)> = names
            .iter()
            .map(|name| (name.as_str(), ". \"$DIR/lib.sh\"\n"))
            .collect();
        let (_dir, mut scripts) = scripts(&files);
        assert_eq!(
            passed(&scripts, "7/run.sh"),
            ["7/lib.sh", "7/run.sh"].map(str::to_owned).into()
        );
        let groups = scripts.groups(4);
        assert_eq!(groups.len(), 4);
        for group in groups {
            assert_eq!(scripts.sourced_by(&group).len(), 0);
        }
    }

    #[test]
    fn scripts_that_name_too_many_files_share_one_run() {
        let names: Vec<String> = (0..300).map(|n| format!("{n}/run{n}.sh")).collect();
        let sources: Vec<String> = (0..300).map(|n| format!(". ./run{n}.sh\n")).collect();
        let all = sources.concat();
        let files: Vec<(&str, &str)> = names
            .iter()
            .map(|name| (name.as_str(), all.as_str()))
            .collect();
        let (_dir, mut scripts) = scripts(&files);
        assert_eq!(scripts.groups(4).concat(), names);
        assert_eq!(scripts.groups(4).len(), 1);
        assert_eq!(scripts.sourced_by(&names[..1]).len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_script_goes_with_the_target_of_a_link_it_sources() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("lib")).unwrap();
        std::fs::write(dir.path().join("a.sh"), "source \"$DIR/lib/current.sh\"\n").unwrap();
        std::fs::write(dir.path().join("lib/v1.sh"), "echo a\n").unwrap();
        std::os::unix::fs::symlink("v1.sh", dir.path().join("lib/current.sh")).unwrap();
        std::fs::write(dir.path().join("current.sh"), "echo b\n").unwrap();
        std::os::unix::fs::symlink("lib", dir.path().join("now")).unwrap();
        std::fs::write(dir.path().join("b.sh"), ". ./now/v1.sh\n").unwrap();
        let names = ["a.sh", "current.sh", "lib/v1.sh", "b.sh"].map(str::to_owned);
        let scripts = Scripts::read(dir.path(), names.to_vec());
        assert_eq!(scripts.sourced_by(&names[..1]), names[1..3]);
        assert_eq!(scripts.sourced_by(&names[3..]), names[2..3]);
    }
}
