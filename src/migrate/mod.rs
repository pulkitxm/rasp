mod actions;
mod beside;
#[cfg(feature = "js")]
mod biome;
mod comments;
mod eslint;
mod format;
mod globs;
mod ini;
#[cfg(feature = "js")]
mod knip;
#[cfg(feature = "js")]
mod native;
mod own;
#[cfg(feature = "js")]
mod oxlint;
mod python;
mod swift;
mod toml_doc;
pub(crate) mod turn;
mod typos;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use clap::Subcommand;
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::CstRootNode;

use crate::ci::import::shown_diff;
use crate::style::visible_lines;

const UNREAD: usize = 5;
const BIOME: &[&str] = &["biome.json", "biome.jsonc", ".biome.json", ".biome.jsonc"];
const OTHERS: &[&str] = &[
    ".oxlintrc.json",
    ".oxlintrc.jsonc",
    "oxlint.config.ts",
    "oxlint.config.mts",
    ".swift-format",
    "_typos.toml",
    ".typos.toml",
    "typos.toml",
    "knip.json",
    "knip.jsonc",
    ".knip.json",
    ".knip.jsonc",
    "knip.ts",
    "knip.js",
    "knip.config.ts",
    "knip.config.js",
    ".depcheckrc",
    ".depcheckrc.json",
    ".depcheckrc.yaml",
    ".depcheckrc.yml",
];
const IN_A_PACKAGE: [&str; 4] = ["eslintConfig", "prettier", "knip", "depcheck"];

#[derive(Debug, Subcommand)]
pub(crate) enum ConfigCommand {
    #[command(
        about = "Import the settings of other tools: knip, depcheck, typos, actionlint, oxlint, ESLint, Biome, Prettier and swift-format into rasp.toml, Black, isort and Flake8 into ruff's config"
    )]
    Migrate {
        #[arg(long, help = "Print the changes as a diff instead of writing them")]
        dry_run: bool,
        #[arg(
            long,
            help = "Delete each old config, or its section, once every setting in it was imported"
        )]
        remove_sources: bool,
    },
}

pub(crate) fn command(command: &ConfigCommand) -> Result<ExitCode> {
    match *command {
        ConfigCommand::Migrate {
            dry_run,
            remove_sources,
        } => run(dry_run, remove_sources),
    }
}

#[derive(Debug)]
pub(crate) struct Skip {
    what: String,
    why: String,
    lost: bool,
}

#[derive(Debug)]
pub(crate) enum Removal {
    Files(Vec<PathBuf>),
    PackageKey(&'static str),
    KeyAndFiles(&'static str, Vec<PathBuf>),
    Table(PathBuf, Vec<&'static str>),
    IniSection(PathBuf, String),
}

#[derive(Debug)]
pub(crate) struct Source {
    name: String,
    target: String,
    imported: Vec<String>,
    skipped: Vec<Skip>,
    removal: Option<Removal>,
    is_unread: bool,
    has_failed: bool,
}

impl Source {
    pub(crate) fn new(name: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            target: target.into(),
            imported: Vec::new(),
            skipped: Vec::new(),
            removal: None,
            is_unread: false,
            has_failed: false,
        }
    }

    pub(crate) fn imported(&mut self, item: impl Into<String>) {
        self.imported.push(item.into());
    }

    pub(crate) fn lost(&mut self, what: impl Into<String>, why: impl Into<String>) {
        self.skipped.push(Skip {
            what: what.into(),
            why: why.into(),
            lost: true,
        });
    }

    pub(crate) fn dropped(&mut self, what: impl Into<String>, why: impl Into<String>) {
        self.skipped.push(Skip {
            what: what.into(),
            why: why.into(),
            lost: false,
        });
    }

    pub(crate) fn fail(&mut self, what: impl Into<String>, why: impl Into<String>) {
        self.lost(what, why);
        self.has_failed = true;
    }

    fn complete(&self) -> bool {
        self.skipped.iter().all(|skip| !skip.lost)
    }

    fn is_left_as_it_was(&self) -> bool {
        self.imported.is_empty() && !self.complete()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Files {
    top: PathBuf,
    changed: BTreeMap<PathBuf, Option<String>>,
    found: RefCell<BTreeMap<PathBuf, Option<String>>>,
}

impl Files {
    fn new(top: &Path) -> Self {
        Self {
            top: top.to_path_buf(),
            changed: BTreeMap::new(),
            found: RefCell::default(),
        }
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.top.join(name)
    }

    pub(crate) fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.top)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub(crate) fn read(&self, path: &Path) -> Result<Option<String>> {
        if let Some(changed) = self.changed.get(path) {
            return Ok(changed.clone());
        }
        if let Some(found) = self.found.borrow().get(path) {
            return Ok(found.clone());
        }
        let found = on_disk(path)?;
        drop(
            self.found
                .borrow_mut()
                .insert(path.to_path_buf(), found.clone()),
        );
        Ok(found)
    }

    fn save(&self) -> Result<()> {
        self.save_on_trial()?;
        crate::write::keep_all(self.changed.keys().map(PathBuf::as_path));
        Ok(())
    }

    fn save_on_trial(&self) -> Result<()> {
        let mut originals = self.originals()?;
        let mut written = Vec::new();
        self.write_changed(&mut written).or_else(|error| {
            originals.0.retain(|file| written.contains(&file.path));
            originals
                .restore()
                .with_context(|| format!("{error:#}, and what was written before stays"))?;
            Err(error)
        })
    }

    fn write_changed(&self, written: &mut Vec<PathBuf>) -> Result<()> {
        let found = |path: &Path| self.found.borrow().get(path).cloned().flatten();
        for (path, text) in &self.changed {
            if let Some(text) = text {
                let before = found(path);
                let ended = before
                    .as_deref()
                    .filter(|before| before.contains("\r\n"))
                    .map(|before| crate::engine::like(before, text));
                let text = ended.as_deref().unwrap_or(text);
                let amend = || crate::write::amend(path, before.as_deref(), text);
                crate::write::on_trial(path, amend)
                    .with_context(|| format!("cannot write {}", self.shown(path)))?;
                written.push(path.clone());
            }
        }
        for (path, _) in self.changed.iter().filter(|(_, text)| text.is_none()) {
            let before = found(path);
            let remove = || {
                before.as_ref().map_or_else(
                    || crate::write::Seen::at(path).remove(path),
                    |before| crate::write::remove(path, before),
                )
            };
            crate::write::on_trial(path, remove)
                .with_context(|| format!("cannot remove {}", self.shown(path)))?;
            written.push(path.clone());
        }
        Ok(())
    }

    fn originals(&self) -> Result<Originals> {
        let texts = self.changed.iter().map(|(path, after)| {
            Ok(Original {
                path: path.clone(),
                before: on_disk(path)?,
                target: std::fs::read_link(path).ok(),
                mode: crate::write::mode_of(path),
                after: vec![after.clone()],
            })
        });
        Ok(Originals(texts.collect::<Result<_>>()?))
    }

    pub(crate) fn write(&mut self, path: PathBuf, text: String) {
        drop(self.changed.insert(path, Some(text)));
    }

    fn remove(&mut self, path: PathBuf) {
        drop(self.changed.insert(path, None));
    }

    fn format(&mut self) {
        let Some(resolver) = crate::config::Tree::new(&self.top, None)
            .ok()
            .and_then(|tree| {
                crate::fmt::Resolver::new(
                    &self.top,
                    std::sync::Arc::new(tree),
                    crate::fmt::Discovery::Auto,
                    &[],
                )
                .ok()
            })
        else {
            return;
        };
        for (path, text) in &mut self.changed {
            let Some(text) = text else {
                continue;
            };
            let is_own = path.file_name().is_some_and(crate::config::names_a_file);
            if !is_own && path.file_name().is_none_or(|name| name != eslint::TARGET) {
                continue;
            }
            let rel = path
                .strip_prefix(&self.top)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            let format =
                |text: &str| crate::fmt::format_file(&self.top, &resolver, path, &rel, text, None);
            let was_plain = is_own
                && self
                    .found
                    .borrow()
                    .get(path)
                    .and_then(Option::as_deref)
                    .is_some_and(
                        |before| matches!(format(before), Ok(Some(after)) if after != before),
                    );
            if let (false, Ok(Some(formatted))) = (was_plain, format(text)) {
                *text = formatted;
            }
        }
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        let path = self.path(name);
        self.changed
            .get(&path)
            .map_or_else(|| path.is_file(), Option::is_some)
    }
}

fn link(target: &Path, path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, path);
    #[cfg(windows)]
    return std::os::windows::fs::symlink_file(target, path);
}

#[derive(Debug)]
struct Original {
    path: PathBuf,
    before: Option<String>,
    target: Option<PathBuf>,
    mode: Option<std::fs::Permissions>,
    after: Vec<Option<String>>,
}

impl Original {
    fn is_as_written(&self, now: Option<&str>) -> bool {
        let now = now.map(plain);
        self.after
            .iter()
            .any(|after| now == after.as_deref().map(plain))
    }

    fn put_back(&self) -> Result<()> {
        let Self { path, before, .. } = self;
        let now = on_disk(path)?;
        if now == *before {
            return Ok(());
        }
        anyhow::ensure!(
            self.is_as_written(now.as_deref()),
            "{} changed in the meantime, so it was not put back",
            path.display()
        );
        if let (Some(target), None) = (&self.target, &now) {
            return link(target, path)
                .with_context(|| format!("cannot put back {}", path.display()));
        }
        match (before, &now) {
            (Some(before), now) => crate::write::amend(path, now.as_deref(), before),
            (None, Some(now)) => crate::write::remove(path, now),
            (None, None) => Ok(()),
        }
        .and_then(|()| {
            let lost = self.mode.clone().filter(|_| now.is_none());
            lost.map_or(Ok(()), |mode| std::fs::set_permissions(path, mode))
        })
        .with_context(|| format!("cannot put back {}", path.display()))
    }
}

#[derive(Debug)]
struct Originals(Vec<Original>);

impl Originals {
    fn keep(&self) {
        crate::write::keep_all(self.0.iter().map(|file| file.path.as_path()));
    }

    #[cfg(feature = "js")]
    fn will_be(&mut self, path: &Path, text: &str) {
        for file in self.0.iter_mut().filter(|file| file.path == *path) {
            file.after.push(Some(text.to_owned()));
        }
    }

    fn restore(&self) -> Result<()> {
        let failed: Vec<String> = self
            .0
            .iter()
            .filter_map(|file| file.put_back().err())
            .map(|error| format!("{error:#}"))
            .collect();
        self.keep();
        anyhow::ensure!(failed.is_empty(), failed.join("\n"));
        Ok(())
    }
}

fn plain(text: &str) -> String {
    text.trim_start_matches('\u{feff}').replace("\r\n", "\n")
}

fn on_disk(path: &Path) -> Result<Option<String>> {
    match crate::engine::read_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn stored(top: &Path, path: &Path, shown: &str) -> Result<Option<String>> {
    if !path.is_file() {
        return Ok(None);
    }
    let hash = |options: &[&str]| -> Result<String> {
        let mut args: Vec<&OsStr> = vec!["hash-object".as_ref()];
        args.extend(options.iter().map(OsStr::new));
        args.extend([OsStr::new("--"), path.as_os_str()]);
        let found = crate::hooks::git::output(top, &args)
            .with_context(|| format!("cannot keep a copy of {shown} in git"))?;
        Ok(String::from_utf8_lossy(&found).trim().to_owned())
    };
    let name = hash(&[])?;
    if crate::hooks::git::output(top, &["cat-file", "-e", &name]).is_ok() {
        return Ok(None);
    }
    drop(hash(&["-w"])?);
    let short = name.get(..12).unwrap_or(&name);
    Ok(Some(format!(
        "; git had no copy of it, and `git show {short} > {shown}` brings it back"
    )))
}

fn remove_source(files: &mut Files, removal: &Removal, dry_run: bool) -> Result<Option<String>> {
    let paths = match removal {
        Removal::Files(paths) | Removal::KeyAndFiles(_, paths) => paths.clone(),
        Removal::PackageKey(_) => Vec::new(),
        Removal::Table(path, _) | Removal::IniSection(path, _) => vec![path.clone()],
    };
    let comments = |files: &Files| -> Result<usize> {
        let counts = paths.iter().map(|path| {
            let text = files.read(path)?.unwrap_or_default();
            Ok(comments::count(path, &text))
        });
        counts.sum()
    };
    let before = comments(files)?;
    let Some(said) = taken_out(files, removal)? else {
        return Ok(None);
    };
    let mut said = match before.saturating_sub(comments(files)?) {
        0 => said,
        1 => format!("{said}; the comment in it did not go over"),
        lost => format!("{said}; the {lost} comments in it did not go over"),
    };
    let edited = match removal {
        Removal::PackageKey(_) => vec![files.path("package.json")],
        Removal::KeyAndFiles(..) => [vec![files.path("package.json")], paths].concat(),
        _ => paths,
    };
    for path in edited.iter().filter(|_| !dry_run) {
        said.extend(stored(&files.top, path, &files.shown(path))?);
    }
    Ok(Some(said))
}

fn taken_out(files: &mut Files, removal: &Removal) -> Result<Option<String>> {
    match removal {
        Removal::Files(paths) => {
            let names: Vec<String> = paths.iter().map(|path| files.shown(path)).collect();
            for path in paths {
                files.remove(path.clone());
            }
            Ok(Some(format!("removed {}", names.join(" and "))))
        }
        Removal::KeyAndFiles(key, paths) => {
            let of_the_key = taken_out(files, &Removal::PackageKey(key))?;
            let of_the_files = taken_out(files, &Removal::Files(paths.clone()))?;
            let removed = of_the_key.into_iter().chain(of_the_files);
            Ok(Some(removed.collect::<Vec<_>>().join("\n")))
        }
        Removal::PackageKey(key) => {
            let path = files.path("package.json");
            let Some(text) = files.read(&path)? else {
                return Ok(None);
            };
            let package = CstRootNode::parse(&text, &ParseOptions::default())
                .context("invalid package.json")?;
            let Some(property) = package.object_value().and_then(|map| map.get(key)) else {
                return Ok(None);
            };
            property.remove();
            files.write(path, package.to_string());
            Ok(Some(format!("removed `{key}` from package.json")))
        }
        Removal::Table(path, keys) => {
            let Some(text) = files.read(path)? else {
                return Ok(None);
            };
            let mut doc: toml_edit::DocumentMut = text
                .parse()
                .with_context(|| format!("invalid TOML in {}", files.shown(path)))?;
            if !toml_doc::remove(&mut doc, keys) {
                return Ok(None);
            }
            files.write(path.clone(), doc.to_string());
            Ok(Some(format!(
                "removed [{}] from {}",
                keys.join("."),
                files.shown(path)
            )))
        }
        Removal::IniSection(path, section) => {
            let Some(text) = files.read(path)? else {
                return Ok(None);
            };
            let rest = ini::without_section(&text, section);
            if rest == text {
                return Ok(Some(format!(
                    "kept [{section}] in {}: rasp cannot tell where it ends",
                    files.shown(path)
                )));
            }
            if ini::is_empty(&rest) {
                files.remove(path.clone());
                return Ok(Some(format!("removed {}", files.shown(path))));
            }
            files.write(path.clone(), rest);
            Ok(Some(format!(
                "removed [{section}] from {}",
                files.shown(path)
            )))
        }
    }
}

fn holds_settings(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let headers: &[&str] = match name {
        ".flake8" | ".isort.cfg" => return true,
        name if eslint::is_config(name) => return true,
        name if BIOME.contains(&name) || OTHERS.contains(&name) => return true,
        name if name.starts_with(".prettierrc") || name.starts_with("prettier.config.") => {
            return true;
        }
        "package.json" => {
            let text = crate::engine::read_text(path).unwrap_or_default();
            let package = serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default();
            return IN_A_PACKAGE.iter().any(|key| package.get(key).is_some());
        }
        "setup.cfg" | "tox.ini" => &["flake8", "isort", "tool:isort"],
        "pyproject.toml" => &["tool.black", "tool.isort", "tool.flake8", "tool.typos"],
        "Cargo.toml" => &["package.metadata.typos", "workspace.metadata.typos"],
        _ => return false,
    };
    let is_one = |header: &str| {
        let mut rests = headers.iter().filter_map(|name| header.strip_prefix(name));
        rests.any(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    crate::engine::read_text(path)
        .is_ok_and(|text| text.lines().filter_map(ini::header).any(is_one))
}

fn unread(files: &Files) -> Option<String> {
    let mut found: Vec<String> = crate::engine::walk(std::slice::from_ref(&files.top), true)
        .into_iter()
        .filter(|entry| !entry.is_dir && entry.path.parent() != Some(files.top.as_path()))
        .filter(|entry| holds_settings(&entry.path))
        .map(|entry| files.shown(&entry.path))
        .collect();
    found.sort();
    let count = found.len();
    let first = found.iter().take(UNREAD).cloned().collect::<Vec<_>>();
    let more = match count.saturating_sub(UNREAD) {
        0 => String::new(),
        rest => format!(" and {rest} more"),
    };
    (count > 0).then(|| {
        format!(
            "not read {}{more}: only the configs in the top folder of the repository are imported, so move the settings of the others by hand, to a rasp.toml or a ruff.toml in the same folder",
            first.join(", ")
        )
    })
}

fn report(out: &mut impl std::io::Write, sources: &[Source]) -> Result<()> {
    for source in sources {
        let mut lines = vec![if source.is_left_as_it_was() {
            format!("{} was not migrated", source.name)
        } else {
            format!("{} -> {}", source.name, source.target)
        }];
        if !source.imported.is_empty() {
            lines.push(format!("  imported {}", source.imported.join(", ")));
        }
        for skip in &source.skipped {
            let label = if skip.lost {
                "not imported"
            } else {
                "left out"
            };
            lines.push(format!("  {label} {}: {}", skip.what, skip.why));
        }
        say(out, &lines)?;
    }
    Ok(())
}

fn say<'a>(
    out: &mut impl std::io::Write,
    lines: impl IntoIterator<Item = &'a String>,
) -> Result<()> {
    for line in lines {
        writeln!(out, "{}", visible_lines(line))?;
    }
    Ok(())
}

fn diff(files: &Files, out: &mut impl std::io::Write) -> Result<()> {
    for (path, after) in &files.changed {
        let shown = files.shown(path);
        let before = match crate::engine::read_text(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error.into()),
        };
        let after = after.clone().unwrap_or_default();
        let text = similar::TextDiff::from_lines(&before, &after);
        let text = text
            .unified_diff()
            .context_radius(3)
            .header(&format!("a/{shown}"), &format!("b/{shown}"))
            .to_string();
        write!(out, "{}", shown_diff(&text))?;
    }
    Ok(())
}

fn own_moves(files: &Files) -> Result<Vec<own::Move>> {
    type Importer = fn(&Files) -> Result<Vec<own::Move>>;
    let importers: &[Importer] = &[
        #[cfg(feature = "js")]
        knip::moves,
        typos::moves,
        actions::moves,
        format::moves,
        swift::moves,
        #[cfg(feature = "js")]
        oxlint::moves,
        #[cfg(feature = "js")]
        biome::moves,
    ];
    let mut moves = Vec::new();
    for import in importers {
        moves.extend(import(files)?);
    }
    Ok(moves)
}

fn hold_back(steps: &mut Vec<own::Move>, sources: &mut Vec<Source>) {
    let Some(unread) = sources.iter().find(|source| source.is_unread) else {
        return;
    };
    let why = format!(
        "the settings of {} are merged into it, so it moves together with them once rasp can read them; to move it alone, delete {} first",
        unread.name, unread.name
    );
    let is_held = |step: &mut own::Move| step.source.name == eslint::TARGET;
    for step in steps.extract_if(.., is_held) {
        let mut source = Source::new(step.source.name, step.source.target);
        source.lost("any of its settings", why.as_str());
        sources.push(source);
    }
}

fn retarget(sources: &mut [Source]) {
    for source in sources {
        if source.target == eslint::TARGET {
            "[lint.javascript] in rasp.toml".clone_into(&mut source.target);
        }
    }
}

#[cfg(not(feature = "js"))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the oxlint-enabled function"
)]
const fn is_draft(_: &mut Files, _: &mut [Source]) -> Result<bool> {
    Ok(false)
}

#[cfg(feature = "js")]
fn is_draft(files: &mut Files, sources: &mut [Source]) -> Result<bool> {
    let draft = files.path(eslint::TARGET);
    if !files.changed.contains_key(&draft) || draft.is_file() {
        return Ok(false);
    }
    let known = own::table(files, oxlint::PATH)?;
    let steps = oxlint::moves(files)?;
    let is_same = known
        .as_ref()
        .is_none_or(|known| steps.iter().all(|step| step.table == *known));
    let lost = steps
        .into_iter()
        .filter(|step| step.source.name == eslint::TARGET)
        .flat_map(|step| step.source.skipped)
        .filter(|skip| skip.lost);
    if let Some(source) = sources
        .iter_mut()
        .find(|source| source.target == eslint::TARGET)
    {
        source.skipped.extend(lost);
    }
    if known.is_none() {
        return Ok(true);
    }
    if !is_same {
        let written = sources.iter_mut();
        for source in written.filter(|source| source.target == eslint::TARGET) {
            source.imported.clear();
            source.lost(
                source.name.clone(),
                "rasp.toml already has a [lint.javascript] table with other settings",
            );
        }
    }
    retarget(sources);
    drop(files.changed.remove(&draft));
    Ok(false)
}

fn summary(sources: &[Source]) -> String {
    let left = sources
        .iter()
        .filter(|source| source.is_left_as_it_was())
        .count();
    let all = crate::style::plural(sources.len(), "config");
    if left == 0 {
        return format!("Migrated {all}");
    }
    format!("Migrated {} of {all}", sources.len() - left)
}

fn run(dry_run: bool, remove_sources: bool) -> Result<ExitCode> {
    let top = crate::hooks::toplevel(&crate::canonical::current_folder()?)?;
    let _turn = turn::Turn::take(&top)?;
    let mut files = Files::new(&top);
    let mut sources = Vec::new();
    let beside = beside::Beside::new(&files)?;
    eslint::import(&mut files, &mut sources)?;
    let is_draft = is_draft(&mut files, &mut sources)?;
    python::import(&mut files, &mut sources)?;
    let mut notes: Vec<String> = unread(&files).into_iter().collect();
    let mut out = std::io::stdout().lock();
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    if remove_sources {
        for source in &sources {
            match &source.removal {
                Some(removal) if source.complete() => {
                    removed.extend(remove_source(&mut files, removal, dry_run)?);
                }
                Some(_) => kept.push(format!(
                    "kept {}: {} not imported",
                    source.name,
                    crate::style::plural(
                        source.skipped.iter().filter(|skip| skip.lost).count(),
                        "setting"
                    )
                )),
                None => {}
            }
        }
    }
    files.format();
    let mut steps = own_moves(&files)?;
    hold_back(&mut steps, &mut sources);
    for step in &mut steps {
        step.is_draft = is_draft && step.source.name == eslint::TARGET;
    }
    if !dry_run {
        files.save()?;
        files = Files::new(&top);
    }
    let moved = own::apply(&mut files, steps, dry_run, remove_sources)?;
    if is_draft && !files.has(eslint::TARGET) {
        retarget(&mut sources);
    }
    sources.extend(moved.sources);
    let said: Vec<String> = [&notes, &removed, &kept, &moved.notes]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    notes.extend(beside.notes(&sources, &said));
    if sources.is_empty() {
        say(&mut out, &notes)?;
        crate::footer::say(
            "Found no knip, depcheck, typos, actionlint, oxlint, ESLint, Biome, Prettier, swift-format, Black, isort or Flake8 config to migrate",
        );
        return Ok(ExitCode::SUCCESS);
    }
    let code = if sources.iter().any(|source| source.has_failed) {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    };
    let configs = crate::style::plural(sources.len(), "config");
    kept.extend(moved.notes);
    if dry_run {
        diff(&files, &mut out)?;
        let mut err = std::io::stderr().lock();
        report(&mut err, &sources)?;
        say(&mut err, notes.iter().chain(&kept))?;
        crate::footer::say_beside_data(format!("Read {configs}"));
        return Ok(code);
    }
    report(&mut out, &sources)?;
    say(&mut out, notes.iter().chain(&removed).chain(&kept))?;
    let can_remove = |source: &Source| source.removal.is_some() && source.complete();
    if !remove_sources && sources.iter().any(can_remove) {
        writeln!(
            out,
            "rerun with --remove-sources to delete the old configs that were fully imported"
        )?;
    }
    crate::footer::say(summary(&sources));
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::Files;

    #[test]
    fn puts_back_its_own_changes_and_leaves_those_of_another_run() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        let text = |name: &str| std::fs::read_to_string(at(name)).ok();
        for name in ["a.toml", "b.toml", "c.toml"] {
            std::fs::write(at(name), "old\n").unwrap();
        }
        let mut files = Files::new(folder.path());
        for name in ["a.toml", "b.toml", "new.toml"] {
            drop(files.read(&at(name)).unwrap());
            drop(files.changed.insert(at(name), Some("ours\n".into())));
        }
        drop(files.changed.insert(at("c.toml"), None));
        let originals = files.originals().unwrap();
        files.save().unwrap();
        std::fs::write(at("a.toml"), "another run\n").unwrap();
        let error = originals.restore().unwrap_err().to_string();
        assert!(error.contains("a.toml changed in the meantime"), "{error}");
        assert_eq!(text("a.toml").unwrap(), "another run\n");
        assert_eq!(text("b.toml").unwrap(), "old\n");
        assert_eq!(text("c.toml").unwrap(), "old\n");
        assert_eq!(text("new.toml"), None);
    }

    #[test]
    fn removes_nothing_while_a_stop_puts_files_back() {
        let folder = tempfile::tempdir().unwrap();
        let old = folder.path().join("old.toml");
        std::fs::write(&old, "old\n").unwrap();
        let blocked = rasp_write::wait_and_block();
        let mut files = Files::new(folder.path());
        drop(files.changed.insert(old.clone(), None));
        std::thread::scope(|scope| {
            let saving = scope.spawn(move || files.save().is_ok());
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(old.exists());
            drop(blocked);
            assert!(saving.join().unwrap());
            assert!(!old.exists());
        });
    }
}
