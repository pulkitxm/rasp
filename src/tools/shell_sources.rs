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
                let text = joined(&String::from_utf8_lossy(&bytes));
                let folders = source_paths(root, script, &text);
                (script.clone(), sourced(&text, &folders, &known))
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

fn joined(text: &str) -> String {
    let mut joined = String::with_capacity(text.len());
    let mut is_open = false;
    for line in text.lines() {
        let is_comment = !is_open && line.trim_start().starts_with('#');
        let slashes = line.len() - line.trim_end_matches('\\').len();
        is_open = !is_comment && slashes % 2 == 1;
        if is_open {
            joined.push_str(line.strip_suffix('\\').unwrap_or(line));
        } else {
            joined.push_str(line);
            joined.push('\n');
        }
    }
    joined
}

fn source_paths(root: &Path, script: &str, text: &str) -> Vec<String> {
    let folder = Path::new(script).parent().unwrap_or_else(|| Path::new(""));
    let names = [".shellcheckrc", "shellcheckrc"];
    let near = root.join(folder);
    let near = near
        .ancestors()
        .flat_map(|dir| names.map(|name| dir.join(name)));
    let home = std::env::home_dir().into_iter();
    let home =
        home.flat_map(|home| [".shellcheckrc", ".config/shellcheckrc"].map(|name| home.join(name)));
    let config = near
        .chain(home)
        .find(|path| path.is_file())
        .and_then(|path| std::fs::read(path).ok())
        .unwrap_or_default();
    let config = String::from_utf8_lossy(&config);
    let settings = config
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'));
    let directives = text
        .lines()
        .filter(|line| line.trim_start().starts_with('#') && line.contains("shellcheck"));
    let mut folders = vec![String::new()];
    folders.extend(
        settings
            .chain(directives)
            .flat_map(|line| line.split("source-path=").skip(1))
            .filter_map(|value| words(value).into_iter().next())
            .map(|value| {
                let own = value.strip_prefix("SCRIPTDIR").map(|rest| {
                    let folder = folder.to_string_lossy();
                    let folder = if folder.is_empty() { "." } else { &*folder };
                    format!("{folder}{rest}")
                });
                own.unwrap_or(value)
            }),
    );
    folders
}

fn leaves_project(path: &Path) -> bool {
    let mut depth = 0;
    path.components().any(|part| {
        depth += match part {
            std::path::Component::ParentDir => -1,
            std::path::Component::Normal(_) => 1,
            _ => 0,
        };
        depth < 0
    })
}

fn sourced(text: &str, folders: &[String], known: &BTreeSet<&str>) -> Vec<String> {
    let mut found = BTreeSet::new();
    for word in text.lines().filter_map(named_after_source).flat_map(words) {
        let path = word.strip_prefix("\0/").unwrap_or(&word);
        if path.is_empty() || path.contains('\0') {
            continue;
        }
        for folder in folders {
            let path = Path::new(folder).join(path);
            if leaves_project(&path) {
                continue;
            }
            let path = cleaned(&path);
            let path = path.to_string_lossy().replace('\\', "/");
            if known.contains(path.as_str()) {
                _ = found.insert(path);
            }
        }
    }
    Vec::from_iter(found)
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

fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    let mut is_quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => is_quoted = !is_quoted,
            '\'' if !is_quoted => word.extend(chars.by_ref().take_while(|c| *c != '\'')),
            '\\' => word.extend(chars.next()),
            '`' => {
                _ = chars.by_ref().find(|c| *c == '`');
                word.push('\0');
            }
            '$' if chars.next_if(|c| *c == '\'').is_some() => {
                word.extend(chars.by_ref().take_while(|c| *c != '\''));
            }
            '$' => {
                skip_expansion(&mut chars);
                word.push('\0');
            }
            _ if !is_quoted && (c.is_whitespace() || ";&|()<>".contains(c)) => {
                words.push(std::mem::take(&mut word));
            }
            _ => word.push(c),
        }
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    words
}

fn skip_expansion(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    if chars.next_if(|c| matches!(c, '(' | '{')).is_some() {
        let mut depth = 1;
        for c in chars.by_ref() {
            match c {
                '(' | '{' => depth += 1,
                ')' | '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
        return;
    }
    let is_name = |c: &char| c.is_alphanumeric() || *c == '_';
    if chars.next_if(|c| "@*#?$!-".contains(*c)).is_none() {
        while chars.next_if(is_name).is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use super::{Sources, words};

    fn reached(scripts: &[(&str, &str)], script: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in scripts {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let names: Vec<String> = scripts
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .filter(|name| !name.ends_with("shellcheckrc"))
            .collect();
        Vec::from_iter(Sources::read(dir.path(), &names).of(script))
    }

    #[test]
    fn a_sourced_path_is_read_as_the_shell_reads_it() {
        for line in [
            ". ./lib/a.sh",
            "source lib/a.sh",
            "\tsource\tlib/a.sh || exit",
            "if true; then . \"$HERE/lib/a.sh\"; fi",
            ". \"$(dirname \"$0\")/lib/a.sh\"",
            ". \"$(cd \"$(dirname \"${X:-(}\"))\" && pwd)\"/lib/a.sh",
            ". `pwd`/lib/a.sh",
            ". ${HERE}/lib/a.sh;echo",
            ". ./lib/a.sh&&echo",
            "source \"$X\"/lib/a.sh||exit",
            ". ./lib/\"a.sh\"",
            ". \"./lib/a\".sh",
            ". ./lib/a''.sh",
            "source $'./lib/a.sh'",
            "source \\\n  ./lib/a.sh",
            "source \\\r\n  ./lib/a.sh\r",
            "# see C:\\lib\\\n. ./lib/a.sh",
            "true && . other.sh; . ./lib/a.sh",
            "# shellcheck source=lib/a.sh\n. \"$other\"",
            "# shellcheck source=./lib/a.sh disable=SC1090\n. \"$other\"",
        ] {
            let scripts = [("run.sh", line), ("lib/a.sh", ""), ("a.sh", "")];
            assert_eq!(reached(&scripts, "run.sh"), ["lib/a.sh"], "{line}");
        }
        for line in [
            ". /etc/profile.d/a.sh",
            ". /lib/a.sh",
            ". \"$A/$B/lib/a.sh\"",
            ". \"${A}lib/a.sh\"",
            ". ~/lib/a.sh",
            ". ./x/a.sh",
            "# . ./lib/a.sh",
            "echo a. lib/a.sh",
            "",
        ] {
            let scripts = [("run.sh", line), ("lib/a.sh", ""), ("a.sh", "")];
            assert_eq!(reached(&scripts, "run.sh"), [""; 0], "{line}");
        }
    }

    #[test]
    fn a_path_with_spaces_is_one_word() {
        for line in [
            ". \"$(dirname \"$0\")/a b.sh\"",
            ". './a b.sh'",
            ". ./a\\ b.sh",
            ". \"./a b\".sh",
        ] {
            let scripts = [("run.sh", line), ("a b.sh", "")];
            assert_eq!(reached(&scripts, "run.sh"), ["a b.sh"], "{line}");
        }
        assert_eq!(words("\"open $(x"), ["open \0"]);
        assert_eq!(words("$ a$b'c"), ["\0", "a\0c"]);
    }

    #[test]
    fn a_source_path_says_where_a_name_is_looked_up() {
        let heavy = ("lib/v.sh", "");
        let other = ("other/v.sh", "");
        let rc = |text| (".shellcheckrc", text);
        let plain = ("bin/a.sh", ". v.sh");
        for (scripts, expected) in [
            (vec![plain], &[][..]),
            (vec![rc("source-path=lib\n"), plain], &["lib/v.sh"][..]),
            (vec![rc("source-path=\"lib\"\r\n"), plain], &["lib/v.sh"]),
            (
                vec![rc("source-path=SCRIPTDIR/../lib"), plain],
                &["lib/v.sh"],
            ),
            (vec![rc("source-path=../lib"), plain], &[]),
            (vec![rc("source-path=SCRIPTDIR"), plain], &[]),
            (vec![rc("#source-path=lib"), plain], &[]),
            (
                vec![
                    rc("source-path=lib"),
                    ("bin/shellcheckrc", "source-path=other"),
                    plain,
                ],
                &["other/v.sh"],
            ),
            (
                vec![(
                    "bin/a.sh",
                    "# shellcheck source-path=lib disable=SC2086\n. v.sh",
                )],
                &["lib/v.sh"],
            ),
        ] {
            let scripts = [scripts, vec![heavy, other]].concat();
            assert_eq!(reached(&scripts, "bin/a.sh"), expected, "{scripts:?}");
        }
        for path in ["SCRIPTDIR/lib", "SCRIPTDIR/./lib/", "./lib"] {
            let text = format!("# shellcheck source-path={path}\n. ./v.sh");
            let scripts = [("a.sh", text.as_str()), heavy, other];
            assert_eq!(reached(&scripts, "a.sh"), ["lib/v.sh"], "{path}");
        }
    }

    #[test]
    fn a_script_reads_what_the_scripts_that_it_reads_read() {
        let scripts = [
            ("a.sh", ". ./b.sh"),
            ("b.sh", "\u{feff}. ./c.sh\n. ./a.sh"),
            ("c.sh", ". ./b.sh"),
            ("d.sh", ". ./a.sh"),
        ];
        assert_eq!(reached(&scripts, "a.sh"), ["b.sh", "c.sh"]);
        assert_eq!(reached(&scripts, "d.sh"), ["a.sh", "b.sh", "c.sh"]);
    }

    #[test]
    fn many_scripts_that_read_a_file_of_their_own_name_are_not_linked() {
        let scripts: Vec<(String, &str)> = (0..300)
            .map(|at| (format!("p{at}/lib.sh"), ". \"$TOP/build/lib.sh\""))
            .collect();
        let scripts: Vec<(&str, &str)> = scripts
            .iter()
            .map(|(name, text)| (name.as_str(), *text))
            .collect();
        assert_eq!(reached(&scripts, "p1/lib.sh"), [""; 0]);
    }
}
