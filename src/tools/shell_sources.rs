use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::tidy_sources::cleaned;

pub(super) struct Sources {
    direct: BTreeMap<String, Vec<String>>,
}

impl Sources {
    pub(super) fn read(root: &Path, scripts: &[String]) -> Self {
        let known: BTreeSet<&str> = scripts.iter().map(String::as_str).collect();
        let direct = scripts
            .iter()
            .map(|script| {
                let bytes = std::fs::read(root.join(script)).unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes);
                (script.clone(), sourced(script, &text, &known))
            })
            .collect();
        Self { direct }
    }

    pub(super) fn of(&self, script: &str) -> BTreeSet<String> {
        let mut reached = BTreeSet::new();
        let mut queue = vec![script];
        while let Some(at) = queue.pop() {
            for next in self.direct.get(at).into_iter().flatten() {
                if next != script && reached.insert(next.clone()) {
                    queue.push(next);
                }
            }
        }
        reached
    }
}

fn sourced(script: &str, text: &str, known: &BTreeSet<&str>) -> Vec<String> {
    let folder = Path::new(script).parent().unwrap_or_else(|| Path::new(""));
    text.lines()
        .filter_map(named_after_source)
        .flat_map(str::split_whitespace)
        .map(constant_part)
        .flat_map(|path| [cleaned(Path::new(path)), cleaned(&folder.join(path))])
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .filter(|path| known.contains(path.as_str()))
        .collect()
}

fn named_after_source(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if line.starts_with('#') {
        return line.split_once("source=").map(|(_, named)| named);
    }
    let words = [". ", ".\t", "source ", "source\t"];
    words
        .iter()
        .filter_map(|word| {
            line.match_indices(word)
                .find(|(at, _)| {
                    let before = line.get(..*at).unwrap_or("");
                    !before.ends_with(|c: char| c.is_alphanumeric() || "._-/$\"'".contains(c))
                })
                .map(|(at, word)| at + word.len())
        })
        .min()
        .and_then(|at| line.get(at..))
}

fn constant_part(word: &str) -> &str {
    let word = word.trim_matches(|c: char| "\"';&|)}".contains(c));
    let Some((_, after)) = word.rsplit_once(['$', '`', ')', '}']) else {
        return word;
    };
    let path = after.split_once('/').map_or(after, |(_, path)| path);
    path.trim_start_matches(['/', '"', '\''])
}

#[cfg(test)]
mod tests {
    use super::Sources;

    #[test]
    fn scripts_name_the_scripts_they_read_in_every_usual_way() {
        let dir = tempfile::tempdir().unwrap();
        let scripts = [
            ("a b.sh", "#!/bin/sh\r\n. ./lib/one.sh\r\n"),
            ("lib/one.sh", "if true; then source \"$HERE/two.sh\"; fi"),
            ("lib/two.sh", ". \"$(dirname \"$0\")/three.sh\" || exit 1\n"),
            (
                "lib/three.sh",
                "# shellcheck source=./lib/four.sh\n. \"$other\"\n",
            ),
            ("lib/four.sh", "\u{feff}. ${HERE}/../a.sh\n. lib/one.sh\n"),
            ("a.sh", "echo a. lib/one.sh\necho ./lib/two.sh\n"),
            ("empty.sh", ""),
        ];
        for (name, text) in scripts {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let names = scripts.map(|(name, _)| name.to_owned());
        let sources = Sources::read(dir.path(), &names);
        let all = |script: &str| Vec::from_iter(sources.of(script));
        let libs = ["lib/four.sh", "lib/one.sh", "lib/three.sh", "lib/two.sh"];
        assert_eq!(all("a b.sh"), [&["a.sh"], &libs[..]].concat());
        assert_eq!(all("lib/four.sh"), [&["a.sh"], &libs[1..]].concat());
        assert_eq!(all("a.sh"), [""; 0]);
        assert_eq!(all("empty.sh"), [""; 0]);
    }
}
