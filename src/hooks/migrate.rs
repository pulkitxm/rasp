use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use regex::Regex;
use serde_json::Value as Json;
use serde_yaml_ng::Value as Yaml;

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
    pub(super) sources: Vec<Source>,
    pub(super) calls_lint_staged: bool,
    pub(super) kept: Vec<PathBuf>,
    pub(super) lint_staged: Vec<Source>,
}

impl Migration {
    pub(super) fn keep_hook(&mut self, top: &Path, hook: &str) {
        self.kept.push(top.join(".husky").join(hook));
    }

    pub(super) fn note(&mut self, note: String) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    pub(super) fn hook(&mut self, name: &str) -> &mut HookConfig {
        self.hooks.entry(name.to_owned()).or_default()
    }

    pub(super) fn command(&mut self, hook: &str, command: HookCommand) {
        self.hook(hook).commands.push(command);
    }

    fn conventional(&mut self, hook: &str) {
        self.hook(hook).conventional = Some(Conventional::Enabled(true));
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Mapped {
    Command(String),
    LintStaged(String),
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
    &["npm", "run"],
    &["pnpm", "exec"],
    &["pnpm", "dlx"],
    &["pnpm", "run"],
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

fn strip_runner<'a>(tokens: &'a [&'a str]) -> &'a [&'a str] {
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

const SWITCHES: &[&str] = &[
    "--",
    "--apply",
    "--apply-unsafe",
    "--cache",
    "--check",
    "--check-only",
    "--diff",
    "--fix",
    "--ignore-unknown",
    "--list-different",
    "--no-cache",
    "--no-error-on-unmatched-pattern",
    "--no-warn-ignored",
    "--quiet",
    "--staged",
    "--unsafe",
    "--unsafe-fixes",
    "--write",
    "-c",
    "-l",
    "-q",
    "-u",
    "-w",
];

fn positional<'a>(tool: &str, args: &[&'a str]) -> Vec<&'a str> {
    let mut paths = Vec::new();
    let mut after = None;
    for arg in args.iter().copied() {
        let is_value = |option: &str| {
            let is_switch = SWITCHES.contains(&option) && !(option == "-c" && tool == "eslint");
            !option.contains('=') && !is_switch
        };
        if after != Some("--") && arg.starts_with('-') {
            after = Some(arg);
        } else if after.is_none_or(|option| !is_value(option)) {
            paths.push(arg);
        } else {
            after = None;
        }
    }
    paths
}

fn with_files(tool: &str, base: &str, args: &[&str], files: &str) -> String {
    let mut words = vec![base];
    words.extend(positional(tool, args));
    if !files.is_empty() && !words.iter().any(|word| word.contains('{')) {
        words.push(files);
    }
    words.join(" ")
}

pub(super) fn map_tool(line: &str, files: &str) -> Mapped {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let tokens = strip_runner(&tokens);
    let Some((tool, args)) = tokens.split_first() else {
        return Mapped::Unknown;
    };
    let tool = tool.rsplit('/').next().unwrap_or(tool);
    match tool {
        "lint-staged" => Mapped::LintStaged(args.join(" ")),
        "commitlint" | "cz" | "commitizen" | "conventional-pre-commit" => Mapped::Conventional,
        "prettier" => {
            let check = has(args, &["--check", "-c", "--list-different", "-l"]);
            let base = if check {
                "rasp fmt --check"
            } else {
                "rasp fmt"
            };
            Mapped::Command(with_files(tool, base, args, files))
        }
        "eslint" | "oxlint" => {
            let base = if has(args, &["--fix"]) {
                "rasp lint --fix"
            } else {
                "rasp lint"
            };
            Mapped::Command(with_files(tool, base, args, files))
        }
        "biome" => {
            let (sub, rest) = args
                .split_first()
                .map_or(("check", &[][..]), |(s, r)| (*s, r));
            let applies = has(rest, &["--write", "--apply", "--apply-unsafe", "--fix"]);
            let lint_cmd = if applies {
                "rasp lint --fix"
            } else {
                "rasp lint"
            };
            let fmt_cmd = if applies {
                "rasp fmt"
            } else {
                "rasp fmt --check"
            };
            Mapped::Command(match sub {
                "format" => with_files(tool, fmt_cmd, rest, files),
                "lint" => with_files(tool, lint_cmd, rest, files),
                _ => format!(
                    "{} && {}",
                    with_files(tool, lint_cmd, rest, files),
                    with_files(tool, fmt_cmd, rest, files)
                ),
            })
        }
        "ruff" => {
            let (sub, rest) = match args.split_first() {
                Some((sub, rest)) if !sub.starts_with('-') => (*sub, rest),
                _ => ("check", args),
            };
            let check = has(rest, &["--check", "--diff"]);
            Mapped::Command(match sub {
                "format" if check => with_files(tool, "rasp fmt --check", rest, files),
                "format" => with_files(tool, "rasp fmt", rest, files),
                _ if has(rest, &["--fix"]) => with_files(tool, "rasp lint --fix", rest, files),
                _ => with_files(tool, "rasp lint", rest, files),
            })
        }
        "black" => Mapped::Command(with_files(
            tool,
            if has(args, &["--check"]) {
                "rasp fmt --check"
            } else {
                "rasp fmt"
            },
            args,
            files,
        )),
        "isort" => Mapped::Command(with_files(
            tool,
            if has(args, &["--check-only", "--check", "-c", "--diff"]) {
                "rasp lint --select I"
            } else {
                "rasp lint --fix --select I"
            },
            args,
            files,
        )),
        "flake8" | "pylint" | "shellcheck" | "hadolint" | "actionlint" => {
            Mapped::Command(with_files(tool, "rasp lint", args, files))
        }
        "typos" | "codespell" | "cspell" => {
            Mapped::Command(with_files(tool, "rasp spell", args, files))
        }
        _ => Mapped::Unknown,
    }
}

pub(super) fn read(path: &Path) -> Result<Option<String>> {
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

pub(super) fn shell_line(
    top: &Path,
    migration: &mut Migration,
    hook: &str,
    line: &str,
) -> Result<()> {
    let mut folder = None;
    let mut moves = String::new();
    let mut runs_there = false;
    for part in line.split("&&").map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(name) = part.strip_prefix("cd ") {
            folder = Some(name.trim());
            moves.push_str(part);
            moves.push_str(" && ");
            continue;
        }
        runs_there = true;
        match map_tool(part, "") {
            Mapped::LintStaged(_) => {
                super::lint_staged::call(top, migration, hook, part, folder)?;
            }
            Mapped::Conventional => migration.conventional(hook),
            Mapped::Command(run) => migration.command(
                hook,
                HookCommand {
                    run: format!("{moves}{run}"),
                    ..HookCommand::default()
                },
            ),
            Mapped::Unknown => migration.command(
                hook,
                HookCommand {
                    run: format!("{moves}{part}"),
                    ..HookCommand::default()
                },
            ),
        }
    }
    if !runs_there && let Some(moves) = moves.strip_suffix(" && ") {
        migration.command(
            hook,
            HookCommand {
                run: moves.to_owned(),
                ..HookCommand::default()
            },
        );
    }
    Ok(())
}

const COMPOUND: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
    "function", "{", "}",
];

fn helpers_in(husky: &Path) -> Result<Vec<String>> {
    let mut others = Vec::new();
    for (folder, before) in [(husky.to_path_buf(), ""), (husky.join("_"), "_/")] {
        if !folder.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(folder)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let is_known = GIT_HOOKS.contains(&name.as_str())
                || matches!(
                    name.as_str(),
                    "_" | "h" | "husky.sh" | ".gitignore" | ".DS_Store"
                );
            if !is_known {
                others.push(format!("{before}{name}"));
            }
        }
    }
    others.sort_unstable();
    Ok(others)
}

fn husky(top: &Path, migration: &mut Migration) -> Result<()> {
    let dir = top.join(".husky");
    if !dir.is_dir() {
        return Ok(());
    }
    let mut found = false;
    for name in GIT_HOOKS {
        let Some(text) = read(&dir.join(name))? else {
            continue;
        };
        found = true;
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .filter(|line| !line.contains("husky.sh"))
            .collect();
        let compound = lines.iter().any(|line| {
            line.ends_with('\\')
                || line.contains("<<")
                || line
                    .split_whitespace()
                    .next()
                    .is_some_and(|word| COMPOUND.contains(&word) || word.ends_with("()"))
        });
        if compound {
            migration.command(
                name,
                HookCommand {
                    name: Some(format!("husky {name}")),
                    run: lines.join("\n"),
                    ..HookCommand::default()
                },
            );
            continue;
        }
        for line in lines {
            shell_line(top, migration, name, line)?;
        }
    }
    if found {
        migration.imported.push(".husky".to_owned());
        let others = helpers_in(&dir)?;
        if others.is_empty() {
            migration.sources.push(Source::Path(dir));
        } else {
            let hooks = GIT_HOOKS.iter().map(|name| dir.join(name));
            let hooks = hooks.filter(|path| path.is_file() && !dir.is_symlink());
            migration.sources.extend(hooks.map(Source::Path));
            migration.note(format!(
                "kept .husky, which also holds {}",
                others.join(", ")
            ));
        }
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
            .is_some_and(|prepare| prepare.trim().starts_with("husky"))
        {
            migration.sources.push(Source::PrepareScript);
        }
    }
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
    let kept = migration.kept.len();
    for (hook, command) in map {
        if hook == "preserveUnused" {
            continue;
        }
        let Some(command) = command.as_str() else {
            continue;
        };
        if !GIT_HOOKS.contains(&hook.as_str()) {
            migration
                .notes
                .push(format!("simple-git-hooks entry `{hook}` is not a git hook"));
            continue;
        }
        for line in command.lines().map(str::trim).filter(|l| !l.is_empty()) {
            shell_line(top, migration, hook, line)?;
        }
    }
    migration.imported.push("simple-git-hooks".to_owned());
    if migration.kept.len() == kept {
        migration.sources.push(source);
    }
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

fn lefthook_run(run: &str) -> String {
    match map_tool(run, "{files}") {
        Mapped::Command(mapped) => mapped,
        _ => run.to_owned(),
    }
}

fn lefthook_command(
    migration: &mut Migration,
    hook: &str,
    name: Option<String>,
    spec: &Yaml,
    script_dir: &str,
) {
    let run = if let Some(run) = yaml_str(spec, "run") {
        if matches!(map_tool(&run, ""), Mapped::Conventional) {
            migration.conventional(hook);
            return;
        }
        lefthook_run(&run)
    } else if let Some(script) = yaml_str(spec, "script") {
        let runner = yaml_str(spec, "runner").unwrap_or_else(|| "sh".to_owned());
        format!("{runner} {script_dir}/{hook}/{script} {{0}}")
    } else {
        migration.notes.push(format!(
            "lefthook {hook} job {} has no run or script; groups need porting by hand",
            name.as_deref().unwrap_or("(unnamed)")
        ));
        return;
    };
    let mut command = HookCommand {
        name,
        run,
        glob: yaml_list(spec, "glob"),
        root: yaml_str(spec, "root"),
        ..HookCommand::default()
    };
    match spec.get("exclude") {
        Some(Yaml::String(regex)) => command.exclude_regex = Some(regex.clone()),
        Some(Yaml::Sequence(_)) => command.exclude = yaml_list(spec, "exclude"),
        _ => {}
    }
    if let Some(Yaml::Mapping(env)) = spec.get("env") {
        for (key, value) in env {
            if let (Some(key), Some(value)) = (key.as_str(), value.as_str()) {
                drop(command.env.insert(key.to_owned(), value.to_owned()));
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
                        migration.notes.push(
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
                migration
                    .notes
                    .push(format!("lefthook skip condition `{other}` was dropped"));
                None
            }
        })
        .collect();
    (!when.is_empty()).then_some(Skip::When(when))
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
    let Some((path, text)) = names
        .iter()
        .map(|name| top.join(name))
        .find_map(|path| read(&path).ok().flatten().map(|text| (path, text)))
    else {
        return Ok(());
    };
    let doc: Yaml =
        serde_yaml_ng::from_str(&text).with_context(|| format!("invalid {}", path.display()))?;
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
            continue;
        }
        let parallel = matches!(spec.get("parallel"), Some(Yaml::Bool(true)));
        let piped = matches!(spec.get("piped"), Some(Yaml::Bool(true)));
        {
            let entry = migration.hook(hook);
            entry.parallel = parallel;
            if parallel || !piped {
                entry.fail_fast = Some(piped);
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
            ordered.sort_by_key(|(priority, _, _)| priority.unwrap_or(i64::MAX));
            for (_, name, spec) in ordered {
                lefthook_command(migration, hook, Some(name), spec, &script_dir);
            }
        }
        if let Some(Yaml::Sequence(jobs)) = spec.get("jobs") {
            for job in jobs {
                lefthook_command(migration, hook, yaml_str(job, "name"), job, &script_dir);
            }
        }
        if let Some(Yaml::Mapping(scripts)) = spec.get("scripts") {
            for (file, spec) in scripts {
                let Some(file) = file.as_str() else { continue };
                let runner = yaml_str(spec, "runner").unwrap_or_else(|| "sh".to_owned());
                let mut command = HookCommand {
                    name: Some(file.to_owned()),
                    run: format!("{runner} {script_dir}/{hook}/{file} {{0}}"),
                    ..HookCommand::default()
                };
                command.skip = lefthook_skip(migration, spec);
                migration.command(hook, command);
            }
            migration.notes.push(format!(
                "lefthook scripts still live in {script_dir}/{hook}; keep that directory"
            ));
        }
    }
    migration.imported.push(
        path.strip_prefix(top)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned(),
    );
    migration.sources.push(Source::Path(path));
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
        .filter(|word| word.starts_with('-'))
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
        "check-added-large-files" => Mapped::Command(rasp_check("max-file-size", false)),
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

fn pre_commit(top: &Path, migration: &mut Migration) -> Result<()> {
    let path = top.join(".pre-commit-config.yaml");
    let Some(text) = read(&path)? else {
        return Ok(());
    };
    let doc: Yaml = serde_yaml_ng::from_str(&text).context("invalid .pre-commit-config.yaml")?;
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
                    !runs_another_tool(spec)
                        && (*mapped == Mapped::Conventional || !adds_to_the_tool(spec, &id))
                })
            };
            for stage in &stages {
                let Some(hook) = stage_hook(stage) else {
                    migration.notes.push(format!(
                        "pre-commit hook `{id}` in stage `{stage}` was not imported"
                    ));
                    continue;
                };
                if mapped == Some(Mapped::Conventional) {
                    migration.conventional(hook);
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
        }
    }
    migration
        .imported
        .push(".pre-commit-config.yaml".to_owned());
    run_once_through_pre_commit(migration, &imported, &delegated);
    retire(migration, path, &delegated);
    if pre_commit_scripts_installed(top) {
        migration.notes.push(
            "pre-commit wrote scripts into the git hooks directory; run `rasp hooks install --force` to replace them".to_owned(),
        );
    }
    Ok(())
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

fn retire(migration: &mut Migration, path: PathBuf, delegated: &[String]) {
    if delegated.is_empty() {
        migration.sources.push(Source::Path(path));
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
        std::fs::read_to_string(entry.path())
            .is_ok_and(|text| text.contains("File generated by pre-commit"))
    })
}

pub(crate) fn collect(top: &Path) -> Result<Migration> {
    let mut migration = Migration::default();
    husky(top, &mut migration)?;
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
    let kept = std::mem::take(&mut migration.kept);
    migration.sources.retain(|source| {
        !matches!(source, Source::Path(path) if kept.iter().any(|kept| kept.starts_with(path)))
    });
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
        && let Some(eslint) = ESLINT_CONFIGS.iter().find(|name| top.join(name).is_file())
    {
        migration.notes.push(format!(
            "rasp lint reads .oxlintrc.json, not {eslint}; run `rasp config migrate` to import its rules"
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
    std::fs::read_to_string(top.join("pyproject.toml"))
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

struct Snapshot {
    files: Vec<(PathBuf, Seen)>,
    folders: Vec<PathBuf>,
}

impl Snapshot {
    fn of(sources: &[Source]) -> Self {
        let mut taken = Self {
            files: Vec::new(),
            folders: Vec::new(),
        };
        let mut left: Vec<PathBuf> = sources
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
        taken
    }

    fn remove(&self) -> BTreeMap<PathBuf, String> {
        let mut left = BTreeMap::new();
        for (path, seen) in &self.files {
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
            inside.retain(|path| !self.folders.contains(path) && !left.contains_key(path));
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
    let bytes = match std::fs::read(&path) {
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
            && scripts.shift_remove("prepare").is_some()
        {
            writeln!(out, "removed the husky `prepare` script from package.json")?;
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
        collect(&top)?.sources
    } else {
        Vec::new()
    });
    let migration = collect(&top)?;
    let mut out = std::io::stdout().lock();
    if migration.hooks.is_empty() {
        let mut err = std::io::stderr().lock();
        for note in &migration.notes {
            writeln!(err, "note: {note}")?;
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
            writeln!(out, "{line}")?;
        }
    }
    let mut notes = String::new();
    for note in &migration.notes {
        writeln!(notes, "note: {note}")?;
    }
    if dry_run {
        std::io::stderr().lock().write_all(notes.as_bytes())?;
        crate::footer::say_beside_data(converted);
        return Ok(ExitCode::SUCCESS);
    }
    out.write_all(notes.as_bytes())?;
    if remove_sources {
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
            Mapped::LintStaged(String::new()),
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
        assert_eq!(
            map_tool("biome check --write", "{files}"),
            Mapped::Command("rasp lint --fix {files} && rasp fmt {files}".to_owned()),
            "biome"
        );
    }
}
