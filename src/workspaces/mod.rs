use std::fmt::Write as _;
pub(crate) mod detect;
pub(crate) mod far;
mod new;

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Result;
use clap::{Args, Subcommand};
use serde::Serialize;

use self::detect::{Found, Kind};
use crate::cli::real_toplevel;
use crate::selection::{Untracked, touched, untracked, within_reach};
use crate::style::Style;

pub(crate) use self::new::Template;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Package {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) kinds: Vec<Kind>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) aliases: Vec<String>,
    pub(crate) dependencies: Vec<String>,
    pub(crate) dependents: Vec<String>,
    #[serde(skip)]
    pub(crate) folders: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Upstream {
    pub(crate) dir: PathBuf,
    pub(crate) others: Vec<String>,
}

type Merged = (String, BTreeSet<Kind>, BTreeSet<String>, Vec<String>);

#[derive(Debug, Serialize)]
pub(crate) struct Workspace {
    #[serde(serialize_with = "crate::slash::serialize")]
    pub(crate) root: PathBuf,
    pub(crate) managers: Vec<Kind>,
    pub(crate) tools: Vec<&'static str>,
    pub(crate) packages: Vec<Package>,
    #[serde(skip)]
    pub(crate) patterns: BTreeMap<Kind, Vec<String>>,
}

impl Workspace {
    pub(crate) fn load(start: &Path) -> Result<Self> {
        Self::rooted_at(detect::find_root(start)?)
    }

    pub(crate) fn rooted_at(root: PathBuf) -> Result<Self> {
        let found = detect::scan(&root)?;
        let mut workspace = Self::build(root, found);
        workspace.add_folders_behind_links();
        Ok(workspace)
    }

    fn build(root: PathBuf, found: Found) -> Self {
        let mut by_path: BTreeMap<String, Merged> = BTreeMap::new();
        for member in found.members {
            let entry = by_path.entry(member.path.clone()).or_insert_with(|| {
                (
                    member.name.clone(),
                    BTreeSet::new(),
                    BTreeSet::new(),
                    Vec::new(),
                )
            });
            _ = entry.1.insert(member.kind);
            if member.name != entry.0 {
                _ = entry.2.insert(member.name.clone());
            }
            entry.3.extend(member.deps);
        }
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (path, (name, _, aliases, _)) in &mut by_path {
            if !taken.insert(name.clone()) {
                _ = aliases.insert(std::mem::replace(name, path.clone()));
                while !taken.insert(name.clone()) {
                    name.insert_str(0, "./");
                }
            }
        }
        let mut owners: BTreeMap<&str, Vec<&Merged>> = BTreeMap::new();
        for package in by_path.values() {
            for alias in std::iter::once(&package.0).chain(&package.2) {
                owners.entry(alias).or_default().push(package);
            }
        }
        let mut outside: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for member in &found.outside {
            let deps = member.deps.iter().map(String::as_str);
            outside.entry(&member.path).or_default().extend(deps);
        }
        let owned_by = |dep: &str, kinds: &BTreeSet<Kind>| {
            if let Some(folder) = dep.strip_prefix(detect::FOLDER) {
                let mut around = Path::new(folder).ancestors().filter_map(Path::to_str);
                return around
                    .find(|path| !path.is_empty() && by_path.contains_key(*path))
                    .or(Some(folder))
                    .and_then(|path| by_path.get(path))
                    .map(|owner| owner.0.clone());
            }
            let all = owners.get(dep)?;
            all.iter()
                .find(|owner| !owner.1.is_disjoint(kinds))
                .or_else(|| all.first())
                .map(|owner| owner.0.clone())
        };
        let mut packages: Vec<Package> = by_path
            .iter()
            .map(|(path, (name, kinds, aliases, raw))| {
                let mut dependencies = BTreeSet::new();
                let mut folders = BTreeSet::new();
                let mut followed = BTreeSet::new();
                let mut left: Vec<&str> = raw.iter().map(String::as_str).collect();
                while let Some(dep) = left.pop() {
                    let folder = dep.strip_prefix(detect::FOLDER);
                    let deps = folder.and_then(|folder| outside.get_key_value(folder));
                    if let Some((folder, deps)) = deps
                        && followed.insert(*folder)
                    {
                        left.extend(deps);
                    }
                    if let Some(target) = owned_by(dep, kinds) {
                        _ = dependencies.insert(target);
                    } else if let Some((folder, _)) = deps {
                        _ = folders.insert((*folder).to_owned());
                    }
                }
                _ = dependencies.remove(name);
                Package {
                    name: name.clone(),
                    path: if path.is_empty() {
                        ".".to_owned()
                    } else {
                        path.clone()
                    },
                    kinds: kinds.iter().copied().collect(),
                    aliases: aliases.iter().cloned().collect(),
                    dependencies: dependencies.into_iter().collect(),
                    dependents: Vec::new(),
                    folders: folders.into_iter().collect(),
                }
            })
            .collect();
        let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for package in &packages {
            for dep in &package.dependencies {
                _ = dependents
                    .entry(dep.clone())
                    .or_default()
                    .insert(package.name.clone());
            }
        }
        for package in &mut packages {
            package.dependents = dependents
                .remove(&package.name)
                .map_or_default(|set| set.into_iter().collect());
        }
        Self {
            root,
            managers: found.kinds.into_iter().collect(),
            tools: found.tools.into_iter().collect(),
            packages,
            patterns: found.patterns,
        }
    }

    pub(crate) fn owner_of(&self, relative: &str) -> Option<usize> {
        self.packages
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                (p.path == "." && !relative.starts_with("../"))
                    || relative == p.path
                    || relative.starts_with(&format!("{}/", p.path))
            })
            .max_by_key(|(_, p)| if p.path == "." { 0 } else { p.path.len() + 1 })
            .map(|(index, _)| index)
    }

    fn add_folders_behind_links(&mut self) {
        let Ok(root) = self.root.canonicalize() else {
            return;
        };
        let named = self.packages.iter().flat_map(|package| &package.folders);
        let named: BTreeSet<&String> = named.collect();
        let real: BTreeMap<String, String> = named
            .into_iter()
            .filter_map(|folder| {
                let real = seen_from(&root, &self.at(folder).canonicalize().ok()?);
                (real != *folder).then(|| (folder.clone(), real))
            })
            .collect();
        for package in &mut self.packages {
            let behind = package.folders.iter().filter_map(|folder| real.get(folder));
            let behind: Vec<String> = behind.cloned().collect();
            package.folders.extend(behind);
        }
    }

    pub(crate) fn users_of(&self, relative: &str) -> impl Iterator<Item = usize> {
        let is_used = |folder: &String| Path::new(relative).starts_with(folder);
        self.packages
            .iter()
            .enumerate()
            .filter(move |(_, package)| package.folders.iter().any(is_used))
            .map(|(index, _)| index)
    }

    fn index_by_name(&self) -> BTreeMap<&str, usize> {
        self.packages
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.as_str(), i))
            .collect()
    }

    pub(crate) fn with_dependents(&self, start: &BTreeSet<usize>) -> BTreeSet<usize> {
        self.reached(&self.index_by_name(), start, |package| &package.dependents)
    }

    pub(crate) fn upstream(&self) -> BTreeMap<String, Arc<[Arc<Upstream>]>> {
        let names = self.index_by_name();
        let folders: Vec<Arc<Upstream>> = self
            .packages
            .iter()
            .map(|package| Arc::new(self.folder_at(&package.path)))
            .collect();
        let outside: BTreeMap<&str, Arc<Upstream>> = self
            .packages
            .iter()
            .flat_map(|package| &package.folders)
            .map(|folder| {
                let whole = Upstream {
                    dir: self.at(folder),
                    others: Vec::new(),
                };
                (folder.as_str(), Arc::new(whole))
            })
            .collect();
        let below = |(index, package): (usize, &Package)| {
            let start = BTreeSet::from([index]);
            let reached = self.reached(&names, &start, |package| &package.dependencies);
            let beside: BTreeSet<&str> = reached
                .iter()
                .filter_map(|used| self.packages.get(*used))
                .flat_map(|used| used.folders.iter().map(String::as_str))
                .collect();
            let others = reached.into_iter().filter(|other| *other != index);
            let found = others
                .filter_map(|other| folders.get(other).cloned())
                .chain(
                    beside
                        .into_iter()
                        .filter_map(|name| outside.get(name).cloned()),
                );
            (package.name.clone(), found.collect())
        };
        self.packages.iter().enumerate().map(below).collect()
    }

    pub(crate) fn folders_below(&self, start: &BTreeSet<usize>) -> Vec<Upstream> {
        let names = self.index_by_name();
        let reached = self.reached(&names, start, |package| &package.dependencies);
        let packages = reached.iter().filter_map(|index| self.packages.get(*index));
        packages
            .map(|package| self.folder_at(&package.path))
            .collect()
    }

    fn folder_at(&self, path: &str) -> Upstream {
        let start = if path == "." {
            String::new()
        } else {
            format!("{path}/")
        };
        let nested = self
            .packages
            .iter()
            .filter(|other| other.path != "." && other.path != path)
            .filter_map(|other| other.path.strip_prefix(&start))
            .filter(|inner| !inner.starts_with("../"));
        Upstream {
            dir: self.at(path),
            others: nested
                .map(|inner| format!("!{}/**", globset::escape(inner)))
                .collect(),
        }
    }

    fn reached(
        &self,
        names: &BTreeMap<&str, usize>,
        start: &BTreeSet<usize>,
        follow: impl Fn(&Package) -> &[String],
    ) -> BTreeSet<usize> {
        let mut seen = start.clone();
        let mut queue: VecDeque<usize> = start.iter().copied().collect();
        while let Some(index) = queue.pop_front() {
            let Some(package) = self.packages.get(index) else {
                continue;
            };
            for name in follow(package) {
                if let Some(next) = names.get(name.as_str())
                    && seen.insert(*next)
                {
                    queue.push_back(*next);
                }
            }
        }
        seen
    }

    pub(crate) fn abs(&self, package: &Package) -> PathBuf {
        self.at(&package.path)
    }

    fn at(&self, path: &str) -> PathBuf {
        if path == "." {
            self.root.clone()
        } else {
            self.root.join(path)
        }
    }
}

const GLOBAL_FILES: &[&str] = &[
    "package.json",
    "pnpm-workspace.yaml",
    "pnpm-lock.yaml",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    ".yarnrc.yml",
    "bun.lock",
    "bun.lockb",
    "Cargo.toml",
    "Cargo.lock",
    "go.work",
    "go.work.sum",
    "pyproject.toml",
    "uv.lock",
    "turbo.json",
    "turbo.jsonc",
    "nx.json",
    "rasp.toml",
    ".rasp.toml",
    "tsconfig.json",
    "tsconfig.base.json",
    ".cargo/config.toml",
    ".clang-format",
    ".clang-tidy",
    ".clippy.toml",
    ".editorconfig",
    ".hadolint.yaml",
    ".hadolint.yml",
    ".npmrc",
    ".oxfmtrc.json",
    ".oxfmtrc.jsonc",
    ".oxlintrc.json",
    ".oxlintrc.jsonc",
    ".pnpmfile.cjs",
    ".rubocop.yml",
    ".ruff.toml",
    ".rustfmt.toml",
    ".shellcheckrc",
    ".swiftlint.yml",
    ".typos.toml",
    "_typos.toml",
    "biome.json",
    "biome.jsonc",
    "bunfig.toml",
    "clippy.toml",
    "oxlint.config.ts",
    "ruff.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "typos.toml",
];

const GLOBAL_STARTS: [&str; 4] = [
    ".eslintrc",
    ".prettierrc",
    "eslint.config.",
    "prettier.config.",
];

fn is_global(relative: &str) -> bool {
    GLOBAL_FILES.contains(&relative)
        || !relative.contains('/')
            && GLOBAL_STARTS
                .iter()
                .any(|start| relative.starts_with(start))
}

pub(crate) fn global_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut names: BTreeSet<String> = rasp_write::folder_if_allowed(root)
        .into_iter()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_global(name))
        .collect();
    let nested = GLOBAL_FILES.iter().filter(|name| name.contains('/'));
    names.extend(nested.map(|name| (*name).to_owned()));
    names
        .into_iter()
        .map(|name| (name.clone(), root.join(name)))
        .filter(|(_, path)| path.is_file())
        .collect()
}

#[derive(Debug)]
pub(crate) struct Affected {
    pub(crate) all: bool,
    pub(crate) direct: BTreeSet<usize>,
    pub(crate) packages: BTreeSet<usize>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) unreadable: Vec<PathBuf>,
    pub(crate) changed: usize,
}

pub(crate) fn seen_from(root: &Path, file: &Path) -> String {
    let mut up = String::new();
    for folder in root.ancestors() {
        if let Ok(relative) = file.strip_prefix(folder) {
            return up + &relative.to_string_lossy().replace('\\', "/");
        }
        up.push_str("../");
    }
    file.to_string_lossy().into_owned()
}

fn far_from_packages(workspace: &Workspace, is_wanted: bool) -> BTreeMap<PathBuf, BTreeSet<usize>> {
    let known = far::Known::default();
    let mut found: BTreeMap<PathBuf, BTreeSet<usize>> = BTreeMap::new();
    for (index, package) in workspace.packages.iter().enumerate().filter(|_| is_wanted) {
        for path in known.reach(workspace, &workspace.abs(package)) {
            _ = found.entry(path).or_default().insert(index);
        }
    }
    found
}

pub(crate) fn affected(workspace: &Workspace, base: &str) -> Result<Affected> {
    let top = real_toplevel(&workspace.root)?;
    let root = workspace
        .root
        .canonicalize()
        .unwrap_or_else(|_| workspace.root.clone());
    let Untracked {
        files: new,
        unreadable,
    } = untracked(&top)?;
    let changed: BTreeSet<PathBuf> = touched(&top, base)?.into_iter().chain(new).collect();
    let mut direct = BTreeSet::new();
    let mut users = BTreeSet::new();
    let mut files = Vec::new();
    let mut all = false;
    let far = far_from_packages(workspace, !changed.is_empty());
    for file in &changed {
        let relative = seen_from(&root, file);
        let owner = workspace.owner_of(&relative);
        let used_by: BTreeSet<usize> = far
            .iter()
            .filter(|(path, _)| dunce::simplified(file).starts_with(path))
            .flat_map(|(_, used_by)| used_by.iter().copied())
            .chain(workspace.users_of(&relative))
            .collect();
        if relative.starts_with("../") && used_by.is_empty() && owner.is_none() {
            continue;
        }
        users.extend(used_by);
        if is_global(&relative) {
            all = true;
        }
        direct.extend(owner);
        files.push(file.clone());
    }
    let packages = if all {
        (0..workspace.packages.len()).collect()
    } else {
        users.extend(&direct);
        workspace.with_dependents(&users)
    };
    Ok(Affected {
        all,
        direct,
        packages,
        files,
        unreadable,
        changed: changed.len(),
    })
}

pub(crate) fn affected_files(start: &Path, base: &str) -> Result<Option<HashSet<PathBuf>>> {
    let workspace = Workspace::load(start)?;
    let affected = affected(&workspace, base)?;
    if affected.all {
        return Ok(None);
    }
    let mut files = affected.files;
    files.retain(|file| !file.is_symlink());
    files.extend(affected.unreadable);
    for index in &affected.packages {
        let Some(package) = workspace.packages.get(*index) else {
            continue;
        };
        let others: BTreeSet<PathBuf> = workspace
            .packages
            .iter()
            .filter(|other| package.path == "." && other.path != ".")
            .map(|other| workspace.abs(other))
            .collect();
        let mut walk = rasp_grep::ignore::WalkBuilder::new(workspace.abs(package));
        _ = walk
            .hidden(false)
            .git_global(false)
            .filter_entry(move |entry| {
                entry.file_name() != ".git" && !others.contains(entry.path())
            });
        let (found, errors) = walk.found();
        files.extend(
            found
                .into_iter()
                .filter(|entry| {
                    entry
                        .file_type()
                        .is_some_and(|kind| !kind.is_dir() && !kind.is_symlink())
                })
                .map(rasp_grep::ignore::DirEntry::into_path),
        );
        for error in errors {
            let error = crate::skipped::of_our_walk(error);
            files.extend(failed_at(&error).map(Path::to_path_buf));
        }
    }
    Ok(Some(within_reach(files)))
}

pub(crate) fn failed_at(error: &ignore::Error) -> Option<&Path> {
    match error {
        ignore::Error::WithPath { path, .. } => Some(path),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            failed_at(err)
        }
        _ => None,
    }
}

#[derive(Debug, Args)]
pub(crate) struct WorkspacesArgs {
    #[arg(long, help = "Print the package graph as JSON")]
    json: bool,
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "HEAD",
        value_name = "REF",
        help = "Only list packages changed since REF (default HEAD) and the packages that depend on them"
    )]
    affected: Option<String>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum NewCommand {
    #[command(about = "Create a package and register it in the workspace config")]
    Package {
        #[arg(help = "Package name, like web or @acme/web")]
        name: String,
        #[arg(
            long,
            value_enum,
            help = "Package template, inferred from the workspace when left out"
        )]
        template: Option<Template>,
        #[arg(
            long,
            help = "Directory for the package, relative to the workspace root"
        )]
        dir: Option<PathBuf>,
    },
}

pub(crate) fn new_command(command: NewCommand) -> Result<ExitCode> {
    match command {
        NewCommand::Package {
            name,
            template,
            dir,
        } => new::package(&name, template, dir.as_deref()),
    }
}

pub(crate) fn run(args: &WorkspacesArgs) -> Result<ExitCode> {
    let cwd = std::env::current_dir()?;
    let workspace = Workspace::load(&cwd)?;
    let affected = args
        .affected
        .as_deref()
        .map(|base| affected(&workspace, base))
        .transpose()?;
    let mut out = std::io::stdout().lock();
    if args.json {
        let mut value = serde_json::to_value(&workspace)?;
        if let Some(affected) = &affected {
            let names = |set: &BTreeSet<usize>| -> Vec<String> {
                set.iter()
                    .filter_map(|i| workspace.packages.get(*i))
                    .map(|p| p.name.clone())
                    .collect()
            };
            if let Some(object) = value.as_object_mut() {
                drop(object.insert(
                    "affected".to_owned(),
                    serde_json::json!({
                        "base": args.affected,
                        "all": affected.all,
                        "changed_files": affected.changed,
                        "changed": names(&affected.direct),
                        "packages": names(&affected.packages),
                    }),
                ));
            }
        }
        writeln!(out, "{}", serde_json::to_string_pretty(&value)?)?;
        return Ok(ExitCode::SUCCESS);
    }
    let style = Style::stdout();
    let managers: Vec<&str> = workspace.managers.iter().map(|k| k.label()).collect();
    let mut header = format!(
        "{} workspace at {}",
        managers.join(" + "),
        crate::slash::path(&workspace.root)
    );
    if !workspace.tools.is_empty() {
        _ = write!(header, " ({})", workspace.tools.join(", "));
    }
    writeln!(out, "{}", style.bold(&header))?;
    let shown: Vec<usize> = match &affected {
        Some(a) => a.packages.iter().copied().collect(),
        None => (0..workspace.packages.len()).collect(),
    };
    let width = shown
        .iter()
        .filter_map(|i| workspace.packages.get(*i))
        .map(|p| p.name.len())
        .max()
        .unwrap_or(0);
    let path_width = shown
        .iter()
        .filter_map(|i| workspace.packages.get(*i))
        .map(|p| p.path.len())
        .max()
        .unwrap_or(0);
    for index in &shown {
        let Some(package) = workspace.packages.get(*index) else {
            continue;
        };
        let kinds: Vec<&str> = package.kinds.iter().map(|k| k.label()).collect();
        let mut line = format!(
            "  {:width$}  {}  {}",
            package.name,
            style.dim(&format!("{:path_width$}", package.path)),
            style.cyan(&kinds.join(","))
        );
        if !package.dependencies.is_empty() {
            _ = write!(line, "  -> {}", package.dependencies.join(", "));
        }
        if let Some(a) = &affected
            && a.direct.contains(index)
        {
            _ = write!(line, "  {}", style.yellow("changed"));
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    let count = crate::style::plural(shown.len(), "package");
    match &affected {
        Some(a) if a.all => writeln!(
            out,
            "{count} affected: a workspace-wide file changed since {}",
            args.affected.as_deref().unwrap_or("HEAD")
        )?,
        Some(a) => writeln!(
            out,
            "{count} affected by {} since {}",
            crate::style::plural(a.changed, "changed file"),
            args.affected.as_deref().unwrap_or("HEAD")
        )?,
        None => {}
    }
    crate::footer::say(match &affected {
        Some(_) => format!(
            "Checked {}",
            crate::style::plural(workspace.packages.len(), "package")
        ),
        None => format!("Found {count}"),
    });
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::Workspace;
    use super::detect::{Found, Kind, Member};

    fn member(path: &str, name: &str, deps: &[&str]) -> Member {
        Member {
            path: path.to_owned(),
            name: name.to_owned(),
            kind: Kind::Pnpm,
            deps: deps.iter().map(|d| (*d).to_owned()).collect(),
        }
    }

    #[test]
    fn builds_graph_and_closure() {
        let found = Found {
            members: vec![
                member("packages/ui", "ui", &["react"]),
                member("packages/utils", "utils", &[]),
                member("apps/web", "web", &["ui", "utils"]),
                member("packages/ui-kit", "ui-kit", &["ui"]),
            ],
            ..Found::default()
        };
        let ws = Workspace::build(PathBuf::from("/r"), found);
        let web = ws.packages.iter().find(|p| p.name == "web").unwrap();
        assert_eq!(web.dependencies, ["ui", "utils"], "deps");
        let ui = ws.owner_of("packages/ui/src/a.ts").unwrap();
        assert_eq!(ws.packages[ui].name, "ui", "longest owner");
        assert_eq!(
            ws.owner_of("packages/ui-kit/x")
                .map(|i| ws.packages[i].name.clone()),
            Some("ui-kit".to_owned()),
            "prefix is not a parent"
        );
        let closure: BTreeSet<String> = ws
            .with_dependents(&BTreeSet::from([ui]))
            .into_iter()
            .map(|i| ws.packages[i].name.clone())
            .collect();
        assert_eq!(
            closure,
            BTreeSet::from(["ui".to_owned(), "web".to_owned(), "ui-kit".to_owned()]),
            "closure"
        );
    }
}
