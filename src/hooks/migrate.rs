use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use regex::Regex;
use serde_json::Value as Json;
use serde_yaml_ng::Value as Yaml;

use super::arguments;
use super::config::GIT_HOOKS;
use super::config::{Conventional, HookCommand, HookConfig, Hooks, Skip, SkipWhen};
use super::git;
use crate::config;
use crate::write::Seen;

#[derive(Debug)]
pub(super) enum Source {
    Path(PathBuf),
    PackageKey(&'static str),
    PrepareScript,
    HooksPath,
}

#[derive(Debug, Default)]
pub(crate) struct Migration {
    pub(crate) hooks: Hooks,
    pub(crate) notes: Vec<String>,
    pub(crate) imported: Vec<String>,
    sources: Vec<Source>,
    pub(super) lost: usize,
    kept: Vec<String>,
    pub(super) calls_lint_staged: bool,
    pub(super) lint_staged: Vec<Source>,
}

impl Migration {
    pub(super) fn hook(&mut self, name: &str) -> &mut HookConfig {
        self.hooks.entry(name.to_owned()).or_default()
    }

    pub(super) fn command(&mut self, hook: &str, command: HookCommand) {
        self.hook(hook).commands.push(command);
    }

    pub(super) fn note(&mut self, note: String) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    fn lose(&mut self, note: String) {
        self.lost += 1;
        self.note(note);
    }

    pub(super) fn keeps(&mut self, name: &str, before: usize) -> bool {
        let lost = self.lost - before;
        self.lost = before;
        if lost > 0 {
            self.kept.push(format!(
                "kept {name}: {} not imported",
                crate::style::plural(lost, "setting")
            ));
        }
        lost > 0
    }

    fn settle(&mut self, top: &Path, source: Source, before: usize) {
        let name = match &source {
            Source::Path(path) => shown(top, path),
            Source::PackageKey(key) => format!("`{key}` in package.json"),
            _ => String::new(),
        };
        if !self.keeps(&name, before) {
            self.sources.push(source);
        }
    }

    fn conventional(&mut self, top: &Path, hook: &str) {
        if self.hook(hook).conventional.is_none() {
            self.hook(hook).conventional = Some(Conventional::Enabled(true));
        }
        if let Some(config) = commitlint_rules(top) {
            self.note(format!(
                "the rules of {config} were not imported; set types, scopes and max_subject under `conventional` in rasp.toml"
            ));
        }
    }
}

fn commitlint_rules(top: &Path) -> Option<String> {
    let is_own = |text: &str| text.contains("rules") || !text.contains("config-conventional");
    let key = package_json(top)
        .ok()
        .flatten()
        .and_then(|package| package.get("commitlint").map(Json::to_string));
    if key.is_some_and(|config| is_own(&config)) {
        return Some("the `commitlint` key in package.json".to_owned());
    }
    let endings = [
        "", ".cjs", ".cts", ".js", ".json", ".mjs", ".mts", ".ts", ".yaml", ".yml",
    ];
    [".commitlintrc", "commitlint.config"]
        .iter()
        .flat_map(|start| endings.iter().map(move |ending| format!("{start}{ending}")))
        .find(|name| crate::engine::read_text(top.join(name)).is_ok_and(|text| is_own(&text)))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Mapped {
    Command(String),
    LintStaged,
    Conventional,
    Unknown,
}

pub(crate) const ESLINT_CONFIGS: &[&str] = &[
    "eslint.config.js",
    "eslint.config.mjs",
    "eslint.config.cjs",
    "eslint.config.ts",
    "eslint.config.mts",
    "eslint.config.cts",
    ".eslintrc.js",
    ".eslintrc.cjs",
    ".eslintrc.json",
    ".eslintrc.yaml",
    ".eslintrc.yml",
    ".eslintrc",
];

const RUNNERS: &[&[&str]] = &[
    &["npm", "exec", "--"],
    &["npm", "exec"],
    &["pnpm", "exec"],
    &["pnpm", "dlx"],
    &["pnpm"],
    &["yarn", "run"],
    &["yarn", "dlx"],
    &["yarn"],
    &["bun", "run"],
    &["bun", "x"],
    &["bunx"],
    &["npx"],
    &["uv", "run"],
    &["uvx"],
    &["poetry", "run"],
    &["pipx", "run"],
];

pub(super) fn strip_runner<'t, 'a>(tokens: &'t [&'a str]) -> &'t [&'a str] {
    if let ["npm" | "pnpm", "run", script, ..] = tokens {
        let is_same = matches!(*script, "commitlint" | "lint-staged");
        return tokens.get(2..).filter(|_| is_same).unwrap_or(tokens);
    }
    let mut rest = tokens;
    for runner in RUNNERS {
        if rest.len() > runner.len() && rest.starts_with(runner) {
            rest = rest.get(runner.len()..).unwrap_or_default();
            break;
        }
    }
    while let [first, tail @ ..] = rest
        && matches!(*first, "--" | "--no" | "--no-install" | "-y" | "--yes")
    {
        rest = tail;
    }
    rest
}

fn has(args: &[&str], flags: &[&str]) -> bool {
    args.iter().any(|arg| flags.contains(arg))
}

fn with_files(base: &str, paths: &[&str], files: &str) -> String {
    let mut words = vec![base];
    words.extend(paths);
    if !files.is_empty() && !words.iter().any(|word| word.contains('{')) {
        words.push(files);
    }
    words.join(" ")
}

pub(super) fn map_tool(line: &str, files: &str) -> Mapped {
    let is_chained = ["&&", "||", ";"].iter().any(|join| line.contains(join));
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if is_chained || !arguments::is_plain(&tokens) {
        return Mapped::Unknown;
    }
    map_words(&tokens, files)
}

fn is_pattern(path: &str) -> bool {
    path.contains(['*', '?', '['])
        || (path.contains('{') && !(path.starts_with('{') && path.ends_with('}')))
}

fn map_words(tokens: &[&str], files: &str) -> Mapped {
    let Some((tool, args)) = strip_runner(tokens).split_first() else {
        return Mapped::Unknown;
    };
    let tool = tool.rsplit('/').next().unwrap_or(tool);
    match tool {
        "lint-staged" => return Mapped::LintStaged,
        "commitlint" if has(args, &["--edit", "-e", "-E", "--env"]) => return Mapped::Conventional,
        "cz" if args.first() == Some(&"check") => return Mapped::Conventional,
        _ => {}
    }
    let Some(split) = arguments::split(tool, args) else {
        return Mapped::Unknown;
    };
    if split.paths.iter().any(|path| is_pattern(path)) {
        return Mapped::Unknown;
    }
    map_arguments(tool, args, &split.paths, files).map_or(Mapped::Unknown, Mapped::Command)
}

fn map_arguments(tool: &str, args: &[&str], paths: &[&str], files: &str) -> Option<String> {
    let inner = paths.get(1..).unwrap_or_default();
    let writes = |flags: &[&str], base: &'static str, writing: &'static str| {
        if has(args, flags) { writing } else { base }
    };
    Some(match tool {
        "prettier" if has(args, &["--write", "-w"]) => with_files("rasp fmt", paths, files),
        "prettier" if has(args, &["--check", "-c", "--list-different", "-l"]) => {
            with_files("rasp fmt --check", paths, files)
        }
        "eslint" | "oxlint" => with_files(
            writes(&["--fix"], "rasp lint", "rasp lint --fix"),
            paths,
            files,
        ),
        "biome" => {
            let flags = ["--write", "--apply", "--apply-unsafe", "--fix"];
            let mut lints = writes(&flags, "rasp lint", "rasp lint --fix").to_owned();
            let mut formats = writes(&flags, "rasp fmt --check", "rasp fmt").to_owned();
            let is_staged = has(args, &["--staged"]);
            if is_staged {
                lints.push_str(" --staged");
                formats.push_str(" --staged");
            }
            let files = if is_staged { "" } else { files };
            let lints = with_files(&lints, inner, files);
            let formats = with_files(&formats, inner, files);
            match *paths.first()? {
                "format" => formats,
                "lint" => lints,
                "check" | "ci" => format!("{lints} && {formats}"),
                _ => return None,
            }
        }
        "ruff" => match *paths.first()? {
            "format" => with_files(
                writes(&["--check", "--diff"], "rasp fmt", "rasp fmt --check"),
                inner,
                files,
            ),
            "check" if !has(args, &["--diff"]) => with_files(
                writes(&["--fix"], "rasp lint", "rasp lint --fix"),
                inner,
                files,
            ),
            _ => return None,
        },
        "black" => with_files(
            writes(&["--check"], "rasp fmt", "rasp fmt --check"),
            paths,
            files,
        ),
        "isort" if !has(args, &["--diff"]) || has(args, &["--check-only", "--check", "-c"]) => {
            with_files(
                writes(
                    &["--check-only", "--check", "-c"],
                    "rasp lint --fix --select I",
                    "rasp lint --select I",
                ),
                paths,
                files,
            )
        }
        "flake8" | "pylint" | "shellcheck" | "hadolint" | "actionlint" => {
            with_files("rasp lint", paths, files)
        }
        "cspell" if paths.first() == Some(&"lint") => with_files("rasp spell", inner, files),
        "typos" | "codespell" | "cspell" => with_files(
            writes(&["-w", "--write-changes"], "rasp spell", "rasp spell --fix"),
            paths,
            files,
        ),
        _ => return None,
    })
}

pub(super) fn note_dropped(migration: &mut Migration, line: &str) {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    note_dropped_words(migration, &tokens);
}

fn note_dropped_words(migration: &mut Migration, tokens: &[&str]) {
    let Some((tool, args)) = strip_runner(tokens).split_first() else {
        return;
    };
    let name = tool.rsplit('/').next().unwrap_or(tool);
    let is_quiet = |arg: &str| {
        matches!(
            arg,
            "--allow-empty" | "--edit" | "--env" | "--quiet" | "-E" | "-e" | "-q"
        )
    };
    let dropped = arguments::split(name, args).map_or_else(
        || {
            args.iter()
                .filter(|arg| arg.starts_with('-') && !is_quiet(arg))
                .map(|arg| (*arg).to_owned())
                .collect()
        },
        |found| found.dropped,
    );
    for option in dropped {
        migration.lose(format!(
            "`{option}` of {name} was dropped; set the same in rasp.toml, or check that you do not need it"
        ));
    }
}

fn is_broken_link(path: &Path) -> bool {
    path.is_symlink()
        && path
            .metadata()
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

pub(super) fn read(path: &Path) -> Result<Option<String>> {
    if is_broken_link(path) {
        bail!(
            "cannot read {}: it is a broken link; fix or remove it",
            path.display()
        );
    }
    match crate::engine::read_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

pub(super) fn package_json(top: &Path) -> Result<Option<Json>> {
    read(&top.join("package.json"))?
        .map(|text| serde_json::from_str(&text).context("invalid package.json"))
        .transpose()
}

fn shell_line(top: &Path, migration: &mut Migration, hook: &str, line: &str) -> Result<()> {
    for part in line.split("&&").map(str::trim).filter(|p| !p.is_empty()) {
        if super::lint_staged::call(top, migration, hook, part)? {
            continue;
        }
        let run = match map_tool(part, "") {
            Mapped::Conventional if hook == "commit-msg" => {
                note_dropped(migration, part);
                migration.conventional(top, hook);
                continue;
            }
            Mapped::Command(run) => {
                note_dropped(migration, part);
                run
            }
            _ => part.to_owned(),
        };
        migration.command(
            hook,
            HookCommand {
                run,
                ..HookCommand::default()
            },
        );
    }
    Ok(())
}

const STATEFUL: &[&str] = &[
    ".", "[", "[[", "alias", "case", "cd", "do", "done", "elif", "else", "esac", "eval", "exec",
    "exit", "export", "fi", "for", "function", "if", "nvm", "popd", "pushd", "read", "return",
    "set", "shift", "source", "test", "then", "trap", "ulimit", "umask", "unset", "until", "wait",
    "while", "{", "}",
];

fn stands_alone(line: &str) -> bool {
    let parts: Vec<&str> = line.split("&&").map(str::trim).collect();
    let is_open =
        line.ends_with(['\\', '|', '&']) || line.contains([';', '\n']) || line.contains("<<");
    !is_open
        && (parts.len() == 1 || !line.contains("||"))
        && parts.iter().all(|part| {
            let count = |char: char| part.matches(char).count();
            let mut words = part.split_whitespace();
            let first = words.next().unwrap_or_default();
            let sets = first.contains('=') && (first.contains("$(") || words.next().is_none());
            ['"', '\'', '`'].iter().all(|quote| count(*quote) % 2 == 0)
                && count('(') == count(')')
                && !sets
                && !first.ends_with("()")
                && !STATEFUL.contains(&first)
        })
}

fn plain_script(text: &str, name: Option<&str>) -> String {
    let mut quote = None;
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut before = '\n';
    while let Some(char) = rest.chars().next() {
        let mut taken = char.len_utf8();
        let own_name = ["$0", "${0}"].into_iter().find(|own| rest.starts_with(own));
        match (quote, char) {
            (None, '#') if before.is_whitespace() => {
                taken = rest.find('\n').unwrap_or(rest.len());
            }
            (None | Some('"'), '\\') => {
                taken += rest.chars().nth(1).map_or(0, char::len_utf8);
            }
            (None | Some('"'), '$') if let (Some(own), Some(name)) = (own_name, name) => {
                out.push_str(name);
                rest = rest.get(own.len()..).unwrap_or_default();
                before = '0';
                continue;
            }
            (None, '"' | '\'') => quote = Some(char),
            (Some(open), char) if open == char => quote = None,
            _ => {}
        }
        let (piece, after) = rest.split_at_checked(taken).unwrap_or((rest, ""));
        out.push_str(piece);
        let mut next = after.chars();
        let is_number = next.next().is_some_and(|c| c.is_ascii_digit()) && next.next() == Some('}');
        if piece == "{" && is_number && before != '$' {
            out.push_str(if quote == Some('\'') { "''" } else { "\"\"" });
        }
        before = piece.chars().next_back().unwrap_or(char);
        rest = after;
    }
    out
}

fn shell_script(
    top: &Path,
    migration: &mut Migration,
    hook: &str,
    (origin, stops): (&str, &str),
    text: &str,
) -> Result<()> {
    let own = format!(".husky/{hook}");
    let plain = plain_script(text, (origin == "husky").then_some(own.as_str()));
    if text.contains("<<") && plain != text {
        migration.note(format!(
            "{origin} {hook} has a heredoc and text such as `$0` or `{{1}}`, which rasp hooks also use; check that it does the same"
        ));
    }
    let text = plain;
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| !line.contains("husky.sh") && !line.starts_with("#!"))
        .collect();
    let script = kept.join("\n").trim().to_owned();
    let lines: Vec<&str> = script
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    if ["HUSKY_GIT_STDIN", "HUSKY_GIT_PARAMS"]
        .iter()
        .any(|name| script.contains(name))
    {
        migration.note(format!(
            "{origin} {hook} uses a `HUSKY_GIT_` variable, which rasp does not set; read `$1` or the standard input there"
        ));
    }
    let decides = |line: &str| {
        line.starts_with("! ")
            || ["&&", "|| exit", "|| return"]
                .iter()
                .any(|word| line.contains(word))
    };
    let is_guard = |(at, line): (usize, &&str)| at + 1 < lines.len() && decides(line);
    let has_guard = lines.iter().enumerate().any(is_guard);
    if !has_guard && lines.iter().all(|line| stands_alone(line)) {
        for line in lines {
            shell_line(top, migration, hook, line)?;
        }
        return Ok(());
    }
    if script.contains("${0") || (origin != "husky" && script.contains("$0")) {
        migration.notes.push(format!(
            "{origin} {hook} uses `$0`, which is the name of the hook in rasp and not the path of the script; check that line"
        ));
    }
    let stops = if lines.len() > 1 || script.contains(';') {
        stops
    } else {
        ""
    };
    migration.command(
        hook,
        HookCommand {
            name: Some(format!("{origin} {hook}")),
            run: format!("{stops}{script}"),
            ..HookCommand::default()
        },
    );
    Ok(())
}

fn husky(top: &Path, migration: &mut Migration) -> Result<()> {
    let dir = top.join(".husky");
    if !dir.is_dir() {
        return Ok(());
    }
    let mut found = false;
    let lost = migration.lost;
    for name in GIT_HOOKS {
        let Some(text) = read(&dir.join(name))? else {
            continue;
        };
        found = true;
        shell_script(top, migration, name, ("husky", "set -e\n"), &text)?;
    }
    if found {
        migration.imported.push(".husky".to_owned());
        migration.settle(top, Source::Path(dir), lost);
        if git::config(top, "core.hooksPath")
            .is_some_and(|p| p.trim_start_matches("./").starts_with(".husky"))
        {
            migration.sources.push(Source::HooksPath);
        }
        if package_json(top)?
            .and_then(|p| {
                p.pointer("/scripts/prepare")
                    .and_then(Json::as_str)
                    .map(str::to_owned)
            })
            .is_some_and(|prepare| without_husky(&prepare) != prepare)
        {
            migration.sources.push(Source::PrepareScript);
        }
        note_installers(top, migration, "husky")?;
    }
    Ok(())
}

fn note_installers(top: &Path, migration: &mut Migration, tool: &str) -> Result<()> {
    let package = package_json(top)?;
    let scripts = package
        .as_ref()
        .and_then(|package| package.get("scripts")?.as_object());
    for (name, script) in scripts.into_iter().flatten() {
        let script = script.as_str().unwrap_or_default();
        let left = if name == "prepare" && tool == "husky" {
            without_husky(script)
        } else {
            script.to_owned()
        };
        if left.contains(tool) {
            migration.note(format!(
                "the `{name}` script in package.json still runs {tool}, which takes the hooks away from rasp; remove {tool} from it"
            ));
        }
    }
    Ok(())
}

fn without_husky(prepare: &str) -> String {
    let is_husky = |part: &&str| part.split_whitespace().next() == Some("husky");
    let whole = prepare.trim();
    let (whole, end) = whole
        .strip_suffix("|| true")
        .map_or((whole, ""), |whole| (whole, " || true"));
    if whole.contains(['|', ';']) {
        return prepare.to_owned();
    }
    let parts: Vec<&str> = whole.split("&&").map(str::trim).collect();
    if !parts.iter().any(is_husky) || parts.iter().any(|part| part.starts_with("cd ")) {
        return prepare.to_owned();
    }
    let rest: Vec<&str> = parts.into_iter().filter(|part| !is_husky(part)).collect();
    if rest.is_empty() {
        return String::new();
    }
    format!("{}{end}", rest.join(" && "))
}

fn old_husky(top: &Path, migration: &mut Migration) -> Result<()> {
    let mut config = package_json(top)?
        .and_then(|package| package.get("husky").cloned())
        .map(|value| (value, Source::PackageKey("husky")));
    for name in [".huskyrc", ".huskyrc.json", ".huskyrc.yaml", ".huskyrc.yml"] {
        let path = top.join(name);
        if config.is_none()
            && let Some(text) = read(&path)?
        {
            let value =
                serde_yaml_ng::from_str(&text).with_context(|| format!("invalid {name}"))?;
            config = Some((value, Source::Path(path)));
        }
    }
    for name in [".huskyrc.js", "husky.config.js"] {
        if top.join(name).exists() {
            migration.note(format!(
                "{name} is JavaScript, which cannot be read statically; port its hooks by hand"
            ));
        }
    }
    let Some((config, source)) = config else {
        return Ok(());
    };
    if migration.imported.iter().any(|name| name == ".husky") {
        migration.note(
            "the hooks in package.json or .huskyrc are from husky 4 and were not imported, because husky reads only .husky when that folder exists; delete them".to_owned(),
        );
        return Ok(());
    }
    let Some(hooks) = config.get("hooks").and_then(Json::as_object) else {
        return Ok(());
    };
    let lost = migration.lost;
    for (hook, script) in hooks {
        let Some(script) = script
            .as_str()
            .filter(|_| GIT_HOOKS.contains(&hook.as_str()))
        else {
            migration.lose(format!(
                "husky entry `{hook}` is not a git hook with a command"
            ));
            continue;
        };
        let script = script.replace("$HUSKY_GIT_PARAMS", "$*");
        shell_script(top, migration, hook, ("husky", ""), &script)?;
    }
    migration.imported.push("husky".to_owned());
    migration.settle(top, source, lost);
    Ok(())
}

fn simple_git_hooks(top: &Path, migration: &mut Migration) -> Result<()> {
    let mut config = package_json(top)?
        .and_then(|p| p.get("simple-git-hooks").cloned())
        .map(|value| (value, Source::PackageKey("simple-git-hooks")));
    for name in [".simple-git-hooks.json", "simple-git-hooks.json"] {
        let path = top.join(name);
        if config.is_none()
            && let Some(text) = read(&path)?
        {
            config = Some((
                serde_json::from_str(&text).with_context(|| format!("invalid {name}"))?,
                Source::Path(path),
            ));
        }
    }
    for name in [
        ".simple-git-hooks.js",
        ".simple-git-hooks.cjs",
        "simple-git-hooks.js",
        "simple-git-hooks.cjs",
    ] {
        if top.join(name).exists() {
            migration.notes.push(format!(
                "{name} is JavaScript, which cannot be read statically; port its hooks by hand"
            ));
        }
    }
    let Some((value, source)) = config else {
        return Ok(());
    };
    let Some(map) = value.as_object() else {
        bail!("simple-git-hooks config is not an object");
    };
    let lost = migration.lost;
    for (hook, command) in map {
        if hook == "preserveUnused" {
            continue;
        }
        let Some(command) = command
            .as_str()
            .filter(|_| GIT_HOOKS.contains(&hook.as_str()))
        else {
            migration.lose(format!(
                "simple-git-hooks entry `{hook}` is not a git hook with a command"
            ));
            continue;
        };
        shell_script(top, migration, hook, ("simple-git-hooks", ""), command)?;
    }
    migration.imported.push("simple-git-hooks".to_owned());
    migration.settle(top, source, lost);
    migration.notes.push(
        "simple-git-hooks wrote scripts into the git hooks directory; run `rasp hooks install --force` to replace them".to_owned(),
    );
    Ok(())
}

fn yaml_str(value: &Yaml, key: &str) -> Option<String> {
    value.get(key).and_then(|v| match v {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Number(n) => Some(n.to_string()),
        Yaml::Bool(b) => Some(b.to_string()),
        _ => None,
    })
}

fn with_merged_keys(text: &str) -> Result<Yaml, serde_yaml_ng::Error> {
    let mut doc: Yaml = serde_yaml_ng::from_str(text)?;
    doc.apply_merge()?;
    Ok(doc)
}

fn yaml_list(value: &Yaml, key: &str) -> Vec<String> {
    match value.get(key) {
        Some(Yaml::String(s)) => vec![s.clone()],
        Some(Yaml::Sequence(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

const LEFTHOOK_COMMAND: &[&str] = &[
    "description",
    "env",
    "exclude",
    "glob",
    "name",
    "priority",
    "root",
    "run",
    "runner",
    "script",
    "skip",
    "stage_fixed",
];
const LEFTHOOK_HOOK: &[&str] = &["commands", "jobs", "parallel", "piped", "scripts"];
const LEFTHOOK_TOP: &[&str] = &[
    "$schema",
    "assert_lefthook_installed",
    "colors",
    "min_version",
    "no_auto_install",
    "no_tty",
    "output",
    "skip_output",
    "source_dir",
];

fn lefthook_run(migration: &mut Migration, run: &str) -> String {
    let goes_on = |line: &str| {
        let is_odd = |quote: char| line.matches(quote).count() % 2 == 1;
        line.trim_end().ends_with('\\') || ['"', '\'', '`'].into_iter().any(is_odd)
    };
    if run.contains("<<") || run.lines().any(goes_on) {
        return run.to_owned();
    }
    let lines: Vec<String> = run
        .lines()
        .map(|line| lefthook_line(migration, line))
        .collect();
    lines.join("\n")
}

fn lefthook_line(migration: &mut Migration, line: &str) -> String {
    if !stands_alone(line.trim()) {
        return line.to_owned();
    }
    let parts: Vec<String> = line
        .split("&&")
        .map(|part| match map_tool(part, "") {
            Mapped::Command(mapped) => {
                note_dropped(migration, part);
                mapped
            }
            _ => part.trim().to_owned(),
        })
        .collect();
    parts.join(" && ")
}

fn note_unknown_keys(migration: &mut Migration, place: &str, spec: &Yaml, known: &[&str]) {
    let keys = spec
        .as_mapping()
        .into_iter()
        .flatten()
        .filter(|(key, value)| {
            key.as_str() != Some("follow") || value.as_bool().is_none_or(|follows| follows)
        })
        .filter_map(|(key, _)| key.as_str());
    for key in keys.filter(|key| !known.contains(key)) {
        migration.lose(format!(
            "`{key}` of lefthook {place} was dropped; port it by hand"
        ));
    }
}

fn looks_like_regex(pattern: &str) -> bool {
    Regex::new(pattern).is_ok()
        && (pattern.contains(['^', '$', '(', '|', '\\'])
            || !pattern.contains('*')
            || pattern.contains(".*"))
}

fn lefthook_script(top: &Path, migration: &mut Migration, spec: &Yaml, file: &str) -> String {
    if let Some(runner) = yaml_str(spec, "runner") {
        return format!("{runner} {file} {{0}}");
    }
    let is_apart = Path::new(file).is_absolute();
    if !is_executable(&top.join(file)) {
        migration.note(format!(
            "{file} has no `runner` and is not executable; run `chmod +x {file}`"
        ));
    }
    let start = if is_apart { "" } else { "./" };
    format!("{start}{} {{0}}", file.trim_start_matches("./"))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    path.metadata()
        .is_ok_and(|file| file.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.exists()
}

fn natural_order(name: &str) -> (u64, String) {
    let digits = name.len()
        - name
            .trim_start_matches(|char: char| char.is_ascii_digit())
            .len();
    let number = name.get(..digits).and_then(|number| number.parse().ok());
    (number.unwrap_or(u64::MAX), name.to_owned())
}

fn lefthook_command(
    top: &Path,
    migration: &mut Migration,
    hook: &str,
    name: Option<String>,
    spec: &Yaml,
    script_dir: &str,
) {
    let run = if let Some(run) = yaml_str(spec, "run") {
        if hook == "commit-msg" && matches!(map_tool(&run, ""), Mapped::Conventional) {
            let place = name.as_deref().unwrap_or("commitlint");
            let known = &["description", "name", "priority", "run"];
            note_unknown_keys(migration, &format!("{hook} `{place}`"), spec, known);
            note_dropped(migration, &run);
            migration.conventional(top, hook);
            return;
        }
        lefthook_run(migration, &run)
    } else if let Some(script) = yaml_str(spec, "script") {
        let file = format!("{script_dir}/{hook}/{script}");
        lefthook_script(top, migration, spec, &file)
    } else {
        migration.lose(format!(
            "lefthook {hook} job {} has no run or script; groups need porting by hand",
            name.as_deref().unwrap_or("(unnamed)")
        ));
        return;
    };
    let place = name
        .as_deref()
        .map_or_else(|| hook.to_owned(), |name| format!("{hook} `{name}`"));
    note_unknown_keys(migration, &place, spec, LEFTHOOK_COMMAND);
    let mut command = HookCommand {
        name,
        run,
        glob: yaml_list(spec, "glob"),
        root: yaml_str(spec, "root"),
        ..HookCommand::default()
    };
    match spec.get("exclude") {
        Some(Yaml::String(regex)) if looks_like_regex(regex) => {
            command.exclude_regex = Some(regex.clone());
        }
        Some(Yaml::String(glob)) => command.exclude = vec![glob.clone()],
        Some(Yaml::Sequence(_)) => command.exclude = yaml_list(spec, "exclude"),
        _ => {}
    }
    if let Some(Yaml::Mapping(env)) = spec.get("env") {
        for (key, value) in env {
            let value = match value {
                Yaml::String(value) => value.clone(),
                Yaml::Number(value) => value.to_string(),
                Yaml::Bool(value) => value.to_string(),
                _ => {
                    let key = key.as_str().unwrap_or("env");
                    migration.lose(format!(
                        "`{key}` in the env of lefthook {place} was dropped; port it by hand"
                    ));
                    continue;
                }
            };
            if let Some(key) = key.as_str() {
                drop(command.env.insert(key.to_owned(), value));
            }
        }
    }
    if let Some(Yaml::Bool(stage)) = spec.get("stage_fixed") {
        command.stage_fixed = Some(*stage);
    }
    command.skip = lefthook_skip(migration, spec);
    migration.command(hook, command);
}

fn lefthook_skip(migration: &mut Migration, spec: &Yaml) -> Option<Skip> {
    match spec.get("skip") {
        Some(Yaml::Bool(skip)) => Some(Skip::Always(*skip)),
        Some(Yaml::String(one)) => lefthook_skip_list(migration, std::slice::from_ref(one)),
        Some(Yaml::Sequence(items)) => {
            let names: Vec<String> = items
                .iter()
                .filter_map(|item| {
                    if item.as_str().is_none() {
                        migration.lose(
                            "lefthook skip conditions on refs or commands were dropped".to_owned(),
                        );
                    }
                    item.as_str().map(str::to_owned)
                })
                .collect();
            lefthook_skip_list(migration, &names)
        }
        _ => None,
    }
}

fn lefthook_skip_list(migration: &mut Migration, names: &[String]) -> Option<Skip> {
    let when: Vec<SkipWhen> = names
        .iter()
        .filter_map(|name| match name.as_str() {
            "merge" => Some(SkipWhen::Merge),
            "rebase" => Some(SkipWhen::Rebase),
            other => {
                migration.lose(format!("lefthook skip condition `{other}` was dropped"));
                None
            }
        })
        .collect();
    (!when.is_empty()).then_some(Skip::When(when))
}

fn lefthook_scripts(
    top: &Path,
    migration: &mut Migration,
    hook: &str,
    scripts: &serde_yaml_ng::Mapping,
    script_dir: &str,
) {
    for (file, spec) in scripts {
        let Some(file) = file.as_str() else { continue };
        note_unknown_keys(
            migration,
            &format!("{hook} `{file}`"),
            spec,
            &["runner", "skip"],
        );
        let path = format!("{script_dir}/{hook}/{file}");
        let mut command = HookCommand {
            name: Some(file.to_owned()),
            run: lefthook_script(top, migration, spec, &path),
            ..HookCommand::default()
        };
        command.skip = lefthook_skip(migration, spec);
        migration.command(hook, command);
    }
    migration.notes.push(format!(
        "lefthook scripts still live in {script_dir}/{hook}; keep that directory"
    ));
}

fn lefthook(top: &Path, migration: &mut Migration) -> Result<()> {
    let names = [
        "lefthook.yml",
        ".lefthook.yml",
        "lefthook.yaml",
        ".lefthook.yaml",
        ".config/lefthook.yml",
        ".config/lefthook.yaml",
    ];
    let mut found = None;
    for path in names.iter().map(|name| top.join(name)) {
        if let Some(text) = read(&path)? {
            found = Some((path, text));
            break;
        }
    }
    let Some((path, text)) = found else {
        let others = [
            "lefthook.toml",
            ".lefthook.toml",
            "lefthook.json",
            ".lefthook.json",
        ];
        for name in others.iter().filter(|name| top.join(name).exists()) {
            migration.notes.push(format!(
                "{name} was not imported; only YAML configs of lefthook are, so port it by hand"
            ));
        }
        return Ok(());
    };
    let doc = with_merged_keys(&text).with_context(|| format!("invalid {}", path.display()))?;
    if doc.is_null() {
        migration.notes.push(format!(
            "{} was not imported; it sets nothing",
            shown(top, &path)
        ));
        return Ok(());
    }
    note_installers(top, migration, "lefthook")?;
    let lost = migration.lost;
    let script_dir = yaml_str(&doc, "source_dir")
        .unwrap_or_else(|| ".lefthook".to_owned())
        .trim_end_matches('/')
        .to_owned();
    let none = serde_yaml_ng::Mapping::new();
    let Some(map) = doc.as_mapping().or_else(|| doc.is_null().then_some(&none)) else {
        bail!("{} is not a mapping", path.display());
    };
    for (key, spec) in map {
        let Some(hook) = key.as_str() else { continue };
        if !GIT_HOOKS.contains(&hook) {
            if !LEFTHOOK_TOP.contains(&hook) {
                migration.lose(format!(
                    "`{hook}` of the lefthook config was dropped; port it by hand"
                ));
            }
            continue;
        }
        note_unknown_keys(migration, hook, spec, LEFTHOOK_HOOK);
        let parallel = matches!(spec.get("parallel"), Some(Yaml::Bool(true)));
        let piped = matches!(spec.get("piped"), Some(Yaml::Bool(true)));
        {
            let entry = migration.hook(hook);
            entry.parallel = parallel;
            if parallel || !piped {
                entry.fail_fast = Some(piped);
            }
            if hook == "pre-commit" && entry.stage_fixed.is_none() {
                entry.stage_fixed = Some(false);
            }
        }
        if let Some(Yaml::Mapping(commands)) = spec.get("commands") {
            let mut ordered: Vec<(Option<i64>, String, &Yaml)> = commands
                .iter()
                .filter_map(|(name, spec)| {
                    let priority = spec.get("priority").and_then(Yaml::as_i64);
                    name.as_str().map(|n| (priority, n.to_owned(), spec))
                })
                .collect();
            ordered.sort_by_cached_key(|(priority, name, _)| {
                let priority = priority.filter(|priority| *priority != 0);
                (priority.unwrap_or(i64::MAX), natural_order(name))
            });
            for (_, name, spec) in ordered {
                lefthook_command(top, migration, hook, Some(name), spec, &script_dir);
            }
        }
        if let Some(Yaml::Sequence(jobs)) = spec.get("jobs") {
            for job in jobs {
                let name = yaml_str(job, "name");
                lefthook_command(top, migration, hook, name, job, &script_dir);
            }
        }
        if let Some(Yaml::Mapping(scripts)) = spec.get("scripts") {
            lefthook_scripts(top, migration, hook, scripts, &script_dir);
        }
    }
    migration.imported.push(
        path.strip_prefix(top)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned(),
    );
    migration.settle(top, Source::Path(path), lost);
    for local in ["lefthook-local.yml", ".lefthook-local.yml"] {
        if top.join(local).exists() {
            migration.notes.push(format!(
                "{local} holds personal overrides and was not imported"
            ));
        }
    }
    Ok(())
}

const PYTHON: &[&str] = &["*.py", "*.pyi", "*.pyw"];
const JAVASCRIPT: &[&str] = &["*.js", "*.mjs", "*.cjs"];
const PRETTIER: &[&str] = &[
    "*.js",
    "*.jsx",
    "*.mjs",
    "*.cjs",
    "*.ts",
    "*.tsx",
    "*.mts",
    "*.cts",
    "*.json",
    "*.json5",
    "*.yaml",
    "*.yml",
    "*.md",
    "*.markdown",
    "*.mdx",
    "*.css",
    "*.scss",
    "*.less",
    "*.html",
    "*.htm",
    "*.jsonc",
    "*.code-workspace",
    "*.vue",
    "*.graphql",
    "*.gql",
    "*.hbs",
    "*.es6",
    "*.jsm",
    "*.geojson",
    "*.importmap",
    "*.webmanifest",
    "*.code-snippets",
    "*.pcss",
    "*.postcss",
    "*.wxss",
    "*.graphqls",
    "*.mkd",
    ".babelrc",
    ".swcrc",
    ".prettierrc",
    ".stylelintrc",
    ".lintstagedrc",
];
const BIOME: &[&str] = &[
    "*.js",
    "*.jsx",
    "*.mjs",
    "*.cjs",
    "*.ts",
    "*.tsx",
    "*.mts",
    "*.cts",
    "*.json",
    "*.jsonc",
    "*.css",
    "*.svelte",
    "*.vue",
    "*.astro",
    "*.graphql",
    "*.gql",
    "*.md",
    "*.yaml",
    "*.yml",
];

fn type_globs(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "python" => PYTHON,
        "jupyter" => &["*.ipynb"],
        "pyi" => &["*.pyi"],
        "javascript" => JAVASCRIPT,
        "jsx" => &["*.jsx"],
        "ts" => &["*.ts", "*.mts", "*.cts"],
        "tsx" => &["*.tsx"],
        "json" => &["*.json"],
        "yaml" => &["*.yaml", "*.yml"],
        "toml" => &["*.toml"],
        "markdown" => &["*.md", "*.markdown"],
        "rust" => &["*.rs"],
        "go" => &["*.go"],
        "shell" => &["*.sh", "*.bash", "*.bats", "*.csh", "*.zsh"],
        "bash" | "sh" => &["*.sh", "*.bash"],
        "css" => &["*.css"],
        "scss" => &["*.scss"],
        "html" => &["*.html", "*.htm"],
        "vue" => &["*.vue"],
        "svelte" => &["*.svelte"],
        "graphql" => &["*.graphql", "*.gql"],
        _ => return None,
    })
}

fn type_shebangs(kind: &str) -> &'static [&'static str] {
    match kind {
        "python" => &["python"],
        "javascript" => &["node", "nodejs"],
        "shell" => &[
            "sh", "bash", "bats", "dash", "ash", "ksh", "zsh", "csh", "tcsh",
        ],
        "bash" => &["bash", "bats"],
        "sh" => &["sh"],
        _ => &[],
    }
}

fn hook_types(spec: &Yaml, id: &str, local: bool) -> Option<(Vec<String>, Vec<String>)> {
    let any_text = |kind: &String| kind == "file" || (!local && kind == "text");
    let owned = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
    let mut one_of = yaml_list(spec, "types_or");
    let mut all_of = yaml_list(spec, "types");
    if !local {
        match id {
            "ruff" | "ruff-check" | "ruff-format" if one_of.is_empty() => {
                one_of = owned(&["python", "jupyter"]);
            }
            "black" | "isort" if one_of.is_empty() => one_of = owned(&["python"]),
            "flake8" if all_of.is_empty() => all_of = owned(&["python"]),
            "eslint" if all_of.is_empty() => all_of = owned(&["javascript"]),
            _ => {}
        }
    }
    if one_of.iter().any(any_text) {
        one_of.clear();
    }
    all_of.retain(|kind| !any_text(kind));
    if !yaml_list(spec, "exclude_types").is_empty()
        || all_of.len() > 1
        || !(one_of.is_empty() || all_of.is_empty())
    {
        return None;
    }
    let mut globs: Vec<&str> = Vec::new();
    let mut shebangs: Vec<&str> = Vec::new();
    for kind in one_of.iter().chain(&all_of) {
        globs.extend(type_globs(kind)?);
        shebangs.extend(type_shebangs(kind));
    }
    if !local && globs.is_empty() {
        match id {
            "prettier" => globs.extend(PRETTIER),
            "biome-check" | "biome-ci" | "biome-format" | "biome-lint" => {
                globs.extend(BIOME);
                if spec.get("files").is_some() {
                    globs.push("*.html");
                }
            }
            _ => {}
        }
    }
    Some((owned(&globs), owned(&shebangs)))
}

struct Filters {
    glob: Vec<String>,
    shebang: Vec<String>,
    regex: Option<String>,
    exclude_regex: Option<String>,
}

fn hook_filters(spec: &Yaml, doc: &Yaml, id: &str, local: bool) -> Option<Filters> {
    let is_unread = |node: &Yaml, key: &str| {
        node.get(key)
            .is_some_and(|value| !(value.is_string() || value.is_null()))
    };
    if [spec, doc]
        .into_iter()
        .any(|node| is_unread(node, "files") || is_unread(node, "exclude"))
    {
        return None;
    }
    let regex = match (yaml_str(spec, "files"), yaml_str(doc, "files")) {
        (Some(_), Some(_)) => return None,
        (own, shared) => own.or(shared),
    };
    let exclude_regex = match (yaml_str(spec, "exclude"), yaml_str(doc, "exclude")) {
        (Some(own), Some(shared)) => Some(format!("{}|{}", grouped(&own), grouped(&shared))),
        (own, shared) => own.or(shared),
    };
    for pattern in [&regex, &exclude_regex].into_iter().flatten() {
        drop(Regex::new(pattern).ok()?);
    }
    let (glob, shebang) = hook_types(spec, id, local)?;
    Some(Filters {
        glob,
        shebang,
        regex,
        exclude_regex,
    })
}

fn grouped(pattern: &str) -> String {
    let plain = format!("(?:{pattern})");
    if Regex::new(&plain).is_ok() {
        plain
    } else {
        format!("(?:{pattern}\n)")
    }
}

fn rasp_check(rule: &str, fix: bool) -> String {
    if fix {
        format!("rasp check --fix --rule {rule} {{files}}")
    } else {
        format!("rasp check --rule {rule} {{files}}")
    }
}

fn harmless_arguments(id: &str) -> &'static [&'static str] {
    match id {
        "ruff" | "ruff-check" => &[
            "--fix",
            "--exit-non-zero-on-fix",
            "--show-fixes",
            "--force-exclude",
            "--quiet",
            "-q",
        ],
        "ruff-format" => &["--check", "--diff", "--force-exclude", "--quiet", "-q"],
        "black" => &["--check", "--safe", "--quiet", "-q"],
        "isort" => &[
            "--profile",
            "--profile=black",
            "black",
            "--filter-files",
            "--check-only",
            "--check",
            "-c",
            "--diff",
            "--quiet",
            "-q",
        ],
        "prettier" => &[
            "--write",
            "-w",
            "--check",
            "-c",
            "--list-different",
            "-l",
            "--ignore-unknown",
            "-u",
        ],
        "eslint" => &["--fix", "--quiet", "--cache"],
        "typos" => &["--force-exclude"],
        "trailing-whitespace" => &["--markdown-linebreak-ext=md"],
        "mixed-line-ending" => &["--fix=lf", "--fix", "lf"],
        "check-merge-conflict" => &["--assume-in-merge"],
        "detect-aws-credentials" => &["--allow-missing-credentials"],
        _ => &[],
    }
}

fn known_pre_commit(id: &str, args: &[String]) -> Option<Mapped> {
    let harmless = harmless_arguments(id);
    let words: Vec<&str> = args.iter().flat_map(|arg| arg.split_whitespace()).collect();
    if !words.iter().all(|word| harmless.contains(word))
        || (id == "mixed-line-ending" && args.is_empty())
    {
        return None;
    }
    let joined = words
        .into_iter()
        .filter(|word| word.starts_with('-') && *word != "--profile")
        .collect::<Vec<_>>()
        .join(" ");
    let line = |tool: &str| format!("{tool} {joined}");
    Some(match id {
        "ruff" | "ruff-check" => map_tool(&line("ruff check"), "{files}"),
        "ruff-format" => map_tool(&line("ruff format"), "{files}"),
        "prettier" => map_tool(&line("prettier --write"), "{files}"),
        "eslint" => map_tool(&line("eslint"), "{files}"),
        "biome-check" => map_tool("biome check --write", "{files}"),
        "biome-ci" => map_tool("biome ci", "{files}"),
        "biome-format" => map_tool("biome format --write", "{files}"),
        "biome-lint" => map_tool("biome lint --write", "{files}"),
        "black" => map_tool(&line("black"), "{files}"),
        "isort" => map_tool(&line("isort"), "{files}"),
        "flake8" => map_tool("flake8", "{files}"),
        "typos" | "codespell" => Mapped::Command("rasp spell {files}".to_owned()),
        "trailing-whitespace" => Mapped::Command(rasp_check("trailing-whitespace", true)),
        "end-of-file-fixer" => Mapped::Command(rasp_check("final-newline", true)),
        "mixed-line-ending" => Mapped::Command(rasp_check("no-crlf", true)),
        "check-merge-conflict" => Mapped::Command(rasp_check("conflict-markers", false)),
        "check-json" => Mapped::Command(rasp_check("json-syntax", false)),
        "check-toml" => Mapped::Command(rasp_check("toml-syntax", false)),
        "detect-private-key" | "detect-aws-credentials" => {
            Mapped::Command(rasp_check("secrets", false))
        }
        "check-added-large-files" => {
            Mapped::Command("rasp check --deny-warnings --rule max-file-size {files}".to_owned())
        }
        "conventional-pre-commit" | "commitizen" | "commitlint" => Mapped::Conventional,
        _ => return None,
    })
}

fn stage_hook(stage: &str) -> Option<&'static str> {
    Some(match stage {
        "commit" | "pre-commit" => "pre-commit",
        "push" | "pre-push" => "pre-push",
        "merge-commit" | "pre-merge-commit" => "pre-merge-commit",
        "commit-msg" => "commit-msg",
        "prepare-commit-msg" => "prepare-commit-msg",
        "post-checkout" => "post-checkout",
        "post-commit" => "post-commit",
        "post-merge" => "post-merge",
        "post-rewrite" => "post-rewrite",
        "pre-rebase" => "pre-rebase",
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct Kept<'a> {
    id: &'a str,
    hook: &'a str,
    local: bool,
    always: bool,
    with_names: bool,
}

impl Kept<'_> {
    fn command(
        self,
        delegated: &mut Vec<String>,
        mapped: Option<&Mapped>,
        filters: Option<&Filters>,
    ) -> HookCommand {
        let Self {
            id,
            hook,
            local,
            always,
            with_names,
        } = self;
        let by_files = takes_files(hook);
        let runs_without_files = local && always && by_files;
        let unfiltered = !by_files || runs_without_files;
        match (mapped, filters) {
            (Some(Mapped::Command(run)), Some(filters))
                if (by_files || local) && !(runs_without_files && run.contains("{files}")) =>
            {
                HookCommand {
                    name: Some(id.to_owned()),
                    run: run.replace(" {files}", handed_to_local(hook)),
                    glob: if unfiltered {
                        Vec::new()
                    } else {
                        filters.glob.clone()
                    },
                    shebang: if unfiltered {
                        Vec::new()
                    } else {
                        filters.shebang.clone()
                    },
                    regex: filters.regex.clone().filter(|_| !unfiltered),
                    exclude_regex: filters.exclude_regex.clone().filter(|_| !unfiltered),
                    ..HookCommand::default()
                }
            }
            _ => HookCommand {
                name: Some(id.to_owned()),
                run: delegate(
                    delegated,
                    id,
                    hook,
                    !always || (hook == "pre-push" && with_names),
                ),
                always_run: always && hook == "pre-push" && with_names,
                ..HookCommand::default()
            },
        }
    }
}

const PRE_COMMIT_TOP: &[&str] = &[
    "default_install_hook_types",
    "default_language_version",
    "default_stages",
    "exclude",
    "fail_fast",
    "files",
    "minimum_pre_commit_version",
    "repos",
];

fn pre_commit_settings(
    migration: &mut Migration,
    doc: &Yaml,
    imported: &BTreeMap<String, usize>,
    delegated: &[String],
) {
    if let Some(stops) = doc.get("fail_fast").and_then(Yaml::as_bool) {
        let mut shared = Vec::new();
        for (name, hook) in &mut migration.hooks {
            let others = imported.get(name).copied().unwrap_or(0);
            if hook.commands.len() == others || hook.fail_fast.unwrap_or(true) == stops {
                continue;
            }
            if others == 0 {
                hook.fail_fast = Some(stops);
            } else {
                shared.push(name.clone());
            }
        }
        for name in shared {
            migration.lose(format!(
                "`fail_fast: {stops}` of .pre-commit-config.yaml was dropped for {name}, which has commands of another tool too; set it in rasp.toml"
            ));
        }
    }
    if delegated.is_empty() && doc.get("default_language_version").is_some() {
        migration.note(
            "`default_language_version` of .pre-commit-config.yaml was dropped; no imported hook runs in an environment of pre-commit".to_owned(),
        );
    }
    if doc.get("default_install_hook_types").is_some() {
        migration.note(
            "`default_install_hook_types` of .pre-commit-config.yaml was dropped; rasp installs every hook in rasp.toml".to_owned(),
        );
    }
    let keys = doc.as_mapping().into_iter().flatten();
    for key in keys.filter_map(|(key, _)| key.as_str()) {
        if key == "ci" {
            migration.lose(
                "`ci` of .pre-commit-config.yaml was not imported; pre-commit.ci reads it"
                    .to_owned(),
            );
        } else if !PRE_COMMIT_TOP.contains(&key) {
            migration.lose(format!(
                "`{key}` of .pre-commit-config.yaml was dropped; port it by hand"
            ));
        }
    }
}

fn dropped_options(migration: &mut Migration, doc: &Yaml, spec: &Yaml, id: &str) {
    if let Some(file) = yaml_str(spec, "log_file") {
        migration.lose(format!(
            "`log_file: {file}` of pre-commit hook `{id}` was dropped; port it by hand"
        ));
    }
    let stops = |node: &Yaml| node.get("fail_fast").and_then(Yaml::as_bool);
    if stops(spec) == Some(true) && stops(doc) == Some(false) {
        migration.lose(format!(
            "`fail_fast` of pre-commit hook `{id}` was dropped; rasp has it for all commands of a hook"
        ));
    }
}

fn pre_commit(top: &Path, migration: &mut Migration) -> Result<()> {
    let path = top.join(".pre-commit-config.yaml");
    let Some(text) = read(&path)? else {
        return Ok(());
    };
    let doc = with_merged_keys(&text).context("invalid .pre-commit-config.yaml")?;
    let default_stages = {
        let stages = yaml_list(&doc, "default_stages");
        if stages.is_empty() {
            vec!["pre-commit".to_owned()]
        } else {
            stages
        }
    };
    let repos = doc
        .get("repos")
        .and_then(Yaml::as_sequence)
        .cloned()
        .unwrap_or_default();
    let mut delegated: Vec<String> = Vec::new();
    let lost = migration.lost;
    let imported: BTreeMap<String, usize> = migration
        .hooks
        .iter()
        .map(|(name, hook)| (name.clone(), hook.commands.len()))
        .collect();
    for repo in &repos {
        let url = yaml_str(repo, "repo").unwrap_or_default();
        let hooks = repo
            .get("hooks")
            .and_then(Yaml::as_sequence)
            .cloned()
            .unwrap_or_default();
        for spec in &hooks {
            let Some(id) = yaml_str(spec, "id") else {
                continue;
            };
            if url == "meta" {
                migration.notes.push(format!(
                    "pre-commit meta hook `{id}` has no rasp equivalent"
                ));
                continue;
            }
            let mut stages = yaml_list(spec, "stages");
            if stages.is_empty() && url != "local" {
                stages.extend(manifest_stage(&id).map(str::to_owned));
            }
            if stages.is_empty() {
                stages.clone_from(&default_stages);
            }
            let args = yaml_list(spec, "args");
            let pass_filenames = !matches!(spec.get("pass_filenames"), Some(Yaml::Bool(false)));
            let always = matches!(spec.get("always_run"), Some(Yaml::Bool(true)));
            let local = url == "local";
            let filters = hook_filters(spec, &doc, &id, local);
            let mapped = if filters.is_none() {
                None
            } else if local {
                local_entry(spec, &id, &args, pass_filenames).map(Mapped::Command)
            } else {
                known_pre_commit(&id, &args).filter(|mapped| {
                    *mapped != Mapped::Unknown
                        && !runs_another_tool(spec)
                        && (*mapped == Mapped::Conventional || !adds_to_the_tool(spec, &id))
                })
            };
            for stage in &stages {
                let Some(hook) = stage_hook(stage) else {
                    migration.lose(format!(
                        "pre-commit hook `{id}` in stage `{stage}` was not imported"
                    ));
                    continue;
                };
                if mapped == Some(Mapped::Conventional) {
                    migration.conventional(top, hook);
                    continue;
                }
                let kept = Kept {
                    id: &id,
                    hook,
                    local,
                    always,
                    with_names: pass_filenames,
                };
                let command = kept.command(&mut delegated, mapped.as_ref(), filters.as_ref());
                if !delegated.contains(&id) {
                    note_output_keys(migration, spec, &id);
                }
                if delegated.contains(&id)
                    && let Some(known) = migration
                        .hook(hook)
                        .commands
                        .iter_mut()
                        .find(|known| known.run == command.run)
                {
                    known.always_run |= command.always_run;
                    continue;
                }
                migration.command(hook, command);
            }
            if !delegated.contains(&id) {
                dropped_options(migration, &doc, spec, &id);
            }
        }
    }
    migration
        .imported
        .push(".pre-commit-config.yaml".to_owned());
    pre_commit_settings(migration, &doc, &imported, &delegated);
    run_once_through_pre_commit(migration, &imported, &delegated);
    retire(top, migration, path, &delegated, lost);
    if pre_commit_scripts_installed(top) {
        migration.notes.push(
            "pre-commit wrote scripts into the git hooks directory; run `rasp hooks install --force` to replace them".to_owned(),
        );
    }
    Ok(())
}

fn note_output_keys(migration: &mut Migration, spec: &Yaml, id: &str) {
    for key in ["log_file", "verbose"] {
        if spec
            .get(key)
            .is_some_and(|value| !matches!(value, Yaml::Bool(false) | Yaml::Null))
        {
            migration.lose(format!(
                "`{key}` of pre-commit hook `{id}` was dropped; port it by hand"
            ));
        }
    }
}

fn means_the_same_in_a_shell(entry: &str) -> bool {
    let mut open = None;
    let mut is_escaped = false;
    for c in entry.chars() {
        if std::mem::take(&mut is_escaped) {
            continue;
        }
        match (open, c) {
            (Some('\''), '\'') | (Some('"'), '"') => open = None,
            (Some('\''), _) => {}
            (Some(_), '$' | '`' | '\\')
            | (
                None,
                '$' | '`' | ';' | '&' | '|' | '<' | '>' | '(' | ')' | '*' | '?' | '[' | '{' | '~'
                | '#' | '!' | '\n',
            ) => return false,
            (None, '\'' | '"') => open = Some(c),
            (None, '\\') => is_escaped = true,
            _ => {}
        }
    }
    open.is_none()
}

fn local_entry(spec: &Yaml, id: &str, args: &[String], with_files: bool) -> Option<String> {
    let language = yaml_str(spec, "language")?;
    if !matches!(
        language.as_str(),
        "system" | "script" | "unsupported" | "unsupported_script"
    ) {
        return None;
    }
    let mut run = yaml_str(spec, "entry").unwrap_or_else(|| id.to_owned());
    if !means_the_same_in_a_shell(&run) {
        return None;
    }
    let is_script = matches!(language.as_str(), "script" | "unsupported_script");
    if is_script && !run.split_whitespace().next()?.contains('/') {
        run.insert_str(0, "./");
    }
    for arg in args {
        run.push(' ');
        run.push_str(&super::run::quote(arg));
    }
    if super::run::has_placeholder(&run) {
        return None;
    }
    if with_files {
        run.push_str(" {files}");
    }
    Some(run)
}

fn run_once_through_pre_commit(
    migration: &mut Migration,
    imported: &BTreeMap<String, usize>,
    delegated: &[String],
) {
    for (name, hook) in &mut migration.hooks {
        let ours = hook
            .commands
            .split_off(imported.get(name).copied().unwrap_or(0));
        let left: Vec<String> = ours
            .iter()
            .filter(|command| command.run.starts_with("pre-commit run "))
            .filter_map(|command| command.name.clone())
            .filter(|name| delegated.contains(name))
            .collect();
        let (mut ours, doubled): (Vec<HookCommand>, Vec<HookCommand>) =
            ours.into_iter().partition(|command| {
                command.run.starts_with("pre-commit run ")
                    || command
                        .name
                        .as_ref()
                        .is_none_or(|name| !left.contains(name))
            });
        for command in &mut ours {
            command.always_run |= doubled
                .iter()
                .any(|other| other.name == command.name && other.always_run);
        }
        hook.commands.append(&mut ours);
    }
}

fn takes_files(hook: &str) -> bool {
    matches!(hook, "pre-commit" | "pre-merge-commit" | "pre-push")
}

fn handed_to_local(hook: &str) -> &'static str {
    match hook {
        "pre-commit" | "pre-merge-commit" | "pre-push" => " {files}",
        "commit-msg" | "prepare-commit-msg" => " {1}",
        _ => "",
    }
}

fn runs_another_tool(spec: &Yaml) -> bool {
    spec.get("entry").is_some() || spec.get("language").is_some()
}

fn adds_to_the_tool(spec: &Yaml, id: &str) -> bool {
    let tool = match id {
        "ruff-check" | "ruff-format" => "ruff",
        other => other,
    };
    yaml_list(spec, "additional_dependencies")
        .iter()
        .any(|dependency| {
            dependency
                .split(['@', '=', '<', '>', '~', '!', '[', ' '])
                .next()
                != Some(tool)
        })
}

fn manifest_stage(id: &str) -> Option<&'static str> {
    matches!(
        id,
        "conventional-pre-commit" | "commitlint" | "commitizen" | "gitlint"
    )
    .then_some("commit-msg")
}

fn delegate(delegated: &mut Vec<String>, id: &str, hook: &str, with_files: bool) -> String {
    if !delegated.iter().any(|known| known == id) {
        delegated.push(id.to_owned());
    }
    let handed = match hook {
        "commit-msg" => " --commit-msg-filename {1}",
        "prepare-commit-msg" => {
            " --commit-msg-filename {1} --prepare-commit-message-source={2} --commit-object-name={3}"
        }
        "post-checkout" => " --from-ref {1} --to-ref {2} --checkout-type {3}",
        "post-merge" => " --is-squash-merge {1}",
        "post-rewrite" => " --rewrite-command {1}",
        "pre-rebase" => " --pre-rebase-upstream {1}",
        "post-commit" => "",
        _ if !with_files => "",
        _ => " --files {files}",
    };
    let id = super::run::quote(id);
    format!("pre-commit run {id} --hook-stage {hook}{handed}")
}

fn retire(top: &Path, migration: &mut Migration, path: PathBuf, delegated: &[String], lost: usize) {
    if delegated.is_empty() {
        migration.settle(top, Source::Path(path), lost);
        return;
    }
    migration.notes.push(format!(
        "kept .pre-commit-config.yaml for the hooks that still run through pre-commit: {}",
        delegated
            .iter()
            .map(|id| format!("`{id}`"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
}

fn pre_commit_scripts_installed(top: &Path) -> bool {
    let Ok(entries) = git::hooks_dir(top).and_then(|dir| Ok(std::fs::read_dir(dir)?)) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        rasp_write::read_disk_to_string(entry.path())
            .is_ok_and(|text| text.contains("File generated by pre-commit"))
    })
}

pub(crate) fn collect(top: &Path) -> Result<Migration> {
    let mut migration = Migration::default();
    husky(top, &mut migration)?;
    old_husky(top, &mut migration)?;
    lefthook(top, &mut migration)?;
    pre_commit(top, &mut migration)?;
    simple_git_hooks(top, &mut migration)?;
    if !migration.calls_lint_staged && migration.hooks.is_empty() {
        super::lint_staged::import_without_a_call(top, &mut migration)?;
    }
    let mut lint_staged = std::mem::take(&mut migration.lint_staged);
    let mut is_still_called = false;
    for command in migration.hooks.values().flat_map(|hook| &hook.commands) {
        is_still_called |= super::lint_staged::still_calls(top, &command.run)?;
    }
    if is_still_called && !lint_staged.is_empty() {
        lint_staged.clear();
        migration
            .note("the lint-staged config is kept, since a hook still runs lint-staged".to_owned());
    }
    migration.sources.extend(lint_staged);
    for hook in migration.hooks.values_mut() {
        if hook.stage_fixed == Some(true) {
            hook.stage_fixed = None;
        }
    }
    let lints = migration
        .hooks
        .values()
        .flat_map(|hook| &hook.commands)
        .any(|command| command.run.starts_with("rasp lint"));
    if lints
        && !top.join(".oxlintrc.json").is_file()
        && crate::lint_javascript::file_in(top).is_none()
        && let Some(eslint) = ESLINT_CONFIGS.iter().find(|name| top.join(name).is_file())
    {
        migration.notes.push(format!(
            "rasp lint reads [lint.javascript] in rasp.toml, not {eslint}; run `rasp config migrate` to import its rules"
        ));
    }
    let formats = migration
        .hooks
        .values()
        .flat_map(|hook| &hook.commands)
        .any(|command| command.run.starts_with("rasp fmt"));
    if formats && configures_black(top) && !configures_ruff(top) {
        migration.notes.push(
            "rasp fmt formats Python with ruff, which reads [tool.ruff], not [tool.black]; run `rasp config migrate` to import its settings".to_owned(),
        );
    }
    Ok(migration)
}

fn configures_tool(top: &Path, name: &str) -> bool {
    rasp_write::read_disk_to_string(top.join("pyproject.toml"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|table| table.get("tool").and_then(|tool| tool.get(name)).is_some())
}

fn configures_black(top: &Path) -> bool {
    configures_tool(top, "black")
}

fn configures_ruff(top: &Path) -> bool {
    top.join("ruff.toml").is_file()
        || top.join(".ruff.toml").is_file()
        || configures_tool(top, "ruff")
}

#[derive(serde::Serialize)]
struct Wrapper<'a> {
    hooks: &'a Hooks,
}

pub(crate) fn render(hooks: &Hooks) -> Result<String> {
    Ok(toml::to_string(&Wrapper { hooks })?)
}

fn is_named(text: &str, name: &str) -> bool {
    let joins = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text
            .get(at + name.len()..)
            .and_then(|text| text.chars().next());
        !before.is_some_and(joins) && !after.is_some_and(joins)
    })
}

fn used_by_hooks(files: &[(PathBuf, Seen)], hooks: &Hooks) -> BTreeSet<PathBuf> {
    let helpers: Vec<(&PathBuf, String)> = files
        .iter()
        .filter_map(|(file, _)| {
            let mut parts = file.components().rev();
            let name = parts.next()?.as_os_str().to_str()?;
            let folder = parts.next()?.as_os_str();
            let is_hook = GIT_HOOKS.contains(&name);
            let is_of_husky = folder == "_" && (is_hook || matches!(name, "h" | "husky.sh"));
            if is_of_husky || name == ".gitignore" {
                return None;
            }
            let name = if is_hook {
                format!(".husky/{name}")
            } else {
                name.to_owned()
            };
            Some((file, name))
        })
        .filter(|(file, _)| file.components().any(|part| part.as_os_str() == ".husky"))
        .collect();
    let mut texts: Vec<String> = hooks
        .values()
        .flat_map(|hook| &hook.commands)
        .map(|command| command.run.clone())
        .collect();
    let mut used = BTreeSet::new();
    while let Some(text) = texts.pop() {
        for (file, name) in &helpers {
            if !is_named(&text, name) || !used.insert((*file).clone()) {
                continue;
            }
            if let Ok(target) = std::fs::read_link(file) {
                texts.push(target.to_string_lossy().into_owned());
            }
            match rasp_write::read(file) {
                Ok(bytes) => texts.push(String::from_utf8_lossy(&bytes).into_owned()),
                Err(error) if rasp_write::is_absent(&error) => {}
                Err(_) => used.extend(helpers.iter().map(|(file, _)| (*file).clone())),
            }
        }
    }
    used
}

struct Snapshot {
    files: Vec<(PathBuf, Seen)>,
    folders: Vec<PathBuf>,
    used: BTreeSet<PathBuf>,
}

impl Snapshot {
    fn of(migration: &Migration) -> Self {
        let mut taken = Self {
            files: Vec::new(),
            folders: Vec::new(),
            used: BTreeSet::new(),
        };
        let mut left: Vec<PathBuf> = migration
            .sources
            .iter()
            .filter_map(|source| match source {
                Source::Path(path) => Some(path.clone()),
                _ => None,
            })
            .collect();
        while let Some(path) = left.pop() {
            if path.is_dir() && !path.is_symlink() {
                let entries = std::fs::read_dir(&path).into_iter().flatten().flatten();
                left.extend(entries.map(|entry| entry.path()));
                taken.folders.push(path);
            } else {
                let seen = Seen::at(&path);
                taken.files.push((path, seen));
            }
        }
        taken.used = used_by_hooks(&taken.files, &migration.hooks);
        taken
    }

    fn remove(&self) -> BTreeMap<PathBuf, String> {
        let mut left = BTreeMap::new();
        for (path, seen) in &self.files {
            if self.used.contains(path) {
                if Seen::at(path) != *seen {
                    let why = "it changed while rasp was running";
                    drop(left.insert(path.clone(), why.to_owned()));
                }
                continue;
            }
            if let Err(error) = seen.remove(path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                drop(left.insert(path.clone(), error.to_string()));
            }
        }
        for folder in self.folders.iter().rev() {
            let Err(error) = std::fs::remove_dir(folder) else {
                continue;
            };
            let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
            let mut inside: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
            if inside.is_empty() && error.kind() != std::io::ErrorKind::NotFound {
                drop(left.insert(folder.clone(), error.to_string()));
            }
            inside.retain(|path| {
                !self.folders.contains(path)
                    && !self.used.contains(path)
                    && !left.contains_key(path)
            });
            let new = "it was created while rasp was running";
            left.extend(inside.into_iter().map(|path| (path, new.to_owned())));
        }
        left
    }
}

fn cleanup(
    top: &Path,
    sources: &[Source],
    snapshot: &Snapshot,
    out: &mut impl std::io::Write,
) -> Result<()> {
    let left = snapshot.remove();
    let unset = forget(top, sources, out);
    if left.is_empty() {
        if !snapshot.used.is_empty() {
            let used: Vec<String> = snapshot.used.iter().map(|path| shown(top, path)).collect();
            writeln!(
                out,
                "removed the rest of .husky; {} stays, because a hook uses it",
                used.join(", ")
            )?;
        }
        return unset;
    }
    let left: Vec<String> = left
        .iter()
        .map(|(path, why)| format!("{} ({why})", shown(top, path)))
        .collect();
    let told = format!(
        "the hooks are imported, but these old files are still there: {}; compare them with the new hooks and remove them yourself",
        left.join(", ")
    );
    match unset {
        Ok(()) => bail!(told),
        Err(error) => Err(error.context(told)),
    }
}

fn forget(top: &Path, sources: &[Source], out: &mut impl std::io::Write) -> Result<()> {
    let mut package_keys = Vec::new();
    let mut prepare = false;
    for source in sources {
        match source {
            Source::Path(path) if path.symlink_metadata().is_ok() => {}
            Source::Path(path) => writeln!(out, "removed {}", shown(top, path))?,
            Source::PackageKey(key) => package_keys.push(*key),
            Source::PrepareScript => prepare = true,
            Source::HooksPath => {
                drop(git::output(top, &["config", "--unset", "core.hooksPath"])?);
                writeln!(out, "unset core.hooksPath")?;
            }
        }
    }
    if package_keys.is_empty() && !prepare {
        return Ok(());
    }
    let path = top.join("package.json");
    let bytes = match rasp_write::read_disk(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        read => read.context("cannot read package.json")?,
    };
    let text = crate::engine::text_of(&bytes)?;
    if crate::keep::leaves_alone(&path, text, crate::keep::Change::Content) {
        return Ok(());
    }
    let mut package: Json = serde_json::from_str(text).context("invalid package.json")?;
    if let Some(map) = package.as_object_mut() {
        for key in package_keys {
            if map.shift_remove(key).is_some() {
                writeln!(out, "removed `{key}` from package.json")?;
            }
        }
        if prepare
            && let Some(scripts) = map.get_mut("scripts").and_then(Json::as_object_mut)
            && let Some(script) = scripts.get("prepare").and_then(Json::as_str)
        {
            let rest = without_husky(script);
            if rest.is_empty() {
                drop(scripts.shift_remove("prepare"));
                writeln!(out, "removed the husky `prepare` script from package.json")?;
            } else {
                writeln!(
                    out,
                    "removed husky from the `prepare` script in package.json"
                )?;
                drop(scripts.insert("prepare".to_owned(), Json::String(rest)));
            }
        }
    }
    crate::engine::rewrite(&path, &bytes, &serde_json::to_string_pretty(&package)?)
        .context("cannot write package.json")
}

fn shown(top: &Path, path: &Path) -> String {
    path.strip_prefix(top)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

pub(crate) fn run(dry_run: bool, remove_sources: bool) -> Result<ExitCode> {
    let top = git::toplevel(&std::env::current_dir()?)?;
    let snapshot = Snapshot::of(&if remove_sources {
        collect(&top)?
    } else {
        Migration::default()
    });
    let migration = collect(&top)?;
    let mut out = std::io::stdout().lock();
    if migration.hooks.is_empty() {
        let mut err = std::io::stderr().lock();
        for note in &migration.notes {
            writeln!(err, "note: {}", crate::style::visible_lines(note))?;
        }
        if migration.imported.is_empty() {
            writeln!(
                out,
                "nothing to migrate: no .husky/, lefthook.yml, .pre-commit-config.yaml, simple-git-hooks or lint-staged config found"
            )?;
        } else {
            writeln!(
                out,
                "nothing to migrate: {} has no command rasp can import",
                migration.imported.join(", ")
            )?;
        }
        crate::footer::say("Found nothing to migrate");
        return Ok(ExitCode::SUCCESS);
    }
    let converted = format!(
        "Migrated {}",
        crate::style::plural(migration.hooks.len(), "hook")
    );
    let rendered = render(&migration.hooks)?;
    let target = config::FILE_NAMES
        .iter()
        .map(|name| top.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| top.join("rasp.toml"));
    if dry_run {
        out.write_all(rendered.as_bytes())?;
    } else {
        let read = read(&target)?;
        let existing = read.clone().unwrap_or_default();
        let parsed = config::Config::parse(&existing, &target)?;
        let is_imported = remove_sources && render(&parsed.hooks)? == rendered;
        if !parsed.hooks.is_empty() && !is_imported {
            bail!(
                "{} already has [hooks]; remove them first or merge by hand (see `rasp hooks migrate --dry-run`)",
                shown(&top, &target)
            );
        }
        let mut text = existing;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&rendered);
        if !is_imported {
            crate::write::amend(&target, read.as_deref(), &text)
                .with_context(|| format!("cannot write {}", shown(&top, &target)))?;
        }
        writeln!(
            out,
            "imported {} into {}",
            migration.imported.join(", "),
            shown(&top, &target)
        )?;
        for (name, hook) in &migration.hooks {
            let mut line = format!("  {name}: {}", super::config_summary(hook));
            if hook.parallel {
                line.push_str(", parallel");
            }
            writeln!(out, "{}", crate::style::visible(&line))?;
        }
    }
    let mut notes = String::new();
    for note in &migration.notes {
        writeln!(notes, "note: {}", crate::style::visible_lines(note))?;
    }
    if dry_run {
        std::io::stderr().lock().write_all(notes.as_bytes())?;
        crate::footer::say_beside_data(converted);
        return Ok(ExitCode::SUCCESS);
    }
    out.write_all(notes.as_bytes())?;
    if remove_sources {
        for kept in &migration.kept {
            writeln!(out, "{kept}")?;
        }
        cleanup(&top, &migration.sources, &snapshot, &mut out)?;
    } else {
        writeln!(
            out,
            "rerun with --remove-sources to delete the old configs, then run `rasp hooks install`"
        )?;
    }
    if remove_sources {
        writeln!(out, "next: run `rasp hooks install --force`")?;
    }
    crate::footer::say(converted);
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::{Mapped, known_pre_commit, map_tool};

    #[test]
    fn pre_commit_arguments_that_rasp_does_not_know_are_not_dropped() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            known_pre_commit("black", &args(&["--line-length", "100"])),
            None,
            "black"
        );
        assert_eq!(
            known_pre_commit("isort", &args(&["--profile", "black"])),
            Some(Mapped::Command(
                "rasp lint --fix --select I {files}".to_owned()
            )),
            "isort"
        );
        assert_eq!(
            known_pre_commit("ruff", &args(&["--fix", "--config", "ruff.toml"])),
            None,
            "ruff"
        );
    }

    #[test]
    fn maps_known_tools() {
        let cmd = |line: &str| map_tool(line, "{staged_files}");
        assert_eq!(
            cmd("npx prettier --write"),
            Mapped::Command("rasp fmt {staged_files}".to_owned()),
            "prettier"
        );
        assert_eq!(
            cmd("eslint --fix --max-warnings=0"),
            Mapped::Command("rasp lint --fix {staged_files}".to_owned()),
            "eslint"
        );
        assert_eq!(
            map_tool("pnpm exec ruff format --check src", ""),
            Mapped::Command("rasp fmt --check src".to_owned()),
            "ruff"
        );
        assert_eq!(
            cmd("npx --no -- lint-staged"),
            Mapped::LintStaged,
            "lint-staged"
        );
        assert_eq!(
            cmd("npx --no -- commitlint --edit $1"),
            Mapped::Conventional,
            "commitlint"
        );
        assert_eq!(
            cmd("isort src"),
            Mapped::Command("rasp lint --fix --select I src {staged_files}".to_owned()),
            "isort"
        );
        assert_eq!(
            cmd("isort --check-only"),
            Mapped::Command("rasp lint --select I {staged_files}".to_owned()),
            "isort check"
        );
        assert_eq!(
            cmd("shellcheck {staged_files}"),
            Mapped::Command("rasp lint {staged_files}".to_owned()),
            "shellcheck"
        );
        for (line, mapped) in [
            ("eslint --fix --max-warnings 0", "rasp lint --fix"),
            ("eslint --rule x:2 --fix", "rasp lint --fix"),
            ("eslint -c own.js --fix", "rasp lint --fix"),
            ("prettier --write --config .prettierrc", "rasp fmt"),
            ("prettier --tab-width 8 --write", "rasp fmt"),
        ] {
            let mapped = Mapped::Command(format!("{mapped} {{staged_files}}"));
            assert_eq!(cmd(line), mapped, "{line}");
        }
        assert_eq!(
            map_tool("npx eslint --max-warnings 0 --ext .js,.ts src", ""),
            Mapped::Command("rasp lint src".to_owned()),
            "a value and a path"
        );
        assert_eq!(cmd("cargo test"), Mapped::Unknown, "other");
        for (line, expected) in [
            ("eslint --color src", "rasp lint src {staged_files}"),
            ("codespell -q 3 src", "rasp spell src {staged_files}"),
            ("typos -w", "rasp spell --fix {staged_files}"),
            ("shellcheck -P lib a.sh", "rasp lint a.sh {staged_files}"),
            ("oxlint --deny correctness", "rasp lint {staged_files}"),
            (
                "prettier --write --list-different src",
                "rasp fmt src {staged_files}",
            ),
            ("biome lint --write --staged", "rasp lint --fix --staged"),
            (
                "biome ci",
                "rasp lint {staged_files} && rasp fmt --check {staged_files}",
            ),
        ] {
            assert_eq!(cmd(line), Mapped::Command(expected.to_owned()), "{line}");
        }
        for line in [
            "black --diff src",
            "prettier src",
            "eslint --who src",
            "ruff clean",
        ] {
            assert_eq!(cmd(line), Mapped::Unknown, "{line}");
        }
        assert_eq!(
            map_tool("biome check --write", "{files}"),
            Mapped::Command("rasp lint --fix {files} && rasp fmt {files}".to_owned()),
            "biome"
        );
    }
}
