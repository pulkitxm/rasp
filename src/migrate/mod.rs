mod actions;
#[cfg(feature = "js")]
mod biome;
mod eslint;
mod format;
mod globs;
mod ini;
#[cfg(feature = "js")]
mod knip;
mod links;
#[cfg(feature = "js")]
mod native;
mod own;
#[cfg(feature = "js")]
mod oxlint;
mod python;
mod swift;
mod toml_doc;
mod typos;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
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
    "lychee.toml",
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
const IN_A_PACKAGE: [&str; 5] = ["eslintConfig", "prettier", "knip", "depcheck", "lychee"];

#[derive(Debug, Subcommand)]
pub(crate) enum ConfigCommand {
    #[command(
        about = "Import the settings of other tools: knip, depcheck, typos, actionlint, lychee, oxlint, ESLint, Biome, Prettier and swift-format into rasp.toml, Black, isort and Flake8 into ruff's config"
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
}

impl Source {
    pub(crate) fn new(name: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            target: target.into(),
            imported: Vec::new(),
            skipped: Vec::new(),
            removal: None,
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

    fn complete(&self) -> bool {
        self.skipped.iter().all(|skip| !skip.lost)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Files {
    top: PathBuf,
    changed: BTreeMap<PathBuf, Option<String>>,
    found: RefCell<BTreeMap<PathBuf, Option<String>>>,
}

impl Files {
    pub(crate) fn new(top: &Path) -> Self {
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

    pub(crate) fn changed_paths(&self) -> impl Iterator<Item = &Path> {
        self.changed.keys().map(PathBuf::as_path)
    }

    pub(crate) fn print_diff(
        &self,
        only: &BTreeSet<PathBuf>,
        out: &mut impl std::io::Write,
    ) -> Result<()> {
        let changed = self.changed.iter().filter(|(path, _)| only.contains(*path));
        diff(self, changed, out)
    }

    pub(crate) fn changes(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for (path, text) in &self.changed {
            let before = on_disk(path)?.map(|text| text.replace("\r\n", "\n"));
            if before != *text {
                names.push(self.shown(path));
            }
        }
        Ok(names)
    }

    pub(crate) fn save(&self) -> Result<()> {
        let kept = self.originals()?;
        let new_folders = self.new_folders();
        let Err(error) = self.save_with(|_, save| save()) else {
            return Ok(());
        };
        let restored = kept.restore();
        for folder in new_folders.iter().rev() {
            drop(std::fs::remove_dir(folder));
        }
        match restored {
            Ok(()) => Err(error.context("nothing was changed")),
            Err(left) => Err(error.context(format!("{left:#}"))),
        }
    }

    fn new_folders(&self) -> BTreeSet<PathBuf> {
        let written = self.changed.iter().filter(|(_, text)| text.is_some());
        let folders = written.flat_map(|(path, _)| {
            let above = path.ancestors().skip(1);
            above.take_while(|folder| !folder.exists())
        });
        folders.map(Path::to_path_buf).collect()
    }

    fn save_on_trial(&self) -> Result<()> {
        self.save_with(|path, save| crate::write::on_trial(path, save))
    }

    fn save_with(
        &self,
        run: impl Fn(&Path, &dyn Fn() -> std::io::Result<()>) -> std::io::Result<()>,
    ) -> Result<()> {
        let found = |path: &Path| self.found.borrow().get(path).cloned().flatten();
        for (path, text) in &self.changed {
            if let Some(text) = text {
                if let Some(folder) = path.parent() {
                    std::fs::create_dir_all(folder)
                        .with_context(|| format!("cannot create {}", self.shown(folder)))?;
                }
                let before = found(path);
                let ended = before
                    .as_deref()
                    .filter(|before| before.contains("\r\n"))
                    .map(|before| crate::engine::like(before, text));
                let text = ended.as_deref().unwrap_or(text);
                run(path, &|| crate::write::amend(path, before.as_deref(), text))
                    .with_context(|| format!("cannot write {}", self.shown(path)))?;
            }
        }
        for (path, _) in self.changed.iter().filter(|(_, text)| text.is_none()) {
            let before = found(path);
            let remove = || {
                before.as_ref().map_or_else(
                    || std::fs::remove_file(path),
                    |before| crate::write::remove(path, before),
                )
            };
            run(path, &remove).with_context(|| format!("cannot remove {}", self.shown(path)))?;
        }
        Ok(())
    }

    fn originals(&self) -> Result<Originals> {
        let texts = self.changed.keys().map(|path| {
            let text = on_disk(path)?;
            Ok(Original {
                path: path.clone(),
                text,
                target: std::fs::read_link(path).ok(),
                mode: crate::write::mode_of(path),
            })
        });
        Ok(Originals(texts.collect::<Result<_>>()?))
    }

    pub(crate) fn write(&mut self, path: PathBuf, text: String) {
        drop(self.changed.insert(path, Some(text)));
    }

    pub(crate) fn remove(&mut self, path: PathBuf) {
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
            let is_toml = path
                .extension()
                .is_some_and(|extension| extension == "toml");
            if !is_toml && path.file_name().is_none_or(|name| name != eslint::TARGET) {
                continue;
            }
            let rel = path
                .strip_prefix(&self.top)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            let format =
                |text: &str| crate::fmt::format_file(&self.top, &resolver, path, &rel, text, None);
            let was_plain = is_toml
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

#[derive(Debug)]
struct Original {
    path: PathBuf,
    text: Option<String>,
    target: Option<PathBuf>,
    mode: Option<std::fs::Permissions>,
}

#[derive(Debug)]
struct Originals(Vec<Original>);

fn link(target: &Path, path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, path);
    #[cfg(windows)]
    return std::os::windows::fs::symlink_file(target, path);
}

impl Originals {
    fn keep(&self) {
        for file in &self.0 {
            crate::write::keep(&file.path);
        }
    }

    fn restore(&self) -> Result<()> {
        let restored = self.put_back();
        self.keep();
        restored
    }

    fn put_back(&self) -> Result<()> {
        let mut first = Ok(());
        for file in &self.0 {
            let done = put_back(file);
            if first.is_ok() {
                first = done;
            }
        }
        first
    }
}

fn put_back(file: &Original) -> Result<()> {
    let path = &file.path;
    let now = on_disk(path)?;
    if now == file.text {
        return Ok(());
    }
    let what = || format!("cannot put back {}", path.display());
    if let (Some(target), None) = (&file.target, &now) {
        return link(target, path).with_context(what);
    }
    match (&file.text, &now) {
        (Some(before), now) => crate::write::amend(path, now.as_deref(), before),
        (None, Some(now)) => crate::write::remove(path, now),
        (None, None) => Ok(()),
    }
    .with_context(what)?;
    if let (None, Some(mode)) = (&now, file.mode.clone()) {
        std::fs::set_permissions(path, mode).with_context(what)?;
    }
    Ok(())
}

fn on_disk(path: &Path) -> Result<Option<String>> {
    match crate::engine::read_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn remove_source(files: &mut Files, removal: &Removal) -> Result<Option<String>> {
    match removal {
        Removal::Files(paths) => {
            let names: Vec<String> = paths.iter().map(|path| files.shown(path)).collect();
            for path in paths {
                files.remove(path.clone());
            }
            Ok(Some(format!("removed {}", names.join(" and "))))
        }
        Removal::KeyAndFiles(key, paths) => {
            let of_the_key = remove_source(files, &Removal::PackageKey(key))?;
            let of_the_files = remove_source(files, &Removal::Files(paths.clone()))?;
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
        "setup.cfg" | "tox.ini" => &["[flake8", "[isort", "[tool:isort"],
        "pyproject.toml" => &[
            "[tool.black",
            "[tool.isort",
            "[tool.flake8",
            "[tool.typos",
            "[tool.lychee",
        ],
        "Cargo.toml" => &[
            "[package.metadata.typos",
            "[workspace.metadata.typos",
            "[package.metadata.lychee",
            "[workspace.metadata.lychee",
        ],
        _ => return false,
    };
    let is_one = |line: &str| {
        let mut rests = headers
            .iter()
            .filter_map(|header| line.strip_prefix(header));
        rests.any(|rest| rest.starts_with([']', '.']))
    };
    crate::engine::read_text(path).is_ok_and(|text| text.lines().any(is_one))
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
        let mut lines = vec![format!("{} -> {}", source.name, source.target)];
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

fn diff<'f>(
    files: &Files,
    changed: impl Iterator<Item = (&'f PathBuf, &'f Option<String>)>,
    out: &mut impl std::io::Write,
) -> Result<()> {
    for (path, after) in changed {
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
        links::moves,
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

fn run(dry_run: bool, remove_sources: bool) -> Result<ExitCode> {
    let top = crate::hooks::toplevel(&std::env::current_dir()?)?;
    let mut files = Files::new(&top);
    let mut sources = Vec::new();
    eslint::import(&mut files, &mut sources)?;
    let is_draft = is_draft(&mut files, &mut sources)?;
    python::import(&mut files, &mut sources)?;
    let notes: Vec<String> = unread(&files).into_iter().collect();
    let mut out = std::io::stdout().lock();
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    if remove_sources {
        for source in &sources {
            match &source.removal {
                Some(removal) if source.complete() => {
                    removed.extend(remove_source(&mut files, removal)?);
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
    if sources.is_empty() {
        say(&mut out, &notes)?;
        crate::footer::say(
            "Found no knip, depcheck, typos, actionlint, lychee, oxlint, ESLint, Biome, Prettier, swift-format, Black, isort or Flake8 config to migrate",
        );
        return Ok(ExitCode::SUCCESS);
    }
    let configs = crate::style::plural(sources.len(), "config");
    let has_moved = |source: &&Source| !source.imported.is_empty() || source.complete();
    let migrated = match sources.iter().filter(has_moved).count() {
        0 => "Migrated no config".to_owned(),
        all if all == sources.len() => format!("Migrated {configs}"),
        some => format!("Migrated {some} of {configs}"),
    };
    kept.extend(moved.notes);
    if dry_run {
        diff(&files, files.changed.iter(), &mut out)?;
        let mut err = std::io::stderr().lock();
        report(&mut err, &sources)?;
        say(&mut err, notes.iter().chain(&kept))?;
        crate::footer::say_beside_data(format!("Read {configs}"));
        return Ok(ExitCode::SUCCESS);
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
    crate::footer::say(migrated);
    Ok(ExitCode::SUCCESS)
}
