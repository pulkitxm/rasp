use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

use super::tidy_sources::cleaned;

struct Script {
    sourced: Vec<String>,
    settings: Vec<String>,
    directives: Vec<String>,
}

pub(super) struct Sources {
    root: PathBuf,
    scripts: BTreeMap<String, Script>,
    real: HashMap<PathBuf, Vec<String>>,
    resolved: HashMap<PathBuf, Vec<String>>,
}

#[derive(Default)]
struct Personal {
    folders: Vec<String>,
    configs: Vec<PathBuf>,
}

impl Personal {
    fn read() -> Self {
        let home = std::env::home_dir();
        let shared = std::env::var_os("XDG_CONFIG_HOME")
            .or_else(|| std::env::var_os("APPDATA").filter(|_| cfg!(windows)))
            .map(PathBuf::from)
            .or_else(|| Some(home.as_ref()?.join(".config")));
        let shared = shared.map(|folder| folder.join("shellcheckrc"));
        let own = home.map(|home| home.join(".shellcheckrc"));
        Self {
            folders: option_paths(&std::env::var("SHELLCHECK_OPTS").unwrap_or_default()),
            configs: own.into_iter().chain(shared).collect(),
        }
    }
}

impl Sources {
    pub(super) fn read(root: &Path, scripts: &[String]) -> Self {
        Self::with(&Personal::read(), root, scripts)
    }

    fn with(personal: &Personal, root: &Path, scripts: &[String]) -> Self {
        let mut real: HashMap<PathBuf, Vec<String>> = HashMap::new();
        for script in scripts {
            if let Ok(path) = std::fs::canonicalize(root.join(script)) {
                real.entry(path).or_default().push(script.clone());
            }
        }
        let parsed = |script: &String| {
            let bytes = std::fs::read(root.join(script)).unwrap_or_default();
            let text = joined(&String::from_utf8_lossy(&bytes));
            let mut settings = configured(&personal.configs, root, script);
            settings.extend(personal.folders.iter().cloned());
            Script {
                sourced: sourced(&text),
                settings,
                directives: named_paths(text.lines().filter_map(directive)),
            }
        };
        let scripts = scripts
            .iter()
            .map(|script| (script.clone(), parsed(script)))
            .collect();
        Self {
            root: root.to_path_buf(),
            scripts,
            real,
            resolved: HashMap::new(),
        }
    }

    pub(super) fn of(&mut self, script: &str) -> BTreeSet<String> {
        let Some(checked) = self.scripts.get(script) else {
            return BTreeSet::new();
        };
        let mut reached = BTreeSet::new();
        let mut queue = vec![script.to_owned()];
        while let Some(at) = queue.pop() {
            let Some(read) = self.scripts.get(&at) else {
                continue;
            };
            let folders = [&checked.settings, &checked.directives, &read.directives];
            let folders: BTreeSet<PathBuf> = folders
                .into_iter()
                .flatten()
                .map(|folder| from_script(script, folder))
                .chain([PathBuf::new()])
                .collect();
            let paths = read.sourced.iter().flat_map(|path| {
                let path = from_script(script, path);
                folders.iter().map(move |folder| folder.join(&path))
            });
            for path in paths {
                let found = self
                    .resolved
                    .entry(path)
                    .or_insert_with_key(|path| resolve(&self.root, &self.real, path));
                let new = found.iter().filter(|next| *next != script);
                let new = new.filter(|next| reached.insert((*next).clone()));
                queue.extend(new.cloned());
            }
        }
        reached
    }
}

fn from_script(script: &str, folder: &str) -> PathBuf {
    folder.strip_prefix("SCRIPTDIR").map_or_else(
        || PathBuf::from(folder),
        |rest| {
            let own = Path::new(script).parent().unwrap_or_else(|| Path::new(""));
            own.join(rest.trim_start_matches(['/', '\\']))
        },
    )
}

fn resolve(root: &Path, real: &HashMap<PathBuf, Vec<String>>, path: &Path) -> Vec<String> {
    let goes_up = path.components().any(|part| part == Component::ParentDir);
    let path = if goes_up {
        root.join(path)
    } else {
        root.join(cleaned(path))
    };
    let path = std::fs::canonicalize(path).ok();
    path.and_then(|path| real.get(&path))
        .cloned()
        .unwrap_or_default()
}

fn named_paths<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    lines
        .flat_map(|line| line.split("source-path=").skip(1))
        .filter_map(|value| words(value).into_iter().next())
        .collect()
}

fn configured(personal: &[PathBuf], root: &Path, script: &str) -> Vec<String> {
    let script = root.join(script);
    let near = script.ancestors().skip(1);
    let config = near
        .flat_map(|dir| [".shellcheckrc", "shellcheckrc"].map(|name| dir.join(name)))
        .chain(personal.iter().cloned())
        .find(|path| path.is_file())
        .and_then(|path| std::fs::read(path).ok())
        .unwrap_or_default();
    let config = String::from_utf8_lossy(&config);
    named_paths(
        config
            .lines()
            .filter(|line| !line.trim_start().starts_with('#')),
    )
}

fn option_paths(options: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut words = options.split_whitespace();
    while let Some(word) = words.next() {
        let named = match word.strip_prefix("--source-path") {
            Some("") => words.next(),
            Some(rest) => rest.strip_prefix('='),
            None => match word.strip_prefix("-P") {
                Some("") => words.next(),
                rest => rest,
            },
        };
        let separator = if cfg!(windows) { ';' } else { ':' };
        let named = named.into_iter().flat_map(|named| named.split(separator));
        paths.extend(named.map(str::to_owned));
    }
    paths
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

fn directive(line: &str) -> Option<&str> {
    let (_, comment) = line.split_once('#')?;
    comment.split_once("shellcheck").map(|(_, rest)| rest)
}

fn is_source(line: &str) -> bool {
    let line = line.trim_start_matches('\\');
    let first = line.split_whitespace().next();
    first.is_some_and(|word| word == "." || word == "source")
}

fn sourced(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut is_directed = false;
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        let named = directive(line).and_then(|rest| rest.split_once("source="));
        let named = named.and_then(|(_, named)| words(named).into_iter().next());
        let is_named = named.is_some();
        found.extend(named);
        if line.starts_with('#') {
            is_directed |= is_named;
        } else if !line.is_empty() {
            let is_replaced = std::mem::take(&mut is_directed) && is_source(line);
            found.extend(after_source(line).into_iter().skip(is_replaced.into()));
        }
    }
    found.retain(|path| !path.contains('\0'));
    found.sort();
    found.dedup();
    found
}

fn after_source(line: &str) -> Vec<String> {
    let starts = [". ", ".\t", "source ", "source\t"];
    let mut starts: Vec<usize> = starts
        .iter()
        .flat_map(|word| line.match_indices(word))
        .filter(|(at, _)| {
            let before = line.get(..*at).unwrap_or("");
            !before.ends_with(|c: char| c.is_alphanumeric() || "._-/$".contains(c))
        })
        .map(|(at, word)| at + word.len())
        .collect();
    starts.sort_unstable();
    starts
        .into_iter()
        .filter_map(|at| words(line.get(at..)?).into_iter().find(|word| word != "--"))
        .map(|path| {
            path.strip_prefix('\0')
                .filter(|rest| rest.starts_with('/'))
                .map_or_else(|| path.clone(), |rest| format!(".{rest}"))
        })
        .collect()
}

fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    let mut is_quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' if is_quoted || has_another(&chars, '"') => is_quoted = !is_quoted,
            '\'' if !is_quoted && has_another(&chars, '\'') => {
                word.extend(chars.by_ref().take_while(|c| *c != '\''));
            }
            '\\' => word.extend(chars.next()),
            '`' if has_another(&chars, '`') => {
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
            _ if !is_quoted && (c.is_whitespace() || ";&|()<>'\"`".contains(c)) => {
                words.push(std::mem::take(&mut word));
            }
            _ => word.push(c),
        }
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    words
}

fn has_another(chars: &std::iter::Peekable<std::str::Chars<'_>>, quote: char) -> bool {
    chars.clone().any(|c| c == quote)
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
    use super::{Personal, Sources, option_paths, words};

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
        Vec::from_iter(Sources::with(&Personal::default(), dir.path(), &names).of(script))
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
            ". \"$HERE\"//lib/a.sh",
            "echo \"a . b\"; . lib/a.sh",
            "x=$(. ./lib/a.sh; echo)",
            "source -- ./lib/a.sh",
            "x=`. ./lib/a.sh`",
            "trap '. ./lib/a.sh' EXIT",
            "sh -c \". ./lib/a.sh\"",
            ". ./lib/../lib/a.sh",
            "# shellcheck source=lib/a.sh\nif true; then\n  . \"$x\"\nfi",
            ":\n# shellcheck source=/dev/null\necho\n. ./lib/a.sh",
            ":\n# shellcheck source=/dev/null\n. ./a.sh; . ./lib/a.sh",
            "# shellcheck source=/dev/null\nsource \"$1\"; . ./lib/a.sh",
            "# shellcheck source=lib/a.sh\n[ -f \"$1\" ] &&\n  . \"$1\"",
            "# shellcheck source=lib/a.sh\ntrue || {\n  . \"$1\"\n}",
            "# shellcheck source=lib/a.sh\nx=$(\n. \"$1\"\n)",
            "# shellcheck source=/dev/null\n:\n# shellcheck source=lib/a.sh\nif true; then\n. \"$1\"\nfi",
            "# shellcheck source=lib/a.sh\n# shellcheck source=/dev/null\n. \"$1\"",
            "# shellcheck source=SCRIPTDIR/lib/a.sh\n. \"$1\"",
            "if true; then # shellcheck source=lib/a.sh\n. \"$1\"\nfi",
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
            ". ./missing/../lib/a.sh",
            ":\n# shellcheck source=/dev/null\n. ./lib/a.sh",
            "#shellcheck disable=SC1090 source=/dev/null\n\n  source ./lib/a.sh",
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
        assert_eq!(words("\"open $(x"), ["open", "\0"]);
        assert_eq!(words("$ a$b'c"), ["\0", "a\0", "c"]);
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
    fn a_nested_path_is_looked_up_from_the_checked_script() {
        let rc = (".shellcheckrc", "source-path=SCRIPTDIR\n");
        let scripts = [
            rc,
            ("tools/a.sh", ". lib/b.sh"),
            ("tools/lib/b.sh", ". lib/c.sh\n. d.sh"),
            ("tools/lib/c.sh", ""),
            ("tools/lib/d.sh", ""),
        ];
        let expected = ["tools/lib/b.sh", "tools/lib/c.sh"];
        assert_eq!(reached(&scripts, "tools/a.sh"), expected);
        assert_eq!(reached(&scripts, "tools/lib/b.sh"), ["tools/lib/d.sh"]);
        let scripts = [
            ("a.sh", ". x/b.sh"),
            ("x/b.sh", "# shellcheck source-path=lib\n. v.sh"),
            ("lib/v.sh", ""),
        ];
        assert_eq!(reached(&scripts, "a.sh"), ["lib/v.sh", "x/b.sh"]);
    }

    #[test]
    fn a_path_through_the_name_of_the_project_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.sh"), ". \"$DIR/../proj/v.sh\"").unwrap();
        std::fs::write(root.join("v.sh"), "").unwrap();
        let names = ["a.sh", "v.sh"].map(str::to_owned);
        let found = Sources::with(&Personal::default(), &root, &names).of("a.sh");
        assert_eq!(Vec::from_iter(found), ["v.sh"]);
    }

    #[test]
    fn the_options_of_shellcheck_name_source_paths() {
        let lists = if cfg!(windows) { "-Pq;lib" } else { "-Pq:lib" };
        for (options, expected) in [
            ("-x -P lib", &["lib"][..]),
            (lists, &["q", "lib"]),
            ("--source-path=lib -x", &["lib"]),
            ("--source-path lib", &["lib"]),
            ("-x -e SC1091", &[]),
        ] {
            assert_eq!(option_paths(options), expected, "{options}");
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
