use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::{Captures, Regex};

use super::tidy_sources::{cleaned, compile};

struct Script {
    sourced: Option<Vec<String>>,
    settings: Vec<String>,
    directives: Vec<String>,
}

pub(super) type Ask<'a> = &'a (dyn Fn(&str) -> Vec<String> + Sync);

pub(super) type Runs = BTreeMap<String, Option<Vec<String>>>;

pub(super) struct Sources<'a> {
    ask: Ask<'a>,
    root: PathBuf,
    scripts: BTreeMap<String, Script>,
    real: HashMap<PathBuf, Vec<String>>,
    resolved: HashMap<PathBuf, Vec<String>>,
}

#[derive(Default)]
pub(super) struct Personal {
    folders: Vec<String>,
    has_options: bool,
    configs: Vec<PathBuf>,
    editor: Option<PathBuf>,
}

impl Personal {
    pub(super) fn read() -> Self {
        let home = std::env::home_dir();
        let shared = std::env::var_os("XDG_CONFIG_HOME")
            .or_else(|| std::env::var_os("APPDATA").filter(|_| cfg!(windows)))
            .map(PathBuf::from)
            .or_else(|| Some(home.as_ref()?.join(".config")));
        let editor = shared
            .as_ref()
            .map(|folder| folder.join("editorconfig.ini"));
        let shared = shared.map(|folder| folder.join("shellcheckrc"));
        let own = home.map(|home| home.join(".shellcheckrc"));
        let options = std::env::var("SHELLCHECK_OPTS").unwrap_or_default();
        Self {
            folders: option_paths(&options),
            has_options: !options.trim().is_empty(),
            configs: own.into_iter().chain(shared).collect(),
            editor,
        }
    }
}

impl<'a> Sources<'a> {
    pub(super) fn read(root: &Path, scripts: &[String], runs: &Runs, ask: Ask<'a>) -> Self {
        Self::with(&Personal::read(), root, scripts, runs, ask)
    }

    fn with(
        personal: &Personal,
        root: &Path,
        scripts: &[String],
        runs: &Runs,
        ask: Ask<'a>,
    ) -> Self {
        let mut real: HashMap<PathBuf, Vec<String>> = HashMap::new();
        for script in scripts {
            if let Ok(path) = std::fs::canonicalize(root.join(script)) {
                real.entry(path).or_default().push(script.clone());
            }
        }
        let parsed = |script: &String| {
            let bytes = std::fs::read(root.join(script)).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            let config = configured(&personal.configs, root, script)
                + &from_editor(personal.editor.as_deref(), root, script);
            let settings = config
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'));
            let mut lines = settings.clone().chain(text.lines().filter_map(directive));
            let is_silent = personal.has_options || lines.any(silences);
            let mut settings = named_paths(settings);
            settings.extend(personal.folders.iter().cloned());
            let parsed = Script {
                sourced: runs.get(script).map(|run| match run {
                    Some(paths) if !is_silent => paths.clone(),
                    _ => ask(script),
                }),
                settings,
                directives: named_paths(text.lines().filter_map(directive)),
            };
            (script.clone(), parsed)
        };
        let scripts = scripts.par_iter().map(parsed).collect();
        Self {
            ask,
            root: root.to_path_buf(),
            scripts,
            real,
            resolved: HashMap::new(),
        }
    }

    pub(super) fn of(&mut self, script: &str) -> BTreeSet<String> {
        let mut folders = BTreeSet::from([PathBuf::new()]);
        if let Some(checked) = self.scripts.get(script) {
            folders.extend(
                checked
                    .settings
                    .iter()
                    .map(|folder| from_script(script, folder)),
            );
        }
        loop {
            let reached = self.within(script, &folders);
            let read = reached.iter().map(String::as_str).chain([script]);
            let directives = read
                .filter_map(|script| self.scripts.get(script))
                .flat_map(|read| &read.directives)
                .map(|folder| from_script(script, folder));
            let known = folders.len();
            folders.extend(directives);
            if folders.len() == known {
                return reached;
            }
        }
    }

    fn within(&mut self, script: &str, folders: &BTreeSet<PathBuf>) -> BTreeSet<String> {
        let mut reached = BTreeSet::new();
        let mut queue = vec![script.to_owned()];
        while let Some(at) = queue.pop() {
            let Some(read) = self.scripts.get_mut(&at) else {
                continue;
            };
            let mut found = Vec::new();
            let sourced = read.sourced.get_or_insert_with(|| (self.ask)(&at));
            let paths = sourced.iter().map(|path| from_script(script, path));
            for path in paths.flat_map(|path| looked_up(&path, folders)) {
                let same = self
                    .resolved
                    .entry(path)
                    .or_insert_with_key(|path| resolve(&self.root, &self.real, path));
                found.extend(same.iter().cloned());
            }
            found.retain(|next| next != script && reached.insert(next.clone()));
            queue.append(&mut found);
        }
        reached
    }
}

pub(super) fn folders(personal: &Personal, root: &Path, script: &str, text: &str) -> Vec<String> {
    let config = configured(&personal.configs, root, script)
        + &from_editor(personal.editor.as_deref(), root, script);
    let settings = config
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'));
    let named = named_paths(settings.chain(text.lines().filter_map(directive)));
    named
        .iter()
        .chain(&personal.folders)
        .map(|folder| from_script(script, folder))
        .map(|folder| folder.to_string_lossy().replace('\\', "/"))
        .collect()
}

fn looked_up(path: &Path, folders: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let below: PathBuf = path
        .components()
        .filter(|part| !matches!(part, Component::RootDir | Component::Prefix(_)))
        .collect();
    let mut paths: Vec<PathBuf> = folders.iter().map(|folder| folder.join(&below)).collect();
    if path.has_root() {
        paths.push(path.to_path_buf());
    }
    paths
}

pub(super) fn not_followed(message: &str) -> Option<String> {
    let path = message.strip_prefix("Not following: ")?;
    let (path, _) = path.rsplit_once(" was not specified as input")?;
    Some(path.to_owned())
}

fn silences(line: &str) -> bool {
    line.split("disable=").skip(1).any(|codes| {
        let codes = codes.split_whitespace().next().unwrap_or("");
        let mut codes = codes.trim_matches(['"', '\'']).split(',');
        codes.any(|code| code == "all" || code.contains("1091") || code.contains('-'))
    }) || line.contains("external-sources")
}

pub(super) fn heard(text: &str) -> String {
    static DIRECTIVES: LazyLock<Regex> = LazyLock::new(|| compile(r"#[^\n]*?shellcheck[^\n]*"));
    static CODES: LazyLock<Regex> = LazyLock::new(|| compile(r"\bdisable=[^\s#]+"));
    let silent = |found: &Captures<'_>| {
        let directive = found.get(0).map_or("", |directive| directive.as_str());
        CODES.replace_all(directive, "disable=SC1000").into_owned()
    };
    DIRECTIVES.replace_all(text, silent).into_owned()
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
        .map(|value| {
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let named = quote.map_or_else(
                || value.split_whitespace().next(),
                |quote| value.split(quote).nth(1),
            );
            named.unwrap_or("").to_owned()
        })
        .collect()
}

fn configured(personal: &[PathBuf], root: &Path, script: &str) -> String {
    let script = root.join(script);
    let near = script.ancestors().skip(1);
    let config = near
        .flat_map(|dir| [".shellcheckrc", "shellcheckrc"].map(|name| dir.join(name)))
        .chain(personal.iter().cloned())
        .find(|path| path.is_file())
        .and_then(|path| std::fs::read(path).ok())
        .unwrap_or_default();
    String::from_utf8_lossy(&config).into_owned()
}

fn from_editor(personal: Option<&Path>, root: &Path, script: &str) -> String {
    let script = root.join(script);
    let near = script.ancestors().skip(1);
    let near = near.map(|dir| dir.join(".editorconfig"));
    let mut settings = Vec::new();
    for path in near.chain(personal.map(Path::to_path_buf)) {
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(path).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let mut is_topmost = false;
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let (name, value) = (name.trim().to_lowercase(), value.trim());
            is_topmost |= name == "root" && value.eq_ignore_ascii_case("true");
            if let Some(name) = name.strip_prefix("shellcheck.") {
                let value = value.trim_matches('"');
                settings.push(format!("\n{name}=\"{value}\""));
            }
        }
        if is_topmost {
            break;
        }
    }
    settings.concat()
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

fn directive(line: &str) -> Option<&str> {
    let (_, comment) = line.split_once('#')?;
    comment.split_once("shellcheck").map(|(_, rest)| rest)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Personal, Runs, Sources, heard, not_followed, option_paths};

    fn written(root: &Path, scripts: &[(&str, &str)]) -> Vec<String> {
        for (name, text) in scripts {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let names = scripts.iter().map(|(name, _)| (*name).to_owned());
        names
            .filter(|name| !name.ends_with("shellcheckrc") && !name.ends_with(".editorconfig"))
            .collect()
    }

    fn reached_in(root: &Path, scripts: &[(&str, &str)], script: &str) -> Vec<String> {
        let names = written(root, scripts);
        let ask = |script: &str| {
            let text = std::fs::read_to_string(root.join(script)).unwrap();
            let paths = text.lines().filter_map(|line| line.strip_prefix(". "));
            paths.map(str::to_owned).collect()
        };
        let personal = Personal::default();
        let mut sources = Sources::with(&personal, root, &names, &Runs::new(), &ask);
        Vec::from_iter(sources.of(script))
    }

    fn reached(scripts: &[(&str, &str)], script: &str) -> Vec<String> {
        reached_in(tempfile::tempdir().unwrap().path(), scripts, script)
    }

    #[test]
    fn a_path_is_looked_up_from_the_project_root() {
        for (path, expected) in [
            ("./lib/a.sh", &["lib/a.sh"][..]),
            ("lib/a.sh", &["lib/a.sh"]),
            (".//lib//a.sh", &["lib/a.sh"]),
            ("./lib/../lib/a.sh", &["lib/a.sh"]),
            ("./missing/../lib/a.sh", &[]),
            ("/lib/a.sh", &["lib/a.sh"]),
            ("x/a.sh", &[]),
            ("a b.sh", &["a b.sh"]),
            ("SCRIPTDIR/lib/a.sh", &["lib/a.sh"]),
        ] {
            let text = format!(". {path}");
            let scripts = [
                ("run.sh", text.as_str()),
                ("lib/a.sh", ""),
                ("a.sh", ""),
                ("a b.sh", ""),
            ];
            assert_eq!(reached(&scripts, "run.sh"), expected, "{path}");
        }
        let dir = tempfile::tempdir().unwrap();
        let scripts = [("a.sh", ". ./../proj/v.sh"), ("v.sh", "")];
        assert_eq!(
            reached_in(&dir.path().join("proj"), &scripts, "a.sh"),
            ["v.sh"]
        );
    }

    #[test]
    fn shellcheck_is_asked_only_about_scripts_that_silence_its_note() {
        let dir = tempfile::tempdir().unwrap();
        let names = written(
            dir.path(),
            &[
                ("a.sh", ""),
                (
                    "b.sh",
                    "# shellcheck disable=SC2034,SC2086 # non-exported, for all",
                ),
                ("c.sh", "# shellcheck disable=SC2034,SC1091"),
                ("d.sh", "# shellcheck disable=SC1000-SC1999"),
                ("e.sh", "x=1 # shellcheck disable=all"),
                ("f.sh", "# shellcheck disable=SC2034 disable=SC1091"),
                ("heavy.sh", ""),
                ("other.sh", ""),
                ("v.sh", ""),
                ("w.sh", ""),
            ],
        );
        let ask = |_: &str| vec!["w.sh".to_owned()];
        let heard = Some(vec!["v.sh".to_owned()]);
        let mut runs: Runs = ["a.sh", "b.sh", "c.sh", "d.sh", "e.sh", "f.sh"]
            .map(|name| (name.to_owned(), heard.clone()))
            .into();
        drop(runs.insert("heavy.sh".to_owned(), None));
        let personal = Personal::default();
        let mut sources = Sources::with(&personal, dir.path(), &names, &runs, &ask);
        let mut all = |script: &str| Vec::from_iter(sources.of(script));
        for script in ["a.sh", "b.sh"] {
            assert_eq!(all(script), ["v.sh", "w.sh"], "{script}");
        }
        for script in ["c.sh", "d.sh", "e.sh", "f.sh", "heavy.sh", "other.sh"] {
            assert_eq!(all(script), ["w.sh"], "{script}");
        }
    }

    #[test]
    fn a_question_to_shellcheck_silences_nothing_that_matters() {
        for (text, expected) in [
            (
                "# shellcheck disable=SC1091,SC2034 source=a.sh\n",
                "# shellcheck disable=SC1000 source=a.sh\n",
            ),
            (
                "  #shellcheck source=a.sh disable=all\r\n. x\n",
                "  #shellcheck source=a.sh disable=SC1000\r\n. x\n",
            ),
            (
                "# shellcheck disable=SC1091 source=a.sh disable=all\n",
                "# shellcheck disable=SC1000 source=a.sh disable=SC1000\n",
            ),
            ("cmd --disable=all\n", "cmd --disable=all\n"),
        ] {
            assert_eq!(heard(text), expected);
        }
        for (message, path) in [
            (
                "Not following: ./a: b.sh was not specified as input (see shellcheck -x).",
                Some("./a: b.sh"),
            ),
            ("Not following: a.sh: openBinaryFile: does not exist", None),
            ("foo appears unused.", None),
        ] {
            assert_eq!(not_followed(message).as_deref(), path);
        }
    }

    #[test]
    fn a_source_path_says_where_a_name_is_looked_up() {
        let heavy = ("lib/v.sh", "");
        let other = ("other/v.sh", "");
        let rc = |text| (".shellcheckrc", text);
        let plain = ("bin/a.sh", ". v.sh");
        let editor = |text| (".editorconfig", text);
        for (scripts, expected) in [
            (vec![plain], &[][..]),
            (vec![rc("source-path=lib\n"), plain], &["lib/v.sh"][..]),
            (vec![rc("source-path=\"lib\"\r\n"), plain], &["lib/v.sh"]),
            (
                vec![rc("source-path=SCRIPTDIR/../lib"), plain],
                &["lib/v.sh"],
            ),
            (
                vec![rc("source-path=lib"), ("bin/a.sh", ". /v.sh")],
                &["lib/v.sh"],
            ),
            (
                vec![editor("[*]\r\nshellcheck.source-path = lib\r\n"), plain],
                &["lib/v.sh"],
            ),
            (
                vec![
                    editor("[*]\nshellcheck.source-path=other\n"),
                    (
                        "bin/.editorconfig",
                        "root = true\n[*]\nshellcheck.source-path=\"lib\"",
                    ),
                    plain,
                ],
                &["lib/v.sh"],
            ),
            (vec![editor("[*]\nsource-path=lib\n"), plain], &[]),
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
            ("b.sh", ". ./c.sh\n. ./a.sh"),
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
