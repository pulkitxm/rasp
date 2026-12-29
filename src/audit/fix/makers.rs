use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::{NoExpand, Regex};

use super::programs::{Program, Shared};
use super::sources::only_for_tests;
use super::written::{Written, ends_like_a_page};
use crate::audit::discover::relative;

const READERS: [&str; 26] = [
    "browser-sync",
    "cd",
    "cspell",
    "deploy",
    "docker",
    "echo",
    "eslint",
    "firebase",
    "gh-pages",
    "git",
    "html-validate",
    "htmlhint",
    "http-server",
    "http.server",
    "lighthouse",
    "linkinator",
    "live-server",
    "mkdir",
    "netlify",
    "prettier",
    "rasp",
    "serve",
    "surge",
    "test",
    "vercel",
    "wrangler",
];

const ONLY_ASSETS: [&str; 14] = [
    "babel",
    "esbuild",
    "imagemin",
    "lessc",
    "postcss",
    "purgecss",
    "rollup",
    "sass",
    "svgo",
    "swc",
    "tailwind",
    "tailwindcss",
    "tsc",
    "tsup",
];

const COPIES: [&str; 9] = [
    "copy-item",
    "copyfiles",
    "cp",
    "cpx",
    "install",
    "mv",
    "ncp",
    "rsync",
    "xcopy",
];

fn one_of_each(script: &str) -> Cow<'_, str> {
    static CHOICE: OnceLock<Option<Regex>> = OnceLock::new();
    CHOICE
        .get_or_init(|| Regex::new(r"([^\s${}]?)\{([^\s${},]*)(?:,([^\s${},]*))+\}").ok())
        .as_ref()
        .map_or(Cow::Borrowed(script), |choice| {
            choice.replace_all(script, |found: &regex::Captures<'_>| {
                let all = found.get(0).map_or("", |all| all.as_str());
                let page = ["html", "htm"].into_iter().find(|page| all.contains(page));
                let first = found.get(2).map_or("", |first| first.as_str());
                let before = found.get(1).map_or("", |before| before.as_str());
                format!("{before}{}", page.unwrap_or(first))
            })
        })
}

fn words(command: &str) -> Vec<&str> {
    command
        .split(|c: char| !(c.is_alphanumeric() || "/\\_-.:*?${}()%".contains(c)))
        .map(|word| {
            let word = word.trim_start_matches('(');
            if word.contains('(') {
                word
            } else {
                word.trim_end_matches(')')
            }
        })
        .filter(|word| !word.trim_matches('\\').is_empty())
        .collect()
}

fn builds(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    ["build", "compile", "export", "gen", "render"]
        .iter()
        .any(|part| lower.contains(part))
}

fn is_about_something_else(word: &str) -> bool {
    const ELSE: [&str; 32] = [
        "asset",
        "check",
        "compress",
        "css",
        "feed",
        "font",
        "gzip",
        "icon",
        "image",
        "img",
        "index",
        "inject",
        "link",
        "lint",
        "manifest",
        "map",
        "minif",
        "optim",
        "pagefind",
        "pdf",
        "precache",
        "purge",
        "robots",
        "rss",
        "screenshot",
        "search",
        "serve",
        "sitemap",
        "spell",
        "stamp",
        "tar",
        "zip",
    ];
    let lower = word.to_ascii_lowercase();
    ELSE.iter().any(|part| lower.contains(part))
}

fn holds_a_site(word: &str) -> bool {
    const SITES: [&str; 11] = [
        "_site",
        "build",
        "dist",
        "docs",
        "generated",
        "html",
        "out",
        "output",
        "public",
        "site",
        "www",
    ];
    let name = word
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next();
    name.is_some_and(|name| SITES.contains(&name))
}

fn may_be_a_page(word: &str) -> bool {
    Path::new(word).extension().is_none_or(|extension| {
        ["*", "htm", "html"]
            .iter()
            .any(|page| extension.eq_ignore_ascii_case(page))
    })
}

fn is_flag(word: &str) -> bool {
    word.starts_with('-') || (word.starts_with('/') && word.len() == 2)
}

struct Command<'a> {
    text: &'a str,
    words: Vec<&'a str>,
    inside: &'a str,
}

impl<'a> Command<'a> {
    fn new(text: &'a str, inside: &'a str) -> Self {
        Self {
            text,
            words: words(text),
            inside,
        }
    }

    fn has(&self, names: &[&str]) -> bool {
        self.words
            .iter()
            .any(|word| names.iter().any(|name| word.eq_ignore_ascii_case(name)))
    }

    fn path(&self, raw: &str) -> Option<Written> {
        if self.inside.is_empty() || raw.starts_with(['/', '$', '%']) {
            Written::read(raw, false)
        } else {
            Written::read(&format!("{}/{raw}", self.inside), false)
        }
    }

    fn pages(&self) -> Vec<Written> {
        static TO: OnceLock<Option<Regex>> = OnceLock::new();
        let to = TO.get_or_init(|| Regex::new(r#">\s*["']?([^\s"';|&<>]+)"#).ok());
        let after_tee = self
            .words
            .iter()
            .skip_while(|word| {
                !["out-file", "set-content", "tee"]
                    .iter()
                    .any(|name| word.eq_ignore_ascii_case(name))
            })
            .copied();
        to.iter()
            .flat_map(|to| to.captures_iter(self.text))
            .filter_map(|found| Some(found.get(1)?.as_str()))
            .chain(after_tee)
            .chain(self.flagged())
            .filter(|raw| ends_like_a_page(raw))
            .filter_map(|raw| self.path(raw))
            .collect()
    }

    fn flagged(&self) -> impl Iterator<Item = &'a str> {
        const OUT: [&str; 18] = [
            "--coverage-directory",
            "--dest",
            "--destination",
            "--dist",
            "--dist-dir",
            "--into",
            "--out",
            "--out-dir",
            "--outdir",
            "--outfile",
            "--output",
            "--output-dir",
            "--output-path",
            "--report-dir",
            "--site-dir",
            "-d",
            "-o",
            "build_path",
        ];
        const SET_FOR_A_COMMAND: [&str; 3] = ["out", "out_dir", "output_dir"];
        let more = self.words.len() > 2;
        self.words
            .iter()
            .zip(self.words.iter().skip(1))
            .filter(move |(raw, _)| {
                let flag = raw.to_ascii_lowercase();
                **raw == "-P"
                    || OUT.contains(&flag.as_str())
                    || (more && SET_FOR_A_COMMAND.contains(&flag.as_str()))
            })
            .map(|(_, raw)| *raw)
    }

    fn copied(&self) -> Option<Written> {
        let copy = self
            .words
            .iter()
            .position(|word| COPIES.iter().any(|name| word.eq_ignore_ascii_case(name)))?;
        let mut given: Vec<&str> = self
            .words
            .iter()
            .skip(copy + 1)
            .filter(|word| !is_flag(word))
            .copied()
            .collect();
        let raw = given.pop()?;
        let mut to = self.path(raw)?;
        let folder = |path: &Written| Path::new(&path.path).parent().map(Path::to_path_buf);
        let beside = |from: &&str| {
            self.path(from).is_some_and(|from| {
                if to.is_page() {
                    folder(&from) == folder(&to)
                } else {
                    from.path == to.path
                }
            })
        };
        if given.iter().any(beside) || !given.iter().any(|from| may_be_a_page(from)) {
            return None;
        }
        let adds = ["copy-item", "cp", "rsync"]
            .iter()
            .any(|name| self.has(&[name]));
        if adds && !to.is_page() {
            let whole = given.iter().any(|from| {
                holds_a_site(from)
                    || from.ends_with(['/', '.', '*'])
                    || (Path::new(from).extension().is_some() && may_be_a_page(from))
            });
            if !whole {
                let deep = self
                    .words
                    .iter()
                    .any(|word| word.starts_with('-') && word.contains(['r', 'R', 'a']));
                let from = given.iter().find(|from| may_be_a_page(from))?;
                let name = from.rsplit(['/', '\\']).next()?;
                to = Written::read(&format!("{raw}/{name}"), to.loose).filter(|_| deep)?;
            }
        }
        Some(to)
    }

    fn written(&self, named_build: bool) -> Vec<Written> {
        let mut found = self.pages();
        let asks = self
            .text
            .split_whitespace()
            .any(|word| matches!(word, "[" | "[["));
        if asks || self.has(&READERS) || self.has(&ONLY_ASSETS) {
            return found;
        }
        if self.has(&["del-cli", "rimraf", "rm"]) {
            found.extend(
                self.words
                    .iter()
                    .skip_while(|word| !["del-cli", "rimraf", "rm"].contains(word))
                    .skip(1)
                    .filter(|word| !is_flag(word))
                    .filter_map(|word| self.path(word))
                    .filter(|path| !path.is_page()),
            );
            return found;
        }
        found.extend(self.flagged().filter_map(|raw| self.path(raw)));
        if self.has(&COPIES) {
            found.extend(self.copied());
            return found;
        }
        let given: Vec<&str> = self
            .words
            .iter()
            .filter(|word| !is_flag(word))
            .copied()
            .collect();
        if let Some(at) = given.iter().position(|word| *word == "sphinx-build") {
            found.extend(given.get(at + 2).and_then(|raw| self.path(raw)));
        }
        if let [.., before, last] = self.words.as_slice()
            && !is_flag(before)
            && !is_flag(last)
            && !self.has(&["make", "run"])
            && (named_build || self.words.iter().rev().skip(1).any(|word| builds(word)))
            && !self
                .words
                .iter()
                .rev()
                .skip(1)
                .any(|word| is_about_something_else(word))
        {
            found.extend(self.path(last).filter(|path| !path.is_page()));
        }
        found
    }
}

fn targets(line: &str) -> Option<Vec<Written>> {
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let (targets, rest) = line.split_once(':')?;
    let is_rule = !rest.starts_with(['=', '/']) && targets.split_whitespace().any(ends_like_a_page);
    is_rule.then(|| {
        targets
            .split_whitespace()
            .filter(|target| ends_like_a_page(target))
            .filter_map(|target| Written::read(target, false))
            .collect()
    })
}

pub(super) fn written_by(script: &str, named_build: bool) -> Vec<Written> {
    const EDITORS: [&str; 4] = ["awk", "perl", "sed", "tidy"];
    const DEEPEST: usize = 200;
    let script = with_variables(script);
    let script = one_of_each(&script);
    let mut found = Vec::new();
    let mut edited = BTreeSet::new();
    let mut stays_in = String::new();
    for line in script.lines() {
        if let Some(pages) = targets(line) {
            found.extend(pages);
            continue;
        }
        let line = line.trim();
        if line.starts_with('#') || line.starts_with(".PHONY") {
            continue;
        }
        let mut inside = stays_in.clone();
        let alone = !line.contains(['&', ';', '|']);
        for text in line.split(['&', '|', ';']) {
            let command = Command::new(text, &inside);
            if let Some(to) = command
                .words
                .iter()
                .position(|word| *word == "cd")
                .and_then(|at| command.words.get(at + 1))
            {
                inside = if to.starts_with('/')
                    || inside.len() > DEEPEST
                    || Written::read(to, false).is_none()
                {
                    "$elsewhere".to_owned()
                } else if inside.is_empty() {
                    (*to).to_owned()
                } else {
                    format!("{inside}/{to}")
                };
                if alone {
                    stays_in.clone_from(&inside);
                }
                continue;
            }
            if command
                .words
                .first()
                .is_some_and(|first| EDITORS.contains(first))
            {
                let read = text.split('>').next().unwrap_or_default();
                edited.extend(
                    words(read)
                        .into_iter()
                        .filter(|word| ends_like_a_page(word))
                        .filter_map(|word| command.path(word)),
                );
            }
            found.extend(command.written(named_build));
        }
    }
    found.retain(|path| !edited.contains(path));
    found
}

fn is_yaml(name: &str) -> bool {
    matches!(
        name.rsplit_once('.').map(|(_, extension)| extension),
        Some("yaml" | "yml")
    )
}

fn without_labels<'a>(name: &str, text: &'a str) -> Cow<'a, str> {
    static KEY: OnceLock<Option<Regex>> = OnceLock::new();
    static RULE: OnceLock<Option<Regex>> = OnceLock::new();
    const RUN: [&str; 9] = [
        "after_script",
        "before_script",
        "cmd",
        "cmds",
        "command",
        "commands",
        "deploy",
        "run",
        "script",
    ];
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let yaml = is_yaml(name);
    let recipe = name.contains("makefile") || name.contains("justfile") || extension == "mk";
    let is_label = |line: &str| {
        if yaml {
            KEY.get_or_init(|| Regex::new(r"^\s*(?:-\s+)?([\w-]+):(?:\s|$)").ok())
                .as_ref()
                .and_then(|key| key.captures(line)?.get(1))
                .is_some_and(|key| !RUN.contains(&key.as_str()))
        } else {
            recipe
                && !line.contains(".htm")
                && RULE
                    .get_or_init(|| Regex::new(r"^[^\s#=][^#=]*::?(?:[^=]|$)").ok())
                    .as_ref()
                    .is_some_and(|rule| rule.is_match(line))
        }
    };
    if !yaml && !recipe {
        return Cow::Borrowed(text);
    }
    let lines = text.lines().filter(|line| !is_label(line));
    Cow::Owned(lines.collect::<Vec<_>>().join("\n"))
}

fn with_variables(script: &str) -> String {
    static SET: OnceLock<Option<Regex>> = OnceLock::new();
    let set = SET.get_or_init(|| {
        Regex::new(
            r#"(?m)^[ \t]*(?:export[ \t]+)?([A-Za-z_]\w*)[ \t]*[:?]?=[ \t]*["']?([^\s"'#]+)["']?[ \t]*$"#,
        )
        .ok()
    });
    let most = script.len() * 4 + 10_000;
    let mut out = script.to_owned();
    for _ in 0..2 {
        let known: Vec<(String, String)> = set
            .iter()
            .flat_map(|set| set.captures_iter(&out))
            .filter_map(|found| {
                Some((
                    found.get(1)?.as_str().to_owned(),
                    found.get(2)?.as_str().to_owned(),
                ))
            })
            .take(200)
            .collect();
        for (name, value) in known {
            if value.contains(&format!("${name}")) {
                continue;
            }
            let name = regex::escape(&name);
            let Ok(used) = Regex::new(&format!(r"\$(?:\{{{name}\}}|\({name}\)|{name}\b)")) else {
                continue;
            };
            if out.len() + used.find_iter(&out).count() * value.len() <= most {
                out = used.replace_all(&out, NoExpand(&value)).into_owned();
            }
        }
    }
    out
}

fn package_scripts(text: &str) -> Vec<(String, String)> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    ["scripts", "tasks"]
        .into_iter()
        .filter_map(|key| json.get(key)?.as_object())
        .flatten()
        .flat_map(|(name, value)| {
            let lines = value
                .as_array()
                .map_or_else(|| vec![value], |lines| lines.iter().collect());
            lines
                .into_iter()
                .filter_map(|line| Some((name.clone(), line.as_str()?.to_owned())))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn toml_scripts(text: &str) -> Vec<(String, String)> {
    fn walk(value: &toml::Value, tasks: Option<&str>, out: &mut Vec<(String, String)>) {
        match value {
            toml::Value::String(line) => {
                if let Some(name) = tasks {
                    out.push((name.to_owned(), line.clone()));
                }
            }
            toml::Value::Array(all) => all.iter().for_each(|value| walk(value, tasks, out)),
            toml::Value::Table(table) => {
                for (name, value) in table {
                    let below = matches!(name.as_str(), "scripts" | "tasks");
                    let named = match tasks {
                        Some("") => Some(name.as_str()),
                        None if below => Some(""),
                        known => known,
                    };
                    walk(value, named, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(table) = text.parse::<toml::Table>() {
        walk(&toml::Value::Table(table), None, &mut out);
    }
    out
}

fn settings(text: &str) -> Vec<Written> {
    static QUOTED: OnceLock<Option<Regex>> = OnceLock::new();
    static PLAIN: OnceLock<Option<Regex>> = OnceLock::new();
    let quoted = QUOTED.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)(?:\b|_)(?:out(?:put)?(?:[_-]?(?:dir(?:ectory)?|file|folder|path))?",
            r"|(?:build|dist|publish|site)[_-]?dir|dest(?:ination)?(?:[_-]?dir(?:ectory)?)?",
            r#"|publishing-directory)["'\]]*\s*(?:[:=]|\s)\s*(?:[\w.]+\([^()"'`\n]*)?["'`]([^"'`\n]+)["'`]"#,
        ))
        .ok()
    });
    let plain = PLAIN.get_or_init(|| {
        Regex::new(concat!(
            r"(?im)^\s*(?:html_output|out(?:put)?[_-]?dir(?:ectory)?",
            r#"|(?:build|dist|publish|site)[_-]?dir|destination)\s*[:=]\s*([^\s"'`#]+)\s*$"#,
        ))
        .ok()
    });
    captured([quoted, plain], text)
}

fn captured<const N: usize>(patterns: [&Option<Regex>; N], text: &str) -> Vec<Written> {
    patterns
        .into_iter()
        .flatten()
        .flat_map(|pattern| pattern.captures_iter(text))
        .filter_map(|found| Written::read(found.get(1)?.as_str(), false))
        .collect()
}

fn given_as_output(code: &str) -> Vec<Written> {
    static GIVEN: OnceLock<Option<Regex>> = OnceLock::new();
    captured(
        [GIVEN.get_or_init(|| {
            Regex::new(concat!(
                r"[(,]\s*(?:out|output_?)(?:dir(?:ectory)?|file|folder|path)",
                r#"\s*=\s*(?:[\w.]+\()?["']([^"'\n]+)["']"#,
            ))
            .ok()
        })],
        code,
    )
}

fn pages_as_keys(text: &str) -> Vec<Written> {
    static KEY: OnceLock<Option<Regex>> = OnceLock::new();
    captured(
        [KEY.get_or_init(|| Regex::new(r#"["'`]([^"'`\n]*\.html?)["'`]\s*:"#).ok())],
        text,
    )
}

fn webpack_path(text: &str) -> Vec<Written> {
    static PATH: OnceLock<Option<Regex>> = OnceLock::new();
    captured(
        [PATH.get_or_init(|| {
            Regex::new(r#"\bpath["']?\s*:\s*[^"'`\n]*["'`]([^"'`\n]+)["'`]"#).ok()
        })],
        text,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Scripts,
    Toml,
    Shell,
    Config,
    Program,
}

fn role(name: &str) -> Option<Role> {
    const ASSETS: [&str; 12] = [
        "babel", "esbuild", "eslint", "jsconfig", "postcss", "prettier", "rollup", "tailwind",
        "tsconfig", "tsup", "vitest", "webpack",
    ];
    const CONFIGS: [&str; 6] = [
        "conf",
        "eleventy",
        "gruntfile",
        "gulpfile",
        "jsdoc",
        "typedoc",
    ];
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let any = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    let config = any(&CONFIGS);
    if config && any(&ASSETS) {
        return None;
    }
    Some(match extension {
        _ if matches!(
            name,
            "composer.json" | "deno.json" | "deno.jsonc" | "package.json"
        ) =>
        {
            Role::Scripts
        }
        _ if matches!(name, "gnumakefile" | "justfile" | "makefile") => Role::Shell,
        "bash" | "bat" | "env" | "mk" | "ps1" | "sh" | "yaml" | "yml" | "zsh" => Role::Shell,
        _ if name.starts_with(".env") => Role::Shell,
        "toml" => Role::Toml,
        "cjs" | "js" | "json" | "mjs" | "mts" | "py" | "ts" if config => Role::Config,
        "cjs" | "cs" | "cts" | "go" | "java" | "js" | "kt" | "lua" | "mjs" | "mts" | "php"
        | "pl" | "py" | "rb" | "rs" | "ts" => Role::Program,
        "el" | "hs" | "r" => Role::Config,
        _ if name == "doxyfile" => Role::Config,
        _ if name == "rakefile" => Role::Program,
        _ => return None,
    })
}

fn said_role(text: &str) -> Option<Role> {
    let first = text.lines().next().filter(|line| line.starts_with("#!"))?;
    let says = |names: &[&str]| names.iter().any(|name| first.contains(name));
    if says(&["bun", "deno", "node", "perl", "php", "python", "ruby"]) {
        Some(Role::Program)
    } else {
        first.contains("sh").then_some(Role::Shell)
    }
}

struct Source {
    role: Role,
    name: String,
    text: String,
    is_workflow: bool,
    may_write: bool,
}

fn read_small(path: &Path) -> Option<String> {
    const LARGEST: u64 = 1_000_000;
    if std::fs::metadata(path).ok()?.len() > LARGEST {
        return None;
    }
    Some(
        rasp_write::read_disk_to_string(path)
            .ok()?
            .replace("\r\n", "\n"),
    )
}

fn cannot_write(name: &str, text: &str) -> bool {
    const WAYS: [&str; 14] = [
        "'fs",
        "\"fs",
        "Bun.",
        "Deno.",
        "child_process",
        "createWriteStream",
        "execSync",
        "execa",
        "gulp",
        "etalsmith",
        "node:fs",
        "outputFile",
        "shelljs",
        "writeFile",
    ];
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    matches!(extension, "cjs" | "cts" | "js" | "mjs" | "mts" | "ts")
        && !WAYS.iter().any(|way| text.contains(way))
}

impl Source {
    fn read(path: &Path, shown: &str) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        if only_for_tests(shown) {
            return None;
        }
        let known = role(&name);
        if known.is_none() && name.contains('.') {
            return None;
        }
        let text = read_small(path)?;
        let role = known.or_else(|| said_role(&text))?;
        let may_write = role != Role::Program || !cannot_write(&name, &text);
        Some(Self {
            role,
            name,
            text,
            is_workflow: shown.contains(".github/") || shown.contains(".circleci/"),
            may_write,
        })
    }

    const fn is_program(&self) -> bool {
        matches!(self.role, Role::Config | Role::Program)
    }

    fn runs_beside_itself(&self) -> bool {
        matches!(self.role, Role::Config | Role::Scripts | Role::Toml)
            || self.name.contains("makefile")
    }

    fn written(&self) -> Vec<Written> {
        let named = |scripts: Vec<(String, String)>| {
            scripts
                .iter()
                .flat_map(|(name, script)| {
                    written_by(script, builds(name) && !is_about_something_else(name))
                })
                .collect::<Vec<_>>()
        };
        let mut found = match self.role {
            Role::Scripts => named(package_scripts(&self.text)),
            Role::Toml => named(toml_scripts(&self.text)),
            Role::Shell => written_by(&without_labels(&self.name, &self.text), false),
            Role::Config | Role::Program => Vec::new(),
        };
        if !matches!(self.role, Role::Program | Role::Shell)
            || (is_yaml(&self.name) && !self.is_workflow)
            || self.text.contains("FREEZER_DESTINATION")
        {
            found.extend(settings(&self.text));
        }
        if self.role == Role::Program {
            found.extend(given_as_output(&self.text));
        }
        if self.name.contains("gruntfile") {
            found.extend(pages_as_keys(&self.text));
        }
        found
    }
}

pub(super) fn names_as_output(dir: &Path, config: &str, folder: &Path) -> bool {
    let read = |name: &str| read_small(&dir.join(name)).unwrap_or_default();
    let text = read(config);
    let mut found = settings(&text);
    if config.contains("webpack") {
        found.extend(webpack_path(&text));
    }
    for (name, script) in package_scripts(&read("package.json")) {
        found.extend(written_by(&script, builds(&name)));
    }
    found
        .iter()
        .filter_map(|written| written.below(dir))
        .any(|to| folder.starts_with(to))
}

pub(super) struct Place<'a> {
    pub(super) root: &'a Path,
    pub(super) top: &'a Path,
    pub(super) folder: &'a Path,
}

impl Place<'_> {
    fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = crate::engine::walk(&[self.root.to_path_buf()], true)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .collect();
        let workflows = self.top.join(".github").join("workflows");
        let above = self
            .root
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(self.top));
        for dir in above.chain([workflows.as_path()]) {
            files.extend(
                std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path()),
            );
        }
        files.sort();
        files.dedup();
        files
    }

    fn runs_in<'a>(&'a self, path: &'a Path) -> Vec<&'a Path> {
        const PROJECT: [&str; 11] = [
            "Cargo.toml",
            "GNUmakefile",
            "Gemfile",
            "Makefile",
            "composer.json",
            "deno.json",
            "go.mod",
            "makefile",
            "package.json",
            "pyproject.toml",
            "requirements.txt",
        ];
        let mut found = Vec::new();
        for dir in path.ancestors().skip(1) {
            found.push(dir);
            let is_project = || PROJECT.iter().any(|name| dir.join(name).is_file());
            if dir == self.top || dir == self.root || is_project() {
                break;
            }
        }
        found
    }

    fn reached(&self, source: &Source, path: &Path, written: &Written) -> BTreeSet<PathBuf> {
        let runs_in = self.runs_in(path);
        let own = path.parent().into_iter();
        let ends = runs_in.last().copied().into_iter();
        let everywhere = [self.root, self.top].into_iter();
        let bases: Vec<&Path> = if source.is_workflow {
            everywhere.collect()
        } else if source.runs_beside_itself() && !written.loose {
            let hidden = own
                .clone()
                .filter(|dir| {
                    dir.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
                })
                .filter_map(Path::parent);
            own.clone().chain(hidden).collect()
        } else if written.up > 0 {
            own.chain(ends).collect()
        } else if written.loose {
            runs_in.iter().copied().chain(everywhere).collect()
        } else {
            runs_in
        };
        bases
            .into_iter()
            .filter_map(|base| written.below(base))
            .collect()
    }
}

#[derive(Debug, Default)]
pub(super) struct Makers {
    pub(super) whole: Option<String>,
    pub(super) parts: BTreeMap<PathBuf, String>,
}

impl Makers {
    pub(super) fn of(place: &Place<'_>) -> Self {
        const LARGEST_LIST: usize = 5_000;
        let mut found = Self::default();
        let mut shared = Shared::default();
        let mut programs = Vec::new();
        for path in place.files() {
            let shown = relative(&path, place.root);
            let Some(source) = Source::read(&path, &shown) else {
                continue;
            };
            let only_names = source.is_program() && !source.may_write;
            if only_names
                && (path.starts_with(place.folder)
                    || source.text.len() > LARGEST_LIST
                    || !source.text.contains("export"))
            {
                continue;
            }
            if source.may_write {
                found.add(place, &source, &path, source.written());
            }
            if source.is_program() {
                let program = Program::read(&source.text);
                if source.may_write {
                    found.add(place, &source, &path, program.written());
                }
                shared.add(&path, program.exports());
                if source.may_write && program.takes_names() {
                    programs.push((path, shown));
                }
            }
        }
        if !shared.is_empty() {
            for (path, shown) in programs {
                if let Some(source) = Source::read(&path, &shown) {
                    let written = Program::read(&source.text).written_with(&shared);
                    found.add(place, &source, &path, written);
                }
            }
        }
        found
    }

    fn add(&mut self, place: &Place<'_>, source: &Source, path: &Path, written: Vec<Written>) {
        let shown = relative(path, place.root);
        let written: BTreeSet<Written> = written.into_iter().collect();
        for written in written.iter().filter(|it| !it.is_page_of_any_folder()) {
            for to in place.reached(source, path, written) {
                let beside = written.is_page() && to.parent() == Some(place.folder);
                let around =
                    place.folder.starts_with(&to) && to != place.root && to.starts_with(place.root);
                if around || (beside && place.folder != place.root) {
                    _ = self.whole.get_or_insert_with(|| shown.clone());
                } else if to.starts_with(place.folder) && to != place.folder {
                    let part = match to.parent() {
                        Some(parent) if written.is_page() && !beside => parent.to_path_buf(),
                        _ => to,
                    };
                    _ = self
                        .parts
                        .entry(part)
                        .or_insert_with(|| format!("{shown} writes the file"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        given_as_output, pages_as_keys, role, settings, with_variables, without_labels, written_by,
    };
    use crate::audit::fix::written::reaches;

    fn writes_to(script: &str, folder: &str, named: bool) -> bool {
        reaches(&written_by(script, named), folder)
    }

    #[test]
    fn settings_of_asset_tools_say_nothing_about_pages() {
        for name in ["esbuild.config.mjs", "tsconfig.json", "postcss.config.js"] {
            assert_eq!(role(name), None, "{name}");
        }
    }

    #[test]
    fn commands_that_write_the_folder() {
        for (script, named) in [
            ("node build.js docs", false),
            ("node make.js docs", true),
            ("pandoc a.md -o docs/index.html", false),
            ("typedoc --out docs src", false),
            ("eleventy --output=./docs", false),
            ("mkdocs build -d docs", false),
            ("rm -rf docs && mkdir docs", false),
            ("rm -f docs/*.html", false),
            ("rm -rf docs/*", false),
            ("cp -r build docs", false),
            ("cp src/{index,about}.html docs/", false),
            ("marked a.md | Out-File docs/index.html", false),
            ("Set-Content -Path docs/index.html -Value $x", false),
            ("BUILD_PATH=./docs react-scripts build", true),
            ("cross-env BUILD_PATH=docs react-scripts build", true),
            ("asciidoctor -D docs src/*.adoc", false),
            ("wget --mirror -P docs http://localhost:8000", false),
            ("sphinx-build source docs -E -q", false),
            ("xcopy /E /Y dist docs", false),
            ("Copy-Item -Recurse dist\\* docs", false),
            ("cd docs\npython3 ../gen.py > index.html", false),
            ("docs/%.html: src/%.md\n\tpandoc $< -o $@", false),
            ("cp build/*.html docs/", false),
            ("cp -r build/* docs/", false),
            ("rsync -a build/ docs/", false),
            ("cp -r public/. docs", false),
            ("cp page.html docs", false),
            ("cat a.in > ../docs/index.html", false),
            ("OUT=docs\npandoc a.md -o \"$OUT/index.html\"", false),
            ("OUT := docs\nall:\n\tcat a > $(OUT)/index.html", false),
            ("docs/index.html: a.in\n\tcat a.in > $@", false),
            (
                "OUT_DIR=\"docs\"\npython3 render.py plants.csv \"$OUT_DIR\"",
                false,
            ),
            ("site:\n\tcd docs && python3 ../gen.py > index.html", false),
            ("python3 gen.py --output docs", false),
        ] {
            assert!(writes_to(script, "docs", named), "{script}");
        }
    }

    #[test]
    fn commands_that_only_read_the_folder() {
        for (script, named) in [
            ("aws s3 sync docs s3://b --delete", false),
            ("pa11y-ci docs", false),
            ("lychee docs", false),
            ("find docs -name *.html | xargs tidy -e", false),
            ("stylelint docs/**/*.css", false),
            ("biome check docs", false),
            ("zip -r site.zip docs", false),
            ("vite docs", false),
            ("sirv docs --dev", false),
            ("lhci autorun --collect.staticDistDir=docs", false),
            ("esbuild src/app.ts --bundle --outdir=docs", true),
            ("cp -r docs dist", true),
            ("rm -rf dist && cp -r docs dist", true),
            ("eleventy --input=docs", true),
            ("scp -r docs me@host:/www", false),
            ("chmod -R a+rX docs", false),
            (".PHONY: docs", false),
            ("# build the site in docs", false),
            ("echo open docs", false),
            ("cp docs/index.html docs/404.html", false),
            ("cp docs/index.html /tmp/x.html", false),
            ("cp style.css docs", false),
            ("tar czf site.tgz docs", false),
            ("npm run build:docs", false),
            ("python3 -m http.server -d docs", false),
            ("tailwindcss -i a.css -o docs/style.css", true),
            ("mkdir -p docs", true),
            ("cp -r assets docs/", false),
            ("cp LICENSE docs/", false),
            ("cp src/*.{css,js} docs/", false),
            ("zip -r site.zip docs", true),
            ("node sitemap.js docs", true),
            ("node scripts/minify.js docs", true),
            ("pwa-asset-generator logo.svg docs", true),
            ("find docs -name '*.bak' -exec rm {} +", false),
            (
                "sed s/a/b/ docs/index.html > tmp.html && mv tmp.html docs/index.html",
                false,
            ),
            ("purgecss --css a.css --content b.html --output docs", false),
            ("docker build -t web docs", true),
            ("imagemin images/* --out-dir docs", true),
            (
                "sed s/a/b/ docs/index.html > docs/index.html.new && mv docs/index.html.new docs/index.html",
                false,
            ),
            ("cd docs\npython3 gen.py > ../report.html", false),
            ("[ -d docs ] || exit 1", true),
            ("if [[ -d docs ]]; then", true),
            ("cp src/*.css docs/", false),
            ("rm -f docs/*.map", false),
            ("cd docs && tidy -e index.html > /dev/null", false),
            ("cd docs && ls > ../list.txt", false),
        ] {
            assert!(!writes_to(script, "docs", named), "{script}");
        }
    }

    #[test]
    fn labels_and_prerequisites_are_no_commands() {
        for (name, text, writes) in [
            (
                "t.yml",
                "name: Build docs\njobs:\n  a:\n    steps:\n      - name: Build docs\n        run: html-validate docs\n",
                false,
            ),
            ("t.yml", "      - run: node build.js docs\n", true),
            (
                "t.yml",
                "      - run: |\n          node build.js docs\n",
                true,
            ),
            ("makefile", "build: docs\n\tcp -r docs dist\n", false),
            ("makefile", "all:\n\tnode build.js docs\n", true),
            ("makefile", "docs/index.html: a.in\n\tcat a.in > $@\n", true),
        ] {
            assert_eq!(
                writes_to(&without_labels(name, text), "docs", false),
                writes,
                "{text}"
            );
        }
    }

    #[test]
    fn settings_that_name_the_folder_as_output() {
        for (text, writes) in [
            ("module.exports = { dir: { output: '../docs' } }", true),
            ("{ \"opts\": { \"destination\": \"docs\" } }", true),
            (
                "grunt.initConfig({ x: { files: {'docs/index.html': 'a.hbs'} } })",
                true,
            ),
            ("export default { input: 'docs', outDir: 'dist' }", false),
            ("project:\n  output-dir: docs\n", true),
            ("OUTPUT_DIRECTORY = .\nHTML_OUTPUT = docs\n", true),
            ("OUTPUT_PATH = 'docs/'\n", true),
            ("render('a.Rmd', output_file='docs/index.html')", true),
            ("publish = \"docs\"\n", false),
            ("publishDir = \"../docs\"\n", true),
            ("[build]\nbuild-dir = \"../docs\"\n", true),
            ("build: { outDir: resolve(__dirname, '../docs') }", true),
            (
                "{ \"targets\": { \"default\": { \"distDir\": \"./docs\" } } }",
                true,
            ),
            ("app.config['FREEZER_DESTINATION'] = 'docs'", true),
        ] {
            let found: Vec<_> = settings(text)
                .into_iter()
                .chain(pages_as_keys(text))
                .collect();
            assert_eq!(reaches(&found, "docs"), writes, "{text}");
        }
    }

    #[test]
    fn a_page_of_a_list_is_not_written() {
        let list = "urls:\n  - docs/plants/a/index.html\n  - docs/plants/b/index.html\n";
        assert_eq!(written_by(&without_labels(".pa11y.yml", list), false), []);
        let given = given_as_output("site = make_site('templates', outpath='docs')");
        assert!(reaches(&given, "docs"));
    }

    #[test]
    fn hostile_files_stay_small_and_quick() {
        let mut script: String = (0..9)
            .map(|at| format!("V{at}={}\n", format!("${{V{}}}", at + 1).repeat(10)))
            .collect::<Vec<_>>()
            .concat();
        script.push_str("V9=x\ntool ${V0} docs\n");
        assert!(with_variables(&script).len() < 100_000);
    }
}
